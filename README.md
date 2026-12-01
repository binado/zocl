# zocl

A Rust workspace for working with the Zotero Desktop local API. The workspace contains the `zotero-client` library and the `zotero-cli` package, which builds the `zocl` command.

The initial scaffold provides `--help` and `--version`. Item and PDF attachment commands are tracked in [issue #1](https://github.com/binado/zocl/issues/1).

## Development

Requires Rust 1.88 or newer.

```sh
cargo run --locked -p zotero-cli -- --help
mise run ci
```

Run `mise run snap` to update CLI snapshots.

The Release-plz workflow runs when the repository variable `RELEASE_PLZ_ENABLED` is set to `true`.
