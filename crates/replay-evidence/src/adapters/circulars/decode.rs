//! Parse names and exact JSON tokens. RawValue also accepts unknown nested
//! structures, so check duplicate keys and Unicode inside those explicitly.
use super::{LOCAL_FILE, MAX_ID, Publication};
use crate::adapters::digits;
use crate::app::{MAX_DATA_BYTES, Rejection};
use crate::core::{Delivery, Request, UtcTime};
use chrono::Datelike;
use serde::Deserializer;
use serde::de::{Error, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::collections::BTreeSet;
use std::fmt;

type Fields<'a> = Vec<(String, &'a RawValue)>;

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

fn object(raw: &str) -> Result<Fields<'_>, Rejection> {
    let mut de = serde_json::Deserializer::from_str(raw);
    let fields = de
        .deserialize_map(Record)
        .map_err(|_| Rejection::InvalidEvidence)?;
    de.end().map_err(|_| Rejection::InvalidEvidence)?;
    Ok(fields)
}

fn check_extra(value: &RawValue, depth: usize, left: &mut usize) -> Result<(), Rejection> {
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

fn id(raw: &str, error: Rejection) -> Result<String, Rejection> {
    let token = if raw.starts_with('"') {
        serde_json::from_str::<String>(raw).map_err(|_| error)?
    } else {
        raw.to_owned()
    };
    (token.len() <= MAX_ID && digits(&token))
        .then_some(token)
        .ok_or(error)
}

fn millis(raw: &str, error: Rejection) -> Result<UtcTime, Rejection> {
    raw.parse::<i64>()
        .ok()
        .and_then(UtcTime::from_timestamp_millis)
        .filter(|t| (0..=9999).contains(&t.year()))
        .ok_or(error)
}

fn string(raw: &str, max: usize, error: Rejection) -> Result<String, Rejection> {
    let text: String = serde_json::from_str(raw).map_err(|_| error)?;
    if text.len() > max {
        return Err(Rejection::TooLarge);
    }
    Ok(text)
}

pub(super) fn decode(delivery: &Delivery<'_>) -> Result<Publication, Rejection> {
    if delivery.bytes.len() > MAX_DATA_BYTES {
        return Err(Rejection::TooLarge);
    }
    let Request::Circular(expected) = &delivery.request else {
        return Err(Rejection::WrongIdentity);
    };
    let raw = std::str::from_utf8(delivery.bytes).map_err(|_| Rejection::InvalidEvidence)?;
    let fields = object(raw)?;
    let mut report = Publication::default();
    let mut extra_budget = 16_384;
    for (index, (key, value)) in fields.into_iter().enumerate() {
        let raw = value.get();
        let present = (raw != "null").then_some(raw);
        match key.as_str() {
            "circularId" => report.number = id(raw, Rejection::InvalidCircularId)?,
            "version" => {
                report.version = present
                    .map(|s| id(s, Rejection::InvalidVersion))
                    .transpose()?
            }
            "createdOn" => {
                report.created = present
                    .map(|s| millis(s, Rejection::InvalidCreatedOn))
                    .transpose()?
            }
            "editedOn" => {
                report.edited = present
                    .map(|s| millis(s, Rejection::InvalidEditedOn))
                    .transpose()?
            }
            "eventId" => {
                report.group = present
                    .map(|s| string(s, 256, Rejection::InvalidEventId))
                    .transpose()?
            }
            "format" => {
                report.format = present
                    .map(|s| string(s, 128, Rejection::InvalidFormat))
                    .transpose()?
            }
            "subject" => {
                report.subject = present
                    .map(|s| string(s, 4096, Rejection::InvalidSubject))
                    .transpose()?
            }
            "body" => {
                report.body = present
                    .map(|s| string(s, MAX_DATA_BYTES, Rejection::InvalidBody))
                    .transpose()?
            }
            _ => {
                check_extra(value, 1, &mut extra_budget)?;
                // Locate even a sensitive property by member order. Do not copy
                // attacker-controlled keys or values into diagnostics.
                report
                    .gaps
                    .push(format!("$ member {}: unrecognized field", index + 1));
            }
        }
    }
    if report.number.is_empty() {
        return Err(Rejection::InvalidCircularId);
    }
    if expected != LOCAL_FILE && expected != &report.number {
        return Err(Rejection::WrongIdentity);
    }
    if report
        .created
        .zip(report.edited)
        .is_some_and(|(a, b)| b < a)
    {
        return Err(Rejection::InvalidEditedOn);
    }
    for (path, missing) in [
        (
            "eventId",
            report.group.as_deref().is_none_or(|s| s.trim().is_empty()),
        ),
        (
            "subject",
            report
                .subject
                .as_deref()
                .is_none_or(|s| s.trim().is_empty()),
        ),
        (
            "body",
            report.body.as_deref().is_none_or(|s| s.trim().is_empty()),
        ),
        ("version", report.version.is_none()),
        ("createdOn", report.created.is_none()),
        ("editedOn", report.edited.is_none()),
    ] {
        if missing {
            report.gaps.push(format!("$.{path}: unknown or empty"));
        }
    }
    if report.format.as_deref() != Some("text/plain") {
        report
            .gaps
            .push("$.format: missing or unsupported, text extraction skipped".into());
    } else {
        report.claims = super::grammar::extract(report.subject.as_deref(), report.body.as_deref())?;
    }
    Ok(report)
}
