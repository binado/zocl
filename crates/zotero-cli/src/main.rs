mod cli;
mod commands;

use std::process::ExitCode;

use clap::Parser;
use serde_json::json;
use zotero_client::Error;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    let json = cli.json;
    match commands::run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if json {
                let mut report = json!({"error": format!("{error:#}")});
                if let Some(Error::Attachment {
                    parent_key,
                    attachment_key,
                    ..
                }) = error.downcast_ref::<Error>()
                {
                    report["parent_key"] = json!(parent_key);
                    report["attachment_key"] = json!(attachment_key);
                }
                eprintln!("{report}");
            } else {
                eprintln!("{error:#}");
                if let Some(Error::Attachment {
                    attachment_key: Some(key),
                    ..
                }) = error.downcast_ref::<Error>()
                {
                    eprintln!("To resume this upload, retry with --attachment-key {key}.");
                }
            }
            ExitCode::FAILURE
        }
    }
}
