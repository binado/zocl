# zocl

A Rust client and command-line interface for the personal library in Zotero Desktop. Create items, attach PDFs, search the library, or look up an item by key.

## Getting started

Install the CLI from this checkout with `cargo install --path crates/zotero-cli --locked`. Open Zotero (reads work with the local API; writes need Zotero 10 or newer) and enable “Allow other applications on this computer to communicate with Zotero” in Settings → Advanced.

```sh
zocl items add --help
zocl items add --json < preprint.json
zocl attachments add ITEM_KEY --url https://arxiv.org/pdf/1706.03762 --json
zocl items search "attention" --limit 5 --json
zocl items get ITEM_KEY --json
```

Use the `key` returned by `items add` in the attachment and lookup commands. The CLI reads `ZOTERO_API_URL` (default `http://localhost:23119/api/`) and optional `ZOTERO_API_KEY` from the environment or a local `.env`. Writes prompt for permission in Zotero when a valid local key is unavailable; a key is reused within one command only if you choose to remember the approval. [Zotero local API](https://www.zotero.org/support/dev/web_api/v3/local_api)

## Development

Requires Rust 1.88 or newer.

```sh
cargo run --locked -p zotero-cli -- --help
mise run ci
```

Run `mise run snap` to update CLI snapshots. The Release-plz workflow runs when the repository variable `RELEASE_PLZ_ENABLED` is set to `true`.
