//! Compare two independently selected receipt histories. Transport and
//! request outcomes stay visible even when a later attempt succeeds.
use super::{Batch, Edition, Message, Replay, Topic};
use crate::core::{UtcTime, time::Tai};
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;

#[derive(Serialize)]
#[serde(tag = "scope", rename_all = "camelCase")]
pub(crate) enum Scope {
    Document { id: String, version: Option<String> },
    Page { page: u32 },
    Archive,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Poll {
    pub requested_at: UtcTime,
    pub topic: Topic,
    #[serde(flatten)]
    pub scope: Scope,
    #[serde(flatten)]
    pub result: PollResult,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub(crate) enum PollResult {
    Pending,
    Failed {
        at: UtcTime,
    },
    Partial {
        at: UtcTime,
    },
    Empty {
        at: UtcTime,
    },
    Success {
        at: UtcTime,
        #[serde(rename = "hasMore")]
        has_more: Option<bool>,
        messages: Vec<Message>,
    },
}

impl Serialize for Message {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(
            tag = "status",
            rename_all = "camelCase",
            rename_all_fields = "camelCase"
        )]
        enum Outcome<'a> {
            Accepted {
                sha256: &'a str,
                payload_sha256: &'a str,
                gaps: &'a [String],
            },
            Rejected {
                sha256: &'a str,
                reason: &'a str,
            },
        }
        let sha256 = &self.sha256;
        match &self.decoded {
            Ok(data) => Outcome::Accepted {
                sha256,
                payload_sha256: &data.payload_sha256,
                gaps: &data.gaps,
            },
            Err(reason) => Outcome::Rejected { sha256, reason },
        }
        .serialize(serializer)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Evidence<'a> {
    topic: Topic,
    #[serde(flatten)]
    data: &'a Edition,
    has_alternatives: bool,
    recording_edition: Option<usize>,
    recording_at: Option<UtcTime>,
    archive_at: Option<UtcTime>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Latency<'a> {
    #[serde(flatten)]
    evidence: Evidence<'a>,
    archive_minus_recording_ns: String,
}

#[derive(Serialize)]
pub(crate) struct Comparison<'a> {
    mode: &'static str,
    conversion: &'static str,
    cutoff: Option<UtcTime>,
    recording: Vec<Batch<'a>>,
    archive: &'a [Poll],
    latencies: Vec<Latency<'a>>,
    unmatched: Vec<Evidence<'a>>,
}

pub(crate) fn compare<'a>(
    replay: Replay<'a>,
    archive: &'a [Poll],
) -> Result<Comparison<'a>, &'static str> {
    // Both decoders include the exact identifier and version (including
    // absence) in the publication digest. A wrapper is only receipt evidence.
    let mut editions = BTreeMap::new();
    for row in replay.editions {
        editions.insert(
            (row.topic, &row.data.payload_sha256),
            Evidence {
                topic: row.topic,
                data: row.data,
                has_alternatives: row.has_alternatives,
                recording_edition: Some(row.edition),
                recording_at: Some(row.first_at),
                archive_at: None,
            },
        );
    }
    for poll in archive {
        let PollResult::Success { at, messages, .. } = &poll.result else {
            continue;
        };
        for message in messages {
            let Ok(data) = &message.decoded else { continue };
            let row = editions
                .entry((poll.topic, &data.payload_sha256))
                .or_insert(Evidence {
                    topic: poll.topic,
                    data,
                    has_alternatives: false,
                    recording_edition: None,
                    recording_at: None,
                    archive_at: None,
                });
            if row.archive_at.is_none_or(|old| *at < old) {
                row.archive_at = Some(*at);
            }
        }
    }
    let mut counts = BTreeMap::new();
    for row in editions.values() {
        *counts.entry((row.topic, row.data.key())).or_insert(0) += 1;
    }
    let mut latencies = vec![];
    let mut unmatched = vec![];
    for mut evidence in editions.into_values() {
        evidence.has_alternatives = counts[&(evidence.topic, evidence.data.key())] > 1;
        if let (Some(a), Some(r)) = (evidence.archive_at, evidence.recording_at) {
            let ticks = |t| {
                Tai::from_utc(t)
                    .map(Tai::nanoseconds)
                    .ok_or("Unsupported receipt time")
            };
            latencies.push(Latency {
                archive_minus_recording_ns: (ticks(a)? - ticks(r)?).to_string(),
                evidence,
            });
        } else {
            unmatched.push(evidence);
        }
    }
    Ok(Comparison {
        mode: replay.mode,
        conversion: replay.conversion,
        cutoff: replay.cutoff,
        recording: replay.batches,
        archive,
        latencies,
        unmatched,
    })
}
