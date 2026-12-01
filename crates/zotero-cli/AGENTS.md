# AGENTS.md

Define arguments in `src/cli.rs` and put command handlers under `src/commands/`. Use `zotero-client` for local API logic. Write command output to stdout and diagnostics to stderr.

Put offline integration tests in `tests/cli_offline.rs`. Use Insta snapshots for help text and longer diagnostics. Run `mise run snap` to update snapshots and review the diff.
