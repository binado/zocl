# zotero-cli

`zocl` works with the personal library in Zotero Desktop. Enable the local API in Zotero's Advanced settings. Reads work with the local API; writes need Zotero 10+.

```sh
zocl items add --json < preprint.json
zocl attachments add ITEM_KEY --url PDF_URL --json
zocl items search "quantum" --limit 5 --json
zocl items get ITEM_KEY --json
```

Run `zocl items add --help` for a complete preprint example. The CLI reads `ZOTERO_API_URL` and `ZOTERO_API_KEY` from the process environment or `.env`. The key is a local desktop write authorization. With no configured key, Zotero prompts on demand. If you choose to remember the approval in Zotero, the key is reused for the rest of the command; it is never saved, so set `ZOTERO_API_KEY` to avoid repeated prompts. If Zotero rejects `ZOTERO_API_KEY`, the CLI warns and asks for a new approval.

With `--json`, command results go to stdout. Failed operations exit nonzero and write a JSON object with an `error` message to stderr. Attachment failures include the `parent_key` and a nullable `attachment_key`. When the child key is present, pass `--attachment-key CHILD_KEY` to the same attachment command to resume.

Exit codes: 0 success, 1 other failure, 2 usage error, 3 Zotero not reachable, 4 Zotero returned an error or rejected the item. Item keys are checked before any request is sent, and `items search --limit` accepts 1–100.
