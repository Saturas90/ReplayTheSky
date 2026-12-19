//! Bounded raw JSON shared by the Circulars and Fink adapters. Inspect
//! nested unknown fields for duplicate keys and invalid Unicode too.
use super::digits;
use crate::app::Rejection;
use serde::Deserializer;
use serde::de::{Error, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::collections::BTreeSet;
use std::fmt;

pub(super) type Fields<'a> = Vec<(String, &'a RawValue)>;
pub(crate) const MAX_ID: usize = 128;

struct Record;
impl<'de> Visitor<'de> for Record {
    type Value = Fields<'de>;
    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a bounded JSON object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut keys = BTreeSet::new();
        let mut fields = vec![];
        while let Some(key) = map.next_key::<String>()? {
            if keys.len() >= 256 || key.len() > 256 || !keys.insert(key.clone()) {
                return Err(A::Error::custom("invalid object keys"));
            }
            fields.push((key, map.next_value()?));
        }
        Ok(fields)
    }
}

struct Elements;
impl<'de> Visitor<'de> for Elements {
    type Value = Vec<&'de RawValue>;
    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a bounded JSON array")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut values = vec![];
        while let Some(value) = seq.next_element()? {
            if values.len() >= 4096 {
                return Err(A::Error::custom("too many array items"));
            }
            values.push(value);
        }
        Ok(values)
    }
}

pub(super) fn object(raw: &str) -> Result<Fields<'_>, Rejection> {
    let mut de = serde_json::Deserializer::from_str(raw);
    let fields = de
        .deserialize_map(Record)
        .map_err(|_| Rejection::InvalidEvidence)?;
    de.end().map_err(|_| Rejection::InvalidEvidence)?;
    Ok(fields)
}

pub(super) fn check_extra(
    value: &RawValue,
    depth: usize,
    left: &mut usize,
) -> Result<(), Rejection> {
    if depth > 12 || *left == 0 {
        return Err(Rejection::TooLarge);
    }
    *left -= 1;
    let raw = value.get();
    match raw.as_bytes()[0] {
        b'{' => {
            for (_, child) in object(raw)? {
                check_extra(child, depth + 1, left)?;
            }
        }
        b'[' => {
            let children = serde_json::Deserializer::from_str(raw)
                .deserialize_seq(Elements)
                .map_err(|_| Rejection::InvalidEvidence)?;
            for child in children {
                check_extra(child, depth + 1, left)?;
            }
        }
        b'"' => {
            serde_json::from_str::<String>(raw).map_err(|_| Rejection::InvalidEvidence)?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn id(raw: &str, error: Rejection) -> Result<String, Rejection> {
    let token = if raw.starts_with('"') {
        serde_json::from_str::<String>(raw).map_err(|_| error)?
    } else {
        raw.to_owned()
    };
    (token.len() <= MAX_ID && digits(&token))
        .then_some(token)
        .ok_or(error)
}

pub(super) fn array(bytes: &[u8]) -> Result<Vec<&RawValue>, Rejection> {
    let raw = std::str::from_utf8(bytes).map_err(|_| Rejection::InvalidEvidence)?;
    let mut de = serde_json::Deserializer::from_str(raw);
    let values = de
        .deserialize_seq(Elements)
        .map_err(|_| Rejection::InvalidEvidence)?;
    de.end().map_err(|_| Rejection::InvalidEvidence)?;
    Ok(values)
}
