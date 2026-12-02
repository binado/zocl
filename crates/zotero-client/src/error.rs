use reqwest::StatusCode;
use thiserror::Error;

/// An error from the local API or the PDF transfer.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("invalid API URL: {0}")]
    Url(#[from] url::ParseError),
    #[error("file operation failed: {0}")]
    File(#[from] std::io::Error),
    #[error("Zotero returned HTTP {status}: {message}")]
    Server { status: StatusCode, message: String },
    #[error("Zotero rejected the item: {0}")]
    ItemRejected(String),
    #[error("{0}")]
    Protocol(&'static str),
    #[error("unexpected Zotero response while {context}: {body}")]
    UnexpectedResponse { context: &'static str, body: String },
    #[error("attachment record does not match: {field} should be {expected} but is {}", actual.as_deref().unwrap_or("missing"))]
    AttachmentMismatch {
        field: &'static str,
        expected: String,
        actual: Option<String>,
    },
    #[error("{url} did not return a PDF (content type: {})", content_type.as_deref().unwrap_or("unknown"))]
    NotPdf {
        url: String,
        content_type: Option<String>,
    },
    #[error("could not attach PDF to {parent_key}{}", created_suffix(attachment_key.as_deref()))]
    Attachment {
        parent_key: String,
        attachment_key: Option<String>,
        #[source]
        source: Box<Error>,
    },
}

fn created_suffix(key: Option<&str>) -> String {
    key.map(|k| format!(" (attachment record {k} was created)"))
        .unwrap_or_default()
}

impl Error {
    /// The key of an attachment record that exists in Zotero but has no file yet.
    pub fn attachment_key(&self) -> Option<&str> {
        match self {
            Self::Attachment { attachment_key, .. } => attachment_key.as_deref(),
            _ => None,
        }
    }
}
