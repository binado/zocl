use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};

use crate::{Client, Error, ItemKey, client::checked};

/// Fields Zotero controls, which a new item may not set.
const RESERVED_FIELDS: [&str; 5] = ["key", "version", "data", "itemType", "title"];

/// The most items Zotero returns for one search.
const MAX_SEARCH_LIMIT: usize = 100;

/// An item to create. See the Zotero item template for each item type's fields.
///
/// It serializes to and deserializes from the flat JSON object Zotero uses, for example
/// `{"itemType": "preprint", "title": "Example", "url": "https://example.org"}`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewItem {
    item_type: String,
    title: Option<String>,
    fields: Map<String, Value>,
}

impl NewItem {
    /// An item of `item_type`, such as `book` or `preprint`.
    pub fn new(item_type: impl Into<String>) -> Self {
        Self {
            item_type: item_type.into(),
            title: None,
            fields: Map::new(),
        }
    }

    /// Set the `title` field. Item types that keep their title elsewhere, such as
    /// `note`, should set that field with [`NewItem::with_field`] instead.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Set another writable field. Fields Zotero controls (`key`, `version`, `data`)
    /// and the ones with their own setter (`itemType`, `title`) are rejected.
    pub fn with_field(mut self, name: impl Into<String>, value: Value) -> Result<Self, Error> {
        let name = name.into();
        if RESERVED_FIELDS.contains(&name.as_str()) {
            return Err(Error::InvalidItem(format!(
                "`{name}` cannot be set as a field"
            )));
        }
        self.fields.insert(name, value);
        Ok(self)
    }

    /// The item type.
    pub fn item_type(&self) -> &str {
        &self.item_type
    }

    /// The title set with [`NewItem::with_title`], if any.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    fn to_map(&self) -> Map<String, Value> {
        let mut map = self.fields.clone();
        map.insert("itemType".into(), json!(self.item_type));
        if let Some(title) = &self.title {
            map.insert("title".into(), json!(title));
        }
        map
    }
}

impl Serialize for NewItem {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_map().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for NewItem {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut map = Map::deserialize(deserializer)?;
        let item_type = match map.remove("itemType") {
            Some(Value::String(s)) if !s.is_empty() => s,
            _ => return Err(D::Error::custom("`itemType` must be a non-empty string")),
        };
        let title = match map.remove("title") {
            None => None,
            Some(Value::String(s)) => Some(s),
            Some(_) => return Err(D::Error::custom("`title` must be a string")),
        };
        let mut item = NewItem::new(item_type);
        item.title = title;
        for (name, value) in map {
            item = item
                .with_field(name, value)
                .map_err(|e| D::Error::custom(e.to_string()))?;
        }
        Ok(item)
    }
}

/// Identifier returned after creating a library record.
#[derive(Debug, Deserialize, Serialize)]
pub struct CreatedItem {
    pub key: ItemKey,
}

/// Library record returned by item lookup and search.
#[derive(Debug, Deserialize, Serialize)]
pub struct Item {
    pub key: ItemKey,
    /// Zotero's version number for the record.
    pub version: u64,
    /// The record's fields, as Zotero returns them.
    pub data: Map<String, Value>,
}

impl Item {
    /// A string field of the record, such as `title` or `url`.
    pub fn str_field(&self, name: &str) -> Option<&str> {
        self.data.get(name).and_then(Value::as_str)
    }
}

impl Client {
    /// Create an item in the personal library and return its key.
    ///
    /// Zotero may prompt for permission. A `Zotero-Write-Token` is sent so that the
    /// automatic retry after a rejected key cannot create the item twice. A reply the
    /// client cannot read is reported with its body, because the item may exist.
    pub fn create_item(&mut self, item: &NewItem) -> Result<CreatedItem, Error> {
        self.create_record(json!(item))
    }

    pub(crate) fn create_record(&mut self, item: Value) -> Result<CreatedItem, Error> {
        const CONTEXT: &str = "creating an item (the record may already exist in Zotero)";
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
        let unexpected = || Error::UnexpectedResponse {
            context: CONTEXT,
            body: text.clone(),
        };
        let reply: Value = serde_json::from_str(&text).map_err(|_| unexpected())?;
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
            .ok_or_else(unexpected)?;
        Ok(CreatedItem {
            key: key.parse().map_err(|_| unexpected())?,
        })
    }

    /// Read one item from the personal library.
    pub fn get_item(&self, key: &ItemKey) -> Result<Item, Error> {
        Ok(checked(self.get(self.item_url(key)?).send()?)?.json()?)
    }

    /// Search top-level items with Zotero's quick search, which matches titles,
    /// creators and years. Child items such as attachments and full text are not
    /// searched. `limit` is clamped to 1–100, the most Zotero returns at once.
    pub fn search_items(&self, query: &str, limit: usize) -> Result<Vec<Item>, Error> {
        let url = self.base.join("users/0/items/top")?;
        let limit = limit.clamp(1, MAX_SEARCH_LIMIT);
        Ok(checked(
            self.get(url)
                .query(&[("q", query), ("limit", &limit.to_string())])
                .send()?,
        )?
        .json()?)
    }
}
