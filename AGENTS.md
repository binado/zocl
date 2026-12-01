# AGENTS.md

- Use Conventional Commits.
- Keep README examples in sync with CLI changes. Put detailed usage in CLI help and library documentation.
- Keep the CLI thin and put Zotero local API logic in `zotero-client`.
- Run `mise run ci` for formatting, linting, tests, build, and docs. The minimum supported Rust version is 1.88.
- Run `mise run snap` to update CLI snapshots.
