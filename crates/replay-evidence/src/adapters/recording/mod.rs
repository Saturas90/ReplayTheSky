//! Explicit local recordings. A payload is the exact UTF-8 message in a
//! JSON string, never a path, URL or reserialized JSON object.
mod polling;
mod wxt;

use super::{circulars, json};
use crate::app::{
    MAX_DATA_BYTES,
    recording::{Edition, Entry, Message, Record, Topic, comparison, sweep},
};
use crate::core::{
    UtcTime,
    time::{ExactUtc, Format, Rounding, Time},
};
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, Error, IgnoredAny, MapAccess, Visitor},
};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use std::{borrow::Cow, collections::BTreeMap, fmt};

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_OUTPUT: usize = 4 * 1024 * 1024;
const INVALID: &str = "Invalid recording envelope";
const TOO_LARGE: &str = "Replay exceeds the output budget";
type Fields<'a> = BTreeMap<String, &'a RawValue>;

// Decode key escapes as bytes so even a lone surrogate in an unrelated
// key waits for full string validation when the record becomes eligible.
struct Clock(&'static str);

impl<'de> Visitor<'de> for Clock {
    type Value = Option<ExactUtc>;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a recording row with one clock")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut row: A) -> Result<Self::Value, A::Error> {
        #[derive(Deserialize)]
        #[serde(transparent)]
        struct Key<'a>(#[serde(borrow)] Cow<'a, [u8]>);

        let mut time = None;
        while let Some(Key(key)) = row.next_key()? {
            let is_clock = match self.0 {
                "requestedAt" => key.as_ref() == b"requestedAt",
                _ => matches!(key.as_ref(), b"receivedAt" | b"scheduledAt"),
            };
            if is_clock {
                if key.as_ref() != self.0.as_bytes() || time.is_some() {
                    return Err(A::Error::custom(INVALID));
                }
                time = Some(row.next_value()?);
            } else {
                row.next_value::<IgnoredAny>()?;
            }
        }
        Ok(time)
    }
}

fn fields(raw: &str) -> Result<Fields<'_>, &'static str> {
    Ok(json::object(raw)
        .map_err(|_| INVALID)?
        .into_iter()
        .collect())
}

fn field<T: DeserializeOwned>(row: &mut Fields<'_>, key: &str) -> Result<Option<T>, &'static str> {
    row.remove(key)
        .map(|r| serde_json::from_str(r.get()).map_err(|_| INVALID))
        .transpose()
        .map(Option::flatten)
}

fn decode(topic: Topic, payload: &str) -> Result<Edition, String> {
    if payload.len() > MAX_DATA_BYTES {
        return Err("TooLarge".into());
    }
    let members = json::object(payload).map_err(|_| "InvalidEvidence")?;
    match topic {
        Topic::Wxt => wxt::decode(members).map_err(String::from),
        Topic::Circulars => {
            // A lone unknown member remains a Circular extraction gap.
            if wxt::has_identity(&members) {
                return Err("WrongIdentity".into());
            }
            circulars::recorded(payload.as_bytes()).map_err(|why| format!("{why:?}"))
        }
    }
}

fn parse_cutoff(cutoff: Option<&str>) -> Result<Option<UtcTime>, &'static str> {
    cutoff
        .map(|raw| {
            Time::parse(raw, Format::Utc, Rounding::Exact)
                .filter(|t| t.earliest == t.latest)
                .and_then(|t| t.latest.utc())
                .ok_or("Invalid cutoff")
        })
        .transpose()
}

struct Input<'a> {
    mode: &'static str,
    clock: &'static str,
    rows: Vec<&'a RawValue>,
}

fn input<'a>(bytes: &'a [u8], key: &str) -> Result<Input<'a>, &'static str> {
    if bytes.len() > MAX_BYTES {
        return Err("Recording exceeds the input budget");
    }
    let mut root = fields(std::str::from_utf8(bytes).map_err(|_| INVALID)?)?;
    let (mode, clock) = match field::<String>(&mut root, "mode")?.as_deref() {
        Some("strict-received") => ("strict-received", "receivedAt"),
        Some("synthetic-strict-received") => ("synthetic-strict-received", "scheduledAt"),
        _ => return Err(INVALID),
    };
    let raw = root.remove(key).ok_or(INVALID)?;
    if !root.is_empty() {
        return Err(INVALID);
    }
    let rows = json::array(raw.get().as_bytes()).map_err(|_| INVALID)?;
    Ok(Input { mode, clock, rows })
}

fn instant(raw: &RawValue, clock: &'static str) -> Result<UtcTime, &'static str> {
    let ExactUtc(at) = serde_json::Deserializer::from_str(raw.get())
        .deserialize_map(Clock(clock))
        .map_err(|_| INVALID)?
        .ok_or("Missing receipt or schedule time")?;
    Ok(at)
}

fn topic(row: &mut Fields<'_>) -> Result<Topic, &'static str> {
    // Serde enum decoding alone would also accept {"gcn.circulars":null}.
    let topic = row
        .remove("topic")
        .filter(|raw| raw.get().starts_with('"'))
        .ok_or(INVALID)?;
    serde_json::from_str(topic.get()).map_err(|_| INVALID)
}

fn message(
    payload: &str,
    decoded: Result<Edition, String>,
    budget: &mut usize,
) -> Result<Message, &'static str> {
    if let Ok(edition) = &decoded {
        // Unknown Circular fields can amplify into many diagnostics.
        for gap in &edition.gaps {
            *budget = budget.checked_sub(gap.len()).ok_or(TOO_LARGE)?;
        }
    }
    Ok(Message {
        sha256: format!("{:x}", Sha256::digest(payload.as_bytes())),
        decoded,
    })
}

fn records(
    input: Input<'_>,
    cutoff: Option<UtcTime>,
    budget: &mut usize,
) -> Result<Vec<Record>, &'static str> {
    let mut records = Vec::new();
    for raw in input.rows {
        let at = instant(raw, input.clock)?;
        if cutoff.is_some_and(|end| end < at) {
            continue;
        }
        let mut row = fields(raw.get())?;
        row.remove(input.clock);
        let topic = topic(&mut row)?;
        let partition = field::<i32>(&mut row, "partition")?;
        let offset = field::<i64>(&mut row, "offset")?;
        if partition.is_some_and(|p| p < 0) || offset.is_some_and(|o| o < 0 || partition.is_none())
        {
            return Err(INVALID);
        }
        let entry = match field::<String>(&mut row, "event")?.as_deref() {
            Some("disconnect") if offset.is_none() => Entry::Disconnect,
            Some("reconnect") if offset.is_none() => Entry::Reconnect,
            None => {
                let broker_at = field::<ExactUtc>(&mut row, "brokerAt")?.map(|t| t.0);
                let processed_at = field::<ExactUtc>(&mut row, "processedAt")?.map(|t| t.0);
                if broker_at.is_some_and(|t| t > at) || processed_at.is_some_and(|t| t < at) {
                    return Err(INVALID);
                }
                let payload = field::<String>(&mut row, "payload")?.ok_or(INVALID)?;
                Entry::Delivery {
                    broker_at,
                    processed_at: processed_at.filter(|t| cutoff.is_none_or(|end| *t <= end)),
                    message: message(&payload, decode(topic, &payload), budget)?,
                }
            }
            _ => return Err(INVALID),
        };
        if !row.is_empty() {
            return Err(INVALID);
        }
        records.push(Record {
            at,
            topic,
            partition,
            offset,
            entry,
        });
    }
    Ok(records)
}

fn output(view: &impl serde::Serialize) -> Result<Vec<u8>, &'static str> {
    let output = serde_json::to_vec(view).map_err(|_| TOO_LARGE)?;
    if output.len() > MAX_OUTPUT {
        return Err(TOO_LARGE);
    }
    Ok(output)
}

/// A bad envelope has no trustworthy place in the recording. A bad message
/// at a valid receipt instead remains visible, including its raw digest.
pub fn replay(bytes: &[u8], cutoff: Option<&str>) -> Result<Vec<u8>, &'static str> {
    let input = input(bytes, "records")?;
    let mode = input.mode;
    let cutoff = parse_cutoff(cutoff)?;
    let mut budget = MAX_OUTPUT;
    let mut records = records(input, cutoff, &mut budget)?;
    output(&sweep(mode, cutoff, &mut records))
}

/// Compare first local receipts at one inclusive cutoff. The two files
/// supply the clock evidence, no broker or external service is consulted.
pub fn compare(
    recording: &[u8],
    archive: &[u8],
    cutoff: Option<&str>,
) -> Result<Vec<u8>, &'static str> {
    let stream = input(recording, "records")?;
    let polls = input(archive, "polls")?;
    let mode = stream.mode;
    if mode != polls.mode {
        return Err("Recording and archive clocks differ");
    }
    let cutoff = parse_cutoff(cutoff)?;
    let mut budget = MAX_OUTPUT;
    let mut records = records(stream, cutoff, &mut budget)?;
    let archive = polling::select(polls, cutoff, &mut budget)?;
    output(&comparison::compare(
        sweep(mode, cutoff, &mut records),
        &archive,
    )?)
}
