use std::fs::File;
use std::io::{Read, Seek};
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::Url;
use reqwest::blocking::Client as HttpClient;
use reqwest::header::{CONTENT_TYPE, IF_MATCH, IF_NONE_MATCH};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Client, Error, ItemKey, client::checked};

/// A PDF stored in Zotero as a child of `parent_key`.
#[derive(Debug, Serialize)]
pub struct Attachment {
    /// The item the PDF belongs to.
    pub parent_key: ItemKey,
    /// The attachment record that holds the PDF.
    pub key: ItemKey,
}

struct Pdf {
    file: File,
    size: u64,
    md5: String,
}

impl Pdf {
    fn download(url: &str, limit: u64) -> Result<Self, Error> {
        let mut response = HttpClient::builder()
            .timeout(Duration::from_secs(600))
            .build()?
            .get(url)
            .send()?
            .error_for_status()?;
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let not_pdf = || Error::NotPdf {
            url: url.to_owned(),
            content_type: content_type.clone(),
        };
        let mut file = tempfile::tempfile()?;
        let size = std::io::copy(&mut (&mut response).take(limit + 1), &mut file)?;
        if size > limit {
            return Err(Error::PdfTooLarge {
                url: url.to_owned(),
                limit,
            });
        }
        file.rewind()?;
        let mut signature = [0; 5];
        if size < 5 {
            return Err(not_pdf());
        }
        file.read_exact(&mut signature)?;
        if signature != *b"%PDF-" {
            return Err(not_pdf());
        }
        file.rewind()?;
        let mut digest = md5::Context::new();
        std::io::copy(&mut file, &mut digest)?;
        file.rewind()?;
        Ok(Self {
            file,
            size,
            md5: format!("{:x}", digest.finalize()),
        })
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Upload {
    Present {
        exists: u8,
    },
    Transfer {
        url: String,
        #[serde(rename = "uploadKey")]
        upload_key: String,
        #[serde(rename = "contentType")]
        content_type: String,
    },
}

impl Client {
    /// Download the PDF at `url` and store it as a new child attachment of `parent`.
    ///
    /// The download is checked first (it must start with `%PDF-` and fit within the
    /// size limit), so a bad download creates no record. Every failure is an
    /// [`Error::Attachment`]. Its `attachment_key` is set once the child record exists,
    /// and can be passed to [`Client::resume_pdf_from_url`] to finish the upload.
    pub fn attach_pdf_from_url(
        &mut self,
        parent: &ItemKey,
        url: &str,
    ) -> Result<Attachment, Error> {
        let limit = self.max_pdf_bytes;
        let mut prepare = || {
            let pdf = Pdf::download(url, limit)?;
            let item = self.create_record(json!({
                "itemType": "attachment", "parentItem": parent.as_str(), "title": "PDF",
                "linkMode": "imported_url", "url": url, "contentType": "application/pdf"
            }))?;
            Ok((pdf, item.key))
        };
        let (pdf, key) = prepare().map_err(|e| attachment_error(parent, None, e))?;
        self.store_pdf(parent, &key, pdf, None)
            .map_err(|e| attachment_error(parent, Some(&key), e))
    }

    /// Finish an attachment whose child record `key` already exists.
    ///
    /// The record must be an imported-URL attachment of `parent` created from the same
    /// `url`, otherwise [`Error::AttachmentMismatch`] names the field that differs. The
    /// PDF is downloaded again. If Zotero already stores a file with the same md5 nothing
    /// is uploaded, so retrying a finished attachment is harmless; a different stored
    /// file is replaced.
    pub fn resume_pdf_from_url(
        &mut self,
        parent: &ItemKey,
        key: &ItemKey,
        url: &str,
    ) -> Result<Attachment, Error> {
        let limit = self.max_pdf_bytes;
        let mut resume = || {
            let data = self.get_item(key)?.data;
            for (field, expected) in [
                ("itemType", "attachment"),
                ("parentItem", parent.as_str()),
                ("url", url),
                ("linkMode", "imported_url"),
            ] {
                if data.get(field).and_then(|v| v.as_str()) != Some(expected) {
                    return Err(Error::AttachmentMismatch {
                        field,
                        expected: expected.to_owned(),
                        actual: data.get(field).map(|v| v.to_string()),
                    });
                }
            }
            let pdf = Pdf::download(url, limit)?;
            let stored_md5 = data.get("md5").and_then(|v| v.as_str());
            if stored_md5 == Some(&pdf.md5) {
                return Ok(Attachment {
                    parent_key: parent.clone(),
                    key: key.clone(),
                });
            }
            self.store_pdf(parent, key, pdf, stored_md5)
        };
        resume().map_err(|e| attachment_error(parent, Some(key), e))
    }

    /// `stored_md5` is the md5 Zotero already holds for this record, if any. Replacing
    /// a stored file needs `If-Match`; a first upload needs `If-None-Match`.
    fn store_pdf(
        &mut self,
        parent: &ItemKey,
        key: &ItemKey,
        pdf: Pdf,
        stored_md5: Option<&str>,
    ) -> Result<Attachment, Error> {
        let endpoint = self.base.join(&format!("users/0/items/{key}/file"))?;
        let http = self.http.clone();
        let post = || match stored_md5 {
            Some(md5) => http.post(endpoint.clone()).header(IF_MATCH, md5),
            None => http.post(endpoint.clone()).header(IF_NONE_MATCH, "*"),
        };
        let mtime = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Clock)?
            .as_millis();
        let params = [
            ("md5", pdf.md5),
            ("filename", format!("{parent}.pdf")),
            ("filesize", pdf.size.to_string()),
            ("mtime", mtime.to_string()),
        ];
        let text = self.write(|| post().form(&params))?.text()?;
        let upload = serde_json::from_str(&text).map_err(|_| Error::UnexpectedResponse {
            context: "authorizing the PDF upload",
            body: text.clone(),
        })?;
        match upload {
            Upload::Present { exists: 1 } => (),
            Upload::Present { .. } => {
                return Err(Error::UnexpectedResponse {
                    context: "authorizing the PDF upload",
                    body: text,
                });
            }
            Upload::Transfer {
                url,
                upload_key,
                content_type,
            } => {
                let target = Url::parse(&url).map_err(|e| Error::InvalidUrl {
                    what: "upload URL from Zotero",
                    url: url.clone(),
                    reason: e.to_string(),
                })?;
                if target.origin() != self.base.origin() {
                    return Err(Error::UploadOutsideServer { url });
                }
                checked(
                    http.post(target)
                        .header(CONTENT_TYPE, content_type)
                        .body(pdf.file)
                        .send()?,
                )?;
                self.write(|| post().form(&[("upload", &upload_key)]))?;
            }
        }
        Ok(Attachment {
            parent_key: parent.clone(),
            key: key.clone(),
        })
    }
}

fn attachment_error(parent: &ItemKey, key: Option<&ItemKey>, source: Error) -> Error {
    Error::Attachment {
        parent_key: parent.clone(),
        attachment_key: key.cloned(),
        source: Box::new(source),
    }
}
