//! Blocking client for the personal library in Zotero Desktop's local API.

mod attachments;
mod client;
mod error;
mod items;

pub use attachments::Attachment;
pub use client::{Client, DEFAULT_API_URL};
pub use error::Error;
pub use items::{CreatedItem, Item, NewItem};
