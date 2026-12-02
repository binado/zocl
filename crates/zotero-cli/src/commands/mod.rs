use std::io::{self, Write};

use anyhow::{Context, Result};
use serde::Serialize;
use zotero_client::{Client, DEFAULT_API_URL, Item};

use crate::cli::{Attachments, Cli, Command, Items};

pub(crate) fn run(cli: Cli) -> Result<()> {
    match dotenvy::dotenv() {
        Ok(_) => (),
        Err(dotenvy::Error::Io(ref e)) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(anyhow::Error::new(e).context("could not load .env")),
    }
    let api_url = env_var("ZOTERO_API_URL")?.unwrap_or_else(|| DEFAULT_API_URL.into());
    let mut client = Client::new(&api_url, env_var("ZOTERO_API_KEY")?)?;
    let json = cli.json;
    let result = dispatch(&mut client, cli);
    if client.key_was_rejected() && !json {
        eprintln!(
            "warning: Zotero rejected ZOTERO_API_KEY, so a new approval was requested. \
             Update or unset ZOTERO_API_KEY."
        );
    }
    result
}

fn dispatch(client: &mut Client, cli: Cli) -> Result<()> {
    let json = cli.json;
    let mut out = io::stdout().lock();
    match cli.command {
        Command::Items(Items::Add) => {
            let draft = serde_json::from_reader(io::stdin().lock())
                .context("read Zotero item JSON from stdin")?;
            let item = client
                .create_item(&draft)
                .context("could not create item")?;
            print_result(json, &item, &mut out, |out| writeln!(out, "{}", item.key))?;
        }
        Command::Items(Items::Get { key }) => {
            let item = client
                .get_item(&key)
                .with_context(|| format!("could not get item {key}"))?;
            print_result(json, &item, &mut out, |out| write_item(out, &item))?;
        }
        Command::Items(Items::Search { query, limit }) => {
            let items = client
                .search_items(&query, limit.into())
                .context("could not search items")?;
            print_result(json, &items, &mut out, |out| {
                for item in &items {
                    write_item(out, item)?;
                }
                Ok(())
            })?;
        }
        Command::Attachments(Attachments::Add {
            item_key,
            url,
            attachment_key,
        }) => {
            let item = match attachment_key {
                Some(key) => client.resume_pdf_from_url(&item_key, &key, &url),
                None => client.attach_pdf_from_url(&item_key, &url),
            }?;
            print_result(json, &item, &mut out, |out| writeln!(out, "{}", item.key))?;
        }
    }
    Ok(())
}

fn env_var(name: &str) -> Result<Option<String>> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(e) => Err(anyhow::Error::new(e).context(format!("could not read {name}"))),
    }
}

fn print_result(
    json: bool,
    value: &impl Serialize,
    out: &mut impl Write,
    plain: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> Result<()> {
    if json {
        serde_json::to_writer(&mut *out, value)?;
        writeln!(out)?;
    } else {
        plain(out)?;
    }
    Ok(())
}

fn write_item(out: &mut dyn Write, item: &Item) -> io::Result<()> {
    writeln!(
        out,
        "{}\t{}",
        item.key,
        item.str_field("title").unwrap_or_default()
    )
}
