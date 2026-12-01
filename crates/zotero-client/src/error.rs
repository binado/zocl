use reqwest::StatusCode;
use thiserror::Error;

/// An error from the local API or the PDF transfer.
#[derive(Debug, Error)]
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
    #[error("could not attach PDF to {parent_key}")]
    Attachment {
        parent_key: String,
        attachment_key: Option<String>,
        #[source]
        source: Box<Error>,
    },
}
