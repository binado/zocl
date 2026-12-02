use std::time::Duration;

use reqwest::blocking::{Client as HttpClient, RequestBuilder, Response};
use reqwest::header::HeaderValue;
use reqwest::{StatusCode, Url, redirect};
use serde::Deserialize;
use serde_json::json;

use crate::Error;

pub const DEFAULT_API_URL: &str = "http://localhost:23119/api/";

/// A session with one desktop library.
///
/// Writes use the supplied key if there is one. With no key, or if Zotero rejects it
/// with 401, the client asks Zotero to authorize the app. The key is kept for later
/// writes only if Zotero reports that the approval is remembered.
pub struct Client {
    pub(crate) http: HttpClient,
    pub(crate) base: Url,
    key: Option<String>,
    server_id: Option<HeaderValue>,
}

impl Client {
    /// `api_url` is the local API root, including the `/api` path.
    /// Pass a key obtained from Zotero earlier (for example from `ZOTERO_API_KEY`) to
    /// reuse a write authorization. The client never stores a key itself.
    pub fn new(api_url: &str, key: Option<String>) -> Result<Self, Error> {
        Ok(Self {
            base: Url::parse(&format!("{}/", api_url.trim_end_matches('/')))?,
            http: HttpClient::builder()
                .redirect(redirect::Policy::none())
                .timeout(Duration::from_secs(120))
                .build()?,
            key,
            server_id: None,
        })
    }

    pub fn local() -> Result<Self, Error> {
        Self::new(DEFAULT_API_URL, None)
    }

    pub(crate) fn get(&self, url: Url) -> RequestBuilder {
        self.http.get(url).header("Zotero-API-Version", "3")
    }

    pub(crate) fn write(&mut self, build: impl Fn() -> RequestBuilder) -> Result<Response, Error> {
        if self.server_id.is_none() {
            let response = checked(self.get(self.base.clone()).send()?)?;
            self.server_id = Some(response.headers().get("Zotero-Server-ID").cloned().ok_or(
                Error::Protocol("local writes require Zotero 10+ (missing Zotero-Server-ID)"),
            )?);
        }
        let id = self.server_id.as_ref().unwrap();
        let send = |key: &str| -> Result<Response, Error> {
            let mut header =
                HeaderValue::from_str(key).map_err(|_| Error::Protocol("invalid local API key"))?;
            header.set_sensitive(true);
            Ok(build()
                .header("Zotero-API-Version", "3")
                .header("Zotero-Server-ID", id)
                .header("Zotero-API-Key", header)
                .send()?)
        };
        if let Some(key) = self.key.as_deref() {
            let response = send(key)?;
            if response.status() != StatusCode::UNAUTHORIZED {
                return checked(response);
            }
        }
        #[derive(Deserialize)]
        struct Authorization {
            key: String,
            remember: bool,
        }
        let auth: Authorization = checked(
            self.http
                .post(self.base.join("local/authorize")?)
                .header("Zotero-Server-ID", id)
                .json(&json!({"appName": "zocl"}))
                .send()?,
        )?
        .json()?;
        let response = send(&auth.key)?;
        self.key = auth.remember.then_some(auth.key);
        checked(response)
    }

    /// The key currently held for writes, if Zotero approved it for reuse.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    pub(crate) fn item_url(&self, key: &str) -> Result<Url, Error> {
        if key.len() != 8
            || !key
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return Err(Error::Protocol(
                "expected an eight-character Zotero item key of uppercase letters and digits",
            ));
        }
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
