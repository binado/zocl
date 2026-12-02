use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{Client, Error, client::checked};

/// Writable Zotero fields. See the Zotero item template for each item type.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewItem {
    pub item_type: String,
    pub title: String,
    #[serde(flatten)]
    pub fields: Map<String, Value>,
}

/// Identifier returned after creating a library record.
#[derive(Debug, Deserialize, Serialize)]
pub struct CreatedItem {
    pub key: String,
}

/// Library record returned by item lookup and search.
#[derive(Debug, Deserialize, Serialize)]
pub struct Item {
    pub key: String,
    pub version: u64,
    pub data: Map<String, Value>,
}

impl Client {
    pub fn create_item(&mut self, item: &NewItem) -> Result<CreatedItem, Error> {
        if ["key", "version", "itemType", "title", "data"]
            .iter()
            .any(|s| item.fields.contains_key(*s))
        {
            return Err(Error::Protocol(
                "new item must contain only writable fields for a new record",
            ));
        }
        self.create_record(json!(item))
    }

    pub(crate) fn create_record(&mut self, item: Value) -> Result<CreatedItem, Error> {
        let url = self.base.join("users/0/items")?;
        let token = uuid::Uuid::new_v4().simple().to_string();
        let http = self.http.clone();
        let items = [item];
        let text = self
            .write(|| {
                http.post(url.clone())
                    .header("Zotero-Write-Token", &token)
                    .json(&items)
            })?
            .text()?;
        let reply: Value = serde_json::from_str(&text).map_err(|_| Error::UnexpectedResponse {
            context: "creating an item (the record may already exist in Zotero)",
            body: text.clone(),
        })?;
        if let Some(failure) = reply.pointer("/failed/0") {
            return Err(Error::ItemRejected(match failure["message"].as_str() {
                Some(message) => message.into(),
                None => failure.to_string(),
            }));
        }
        let key = reply
            .pointer("/successful/0/key")
            .or_else(|| reply.pointer("/success/0"))
            .and_then(Value::as_str)
            .ok_or_else(|| Error::UnexpectedResponse {
                context: "creating an item (the record may already exist in Zotero)",
                body: text.clone(),
            })?;
        Ok(CreatedItem { key: key.into() })
    }

    pub fn get_item(&self, key: &str) -> Result<Item, Error> {
        Ok(checked(self.get(self.item_url(key)?).send()?)?.json()?)
    }

    pub fn search_items(&self, query: &str, limit: usize) -> Result<Vec<Item>, Error> {
        let url = self.base.join("users/0/items/top")?;
        Ok(checked(
            self.get(url)
                .query(&[("q", query), ("limit", &limit.to_string())])
                .send()?,
        )?
        .json()?)
    }
}
