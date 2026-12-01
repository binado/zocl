use clap::Parser;

/// Command-line interface for Zotero Desktop.
#[derive(Parser)]
#[command(name = "zocl", version)]
pub(crate) struct Cli {}
