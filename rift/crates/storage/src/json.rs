//! JSON that keeps the order it was written in, for files people edit.

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, Serializer};

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Plain(serde_json::Value),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn text(&self, key: &str) -> &str {
        match self.get(key) {
            Some(Json::Text(t)) => t,
            _ => "",
        }
    }
    pub fn list(&self, key: &str) -> &[Json] {
        match self.get(key) {
            Some(Json::List(l)) => l,
            _ => &[],
        }
    }
    /// Change texts in place. `edit` gets the name of the nearest field.
    pub fn each_text(&mut self, field: &str, edit: &mut dyn FnMut(&str, &mut String)) {
        match self {
            Json::Plain(_) => {}
            Json::Text(t) => edit(field, t),
            Json::List(l) => l.iter_mut().for_each(|v| v.each_text(field, edit)),
            Json::Object(o) => o.iter_mut().for_each(|(k, v)| v.each_text(k, edit)),
        }
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Json;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("JSON")
            }
            fn visit_bool<E>(self, v: bool) -> Result<Json, E> {
                Ok(Json::Plain(v.into()))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Json, E> {
                Ok(Json::Plain(v.into()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Json, E> {
                Ok(Json::Plain(v.into()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Json, E> {
                Ok(Json::Plain(v.into()))
            }
            fn visit_unit<E>(self) -> Result<Json, E> {
                Ok(Json::Plain(serde_json::Value::Null))
            }
            fn visit_str<E>(self, v: &str) -> Result<Json, E> {
                Ok(Json::Text(v.into()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Json, A::Error> {
                let mut list = Vec::new();
                while let Some(v) = a.next_element()? {
                    list.push(v);
                }
                Ok(Json::List(list))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Json, A::Error> {
                let mut fields = Vec::new();
                while let Some(entry) = a.next_entry()? {
                    fields.push(entry);
                }
                Ok(Json::Object(fields))
            }
        }
        d.deserialize_any(V)
    }
}

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Json::Plain(v) => v.serialize(s),
            Json::Text(t) => s.serialize_str(t),
            Json::List(l) => s.collect_seq(l),
            Json::Object(o) => s.collect_map(o.iter().map(|(k, v)| (k, v))),
        }
    }
}
