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
            exit_code(&error)
        }
    }
}

/// 3 when Zotero cannot be reached, 4 when it answers with an error or rejects the
/// item, 1 otherwise. (clap uses 2 for usage errors.)
fn exit_code(error: &anyhow::Error) -> ExitCode {
    let mut cause = error.downcast_ref::<Error>();
    while let Some(Error::Attachment { source, .. }) = cause {
        cause = Some(source);
    }
    ExitCode::from(match cause {
        Some(Error::Http(e)) if e.is_connect() || e.is_timeout() => 3,
        Some(Error::Server { .. } | Error::ItemRejected(_)) => 4,
        _ => 1,
    })
}
