use clap::{Parser, Subcommand};
use zotero_client::ItemKey;

/// Work with your Zotero Desktop library.
#[derive(Parser)]
#[command(
    name = "zocl",
    version,
    after_help = "Exit codes: 0 success, 1 other failure, 2 usage error, 3 Zotero not reachable, 4 Zotero returned an error or rejected the item."
)]
pub(crate) struct Cli {
    /// Write machine-readable JSON results and errors.
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Create, find, and inspect library items.
    #[command(subcommand)]
    Items(Items),
    /// Attach PDFs to existing items.
    #[command(subcommand)]
    Attachments(Attachments),
}

#[derive(Subcommand)]
pub(crate) enum Items {
    /// Create an item from a Zotero JSON object on stdin and print its key.
    ///
    /// `itemType` is required. Other fields, including `title`, depend on the item type.
    #[command(after_long_help = r#"Example stdin:
  {"itemType":"preprint","title":"Example paper","creators":[{"creatorType":"author","firstName":"Ada","lastName":"Lovelace"}],"abstractNote":"Example abstract.","url":"https://arxiv.org/abs/1706.03762"}"#)]
    Add,
    /// Read a library item by key.
    Get {
        /// Eight-character item key, such as ABCD2345.
        key: ItemKey,
    },
    /// Search top-level items by title, creator, and year.
    Search {
        /// Text to search for.
        query: String,
        /// Maximum number of results.
        #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u8).range(1..=100))]
        limit: u8,
    },
}

#[derive(Subcommand)]
pub(crate) enum Attachments {
    /// Download a PDF and attach it to a parent item.
    Add {
        /// Key of the item that receives the PDF.
        item_key: ItemKey,
        /// Address of the PDF to download.
        #[arg(long)]
        url: String,
        /// Resume a failed upload using its existing child attachment key.
        #[arg(long)]
        attachment_key: Option<ItemKey>,
    },
}
