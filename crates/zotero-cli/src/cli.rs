use clap::{Parser, Subcommand};

/// Work with your Zotero Desktop library.
#[derive(Parser)]
#[command(name = "zocl", version)]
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
    /// Store PDFs in your Zotero library.
    #[command(subcommand)]
    Attachments(Attachments),
}

#[derive(Subcommand)]
pub(crate) enum Items {
    /// Create an item from a Zotero JSON object on stdin.
    #[command(after_long_help = r#"Example stdin:
  {"itemType":"preprint","title":"Example paper","creators":[{"creatorType":"author","firstName":"Ada","lastName":"Lovelace"}],"abstractNote":"Example abstract.","url":"https://arxiv.org/abs/1706.03762"}"#)]
    Add,
    /// Read a library item by key.
    Get { key: String },
    /// Search top-level items.
    Search {
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
}

#[derive(Subcommand)]
pub(crate) enum Attachments {
    /// Download a PDF and attach it to a parent item.
    Add {
        item_key: String,
        #[arg(long)]
        url: String,
        /// Resume a failed upload using its existing child attachment key.
        #[arg(long)]
        attachment_key: Option<String>,
    },
}
