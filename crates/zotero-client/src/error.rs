use reqwest::StatusCode;
use thiserror::Error;

use crate::ItemKey;

/// An error from the local API or the PDF transfer.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// A request failed before Zotero or the PDF host gave a usable answer, or a reply
    /// could not be decoded.
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    /// A URL could not be built from the configured API URL.
    #[error("invalid API URL: {0}")]
    Url(#[from] url::ParseError),
    /// A URL given by the caller or by Zotero is unusable.
    #[error("invalid {what} `{url}`: {reason}")]
    InvalidUrl {
        what: &'static str,
        url: String,
        reason: String,
    },
    /// Reading or writing the temporary PDF file failed.
    #[error("file operation failed: {0}")]
    File(#[from] std::io::Error),
    /// Zotero answered with an error status. `message` is the response body.
    #[error("Zotero returned HTTP {status}: {message}")]
    Server { status: StatusCode, message: String },
    /// Zotero refused to create the item. The text is Zotero's reason.
    #[error("Zotero rejected the item: {0}")]
    ItemRejected(String),
    /// The text is not an item key.
    #[error("invalid Zotero item key `{0}`: expected eight uppercase letters or digits")]
    InvalidItemKey(String),
    /// The item fields are not valid for a new item.
    #[error("invalid new item: {0}")]
    InvalidItem(String),
    /// The server at `url` did not identify as Zotero 10 or newer.
    #[error(
        "{url} did not send Zotero-Server-ID: writes need Zotero 10 or newer, and the API URL must be Zotero's local API"
    )]
    UnsupportedServer { url: String },
    /// A local API key cannot be sent as an HTTP header.
    #[error("the {origin} local API key is not a valid header value (check for stray whitespace)")]
    InvalidApiKey { origin: &'static str },
    /// Zotero answered in a shape the client does not understand. `body` is the reply.
    #[error("unexpected Zotero response while {context}: {body}")]
    UnexpectedResponse { context: &'static str, body: String },
    /// The upload target is not on the local Zotero server.
    #[error("refusing to upload to {url}: it is outside the local Zotero server")]
    UploadOutsideServer { url: String },
    /// The download is not a PDF. Often a login or paywall page.
    #[error("{url} did not return a PDF (content type: {})", content_type.as_deref().unwrap_or("unknown"))]
    NotPdf {
        url: String,
        content_type: Option<String>,
    },
    /// The download is larger than the configured limit.
    #[error("{url} is larger than the {limit} byte PDF limit")]
    PdfTooLarge { url: String, limit: u64 },
    /// The attachment record is not the one the caller described.
    #[error("attachment record does not match: {field} should be {expected} but is {}", actual.as_deref().unwrap_or("missing"))]
    AttachmentMismatch {
        field: &'static str,
        expected: String,
        actual: Option<String>,
    },
    /// The system clock is unusable for upload timestamps.
    #[error("system clock is before 1970")]
    Clock,
    /// Attaching a PDF failed. `attachment_key` is set once the attachment record exists
    /// in Zotero; pass it to [`Client::resume_pdf_from_url`](crate::Client::resume_pdf_from_url)
    /// to finish the upload instead of creating a duplicate.
    #[error("could not attach PDF to {parent_key}{}", created_suffix(attachment_key.as_ref()))]
    Attachment {
        parent_key: ItemKey,
        attachment_key: Option<ItemKey>,
        #[source]
        source: Box<Error>,
    },
}

fn created_suffix(key: Option<&ItemKey>) -> String {
    key.map(|k| format!(" (attachment record {k} was created)"))
        .unwrap_or_default()
}

impl Error {
    /// The key of an attachment record that exists in Zotero but has no file yet.
    pub fn attachment_key(&self) -> Option<&ItemKey> {
        match self {
            Self::Attachment { attachment_key, .. } => attachment_key.as_ref(),
            _ => None,
        }
    }
}
