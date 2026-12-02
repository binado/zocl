use std::time::Duration;

use reqwest::blocking::{Client as HttpClient, RequestBuilder, Response};
use reqwest::header::HeaderValue;
use reqwest::{StatusCode, Url, redirect};
use serde::Deserialize;
use serde_json::json;

use crate::{Error, ItemKey};

/// The local API root of Zotero Desktop.
pub const DEFAULT_API_URL: &str = "http://localhost:23119/api/";

/// The default limit on a downloaded PDF: 256 MiB.
pub const DEFAULT_MAX_PDF_BYTES: u64 = 256 * 1024 * 1024;

/// A session with one desktop library.
///
/// Writes use the supplied key if there is one. With no key, or if Zotero rejects it
/// with 401, the client asks Zotero to authorize the app. The key is kept for later
/// writes only if Zotero reports that the approval is remembered.
pub struct Client {
    pub(crate) http: HttpClient,
    pub(crate) base: Url,
    pub(crate) max_pdf_bytes: u64,
    key: Option<String>,
    key_rejected: bool,
    server_id: Option<HeaderValue>,
}

impl Client {
    /// `api_url` is the local API root, including the `/api` path.
    /// Pass a key obtained from Zotero earlier (for example from `ZOTERO_API_KEY`) to
    /// reuse a write authorization. The client never stores a key itself.
    pub fn new(api_url: &str, key: Option<String>) -> Result<Self, Error> {
        let invalid = |reason: String| Error::InvalidUrl {
            what: "API URL",
            url: api_url.to_owned(),
            reason,
        };
        let base = Url::parse(&format!("{}/", api_url.trim_end_matches('/')))
            .map_err(|e| invalid(e.to_string()))?;
        if !matches!(base.scheme(), "http" | "https") || base.host().is_none() {
            return Err(invalid("expected an http(s) URL with a host".into()));
        }
        Ok(Self {
            base,
            http: HttpClient::builder()
                .redirect(redirect::Policy::none())
                .timeout(Duration::from_secs(120))
                .build()?,
            max_pdf_bytes: DEFAULT_MAX_PDF_BYTES,
            key,
            key_rejected: false,
            server_id: None,
        })
    }

    /// A client for Zotero Desktop on this computer, using [`DEFAULT_API_URL`].
    pub fn local() -> Result<Self, Error> {
        Self::new(DEFAULT_API_URL, None)
    }

    /// Limit the size of PDFs downloaded by `attach_pdf_from_url` and
    /// `resume_pdf_from_url`. The default is [`DEFAULT_MAX_PDF_BYTES`].
    pub fn with_max_pdf_bytes(mut self, limit: u64) -> Self {
        self.max_pdf_bytes = limit;
        self
    }

    /// The key currently held for writes, if Zotero approved it for reuse.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    /// Whether Zotero rejected the key passed to [`Client::new`], so a new
    /// authorization had to be requested.
    pub fn key_was_rejected(&self) -> bool {
        self.key_rejected
    }

    pub(crate) fn get(&self, url: Url) -> RequestBuilder {
        self.http.get(url).header("Zotero-API-Version", "3")
    }

    pub(crate) fn write(&mut self, build: impl Fn() -> RequestBuilder) -> Result<Response, Error> {
        let result = self.write_once(build);
        // A client error may mean Zotero restarted with a new server ID.
        if matches!(&result, Err(Error::Server { status, .. }) if status.is_client_error()) {
            self.server_id = None;
        }
        result
    }

    fn write_once(&mut self, build: impl Fn() -> RequestBuilder) -> Result<Response, Error> {
        if self.server_id.is_none() {
            let response = checked(self.get(self.base.clone()).send()?)?;
            self.server_id = Some(response.headers().get("Zotero-Server-ID").cloned().ok_or(
                Error::UnsupportedServer {
                    url: self.base.to_string(),
                },
            )?);
        }
        let id = self.server_id.clone().unwrap();
        let send = |key: &str, origin: &'static str| -> Result<Response, Error> {
            let mut header =
                HeaderValue::from_str(key).map_err(|_| Error::InvalidApiKey { origin })?;
            header.set_sensitive(true);
            Ok(build()
                .header("Zotero-API-Version", "3")
                .header("Zotero-Server-ID", &id)
                .header("Zotero-API-Key", header)
                .send()?)
        };
        if let Some(key) = self.key.as_deref() {
            let response = send(key, "configured")?;
            if response.status() != StatusCode::UNAUTHORIZED {
                return checked(response);
            }
            self.key_rejected = true;
        }
        #[derive(Deserialize)]
        struct Authorization {
            key: String,
            remember: bool,
        }
        let auth: Authorization = checked(
            self.http
                .post(self.base.join("local/authorize")?)
                .header("Zotero-Server-ID", &id)
                .json(&json!({"appName": "zocl"}))
                .send()?,
        )?
        .json()?;
        let response = send(&auth.key, "authorized")?;
        self.key = auth.remember.then_some(auth.key);
        checked(response)
    }

    pub(crate) fn item_url(&self, key: &ItemKey) -> Result<Url, Error> {
        Ok(self.base.join(&format!("users/0/items/{key}"))?)
    }
}

pub(crate) fn checked(response: Response) -> Result<Response, Error> {
    let status = response.status();
    if status.is_success() {
        Ok(response)
    } else {
        Err(Error::Server {
            status,
            message: response
                .text()
                .map(|t| t.trim().to_owned())
                .unwrap_or_else(|e| format!("<unreadable response body: {e}>")),
        })
    }
}
