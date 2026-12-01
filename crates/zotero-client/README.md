# zotero-client

A blocking Rust client for the personal library in Zotero Desktop. Open a session with `Client::local()`, or supply a local API URL and an optional local write key to `Client::new`. Configuration and output belong to the caller.

Use `create_item` to save metadata and `attach_pdf_from_url` to store a PDF under the returned key. `Error::Attachment` carries the parent key and any created child key. Call `resume_pdf_from_url` with the child key to recover a partial upload. Use `search_items` and `get_item` to read the library. [Zotero local API](https://www.zotero.org/support/dev/web_api/v3/local_api)
