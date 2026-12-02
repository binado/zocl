//! Blocking client for the personal library in Zotero Desktop's local API.
//!
//! [`Client`] reads items with [`Client::get_item`] and [`Client::search_items`], creates
//! them with [`Client::create_item`], and stores PDFs with
//! [`Client::attach_pdf_from_url`]. Writes need Zotero 10 or newer and ask Zotero for
//! permission when no valid key is available. Configuration and output belong to the
//! caller.

mod attachments;
mod client;
mod error;
mod items;
mod key;

pub use attachments::Attachment;
pub use client::{Client, DEFAULT_API_URL, DEFAULT_MAX_PDF_BYTES};
pub use error::Error;
pub use items::{CreatedItem, Item, NewItem};
pub use key::ItemKey;
