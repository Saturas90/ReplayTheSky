//! Sweep a selected recording. The timeline is additive, including failures
//! and offset gaps. Only the edition index describes the final prefix.
pub(crate) mod comparison;

use crate::core::{UtcTime, reports::edition_key, time};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize, Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum Topic {
    #[serde(rename = "gcn.circulars")]
    Circulars,
    #[serde(rename = "gcn.notices.einstein_probe.wxt.alert")]
    Wxt,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Edition {
    pub id: String,
    pub version: Option<String>,
    #[serde(skip)]
    pub edited_on: Option<UtcTime>,
    pub payload_sha256: String,
    pub source: Value,
    #[serde(skip)]
    pub gaps: Vec<String>,
}

impl Edition {
    fn key(&self) -> (&str, Option<&str>, Option<UtcTime>) {
        edition_key(&self.id, self.version.as_deref(), self.edited_on)
    }
}

pub(crate) struct Message {
    pub sha256: String,
    pub decoded: Result<Edition, String>,
}

pub(crate) enum Entry {
    Disconnect,
    Reconnect,
    Delivery {
        broker_at: Option<UtcTime>,
        processed_at: Option<UtcTime>,
        message: Message,
    },
}

pub(crate) struct Record {
    pub at: UtcTime,
    pub topic: Topic,
    pub partition: Option<i32>,
    pub offset: Option<i64>,
    pub entry: Entry,
}

#[derive(Serialize)]
struct Batch<'a> {
    at: UtcTime,
    events: Vec<Event<'a>>,
}

#[derive(Serialize)]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Event<'a> {
    Disconnect {
        topic: Topic,
        partition: Option<i32>,
    },
    Reconnect {
        topic: Topic,
        partition: Option<i32>,
    },
    Processed {
        delivery: usize,
    },
    Delivery {
        delivery: usize,
        topic: Topic,
        partition: Option<i32>,
        offset: Option<String>,
        overlap: Option<bool>,
        gap_before: Option<Gap>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        additional_gaps_before: Vec<Gap>,
        broker_at: Option<UtcTime>,
        sha256: &'a str,
        #[serde(flatten)]
        result: Outcome<'a>,
    },
}

#[derive(Serialize)]
struct Gap {
    from: String,
    through: String,
}

#[derive(Default)]
struct Offsets {
    previous: Option<i64>,
    // Disjoint inclusive ranges already observed or reported as gaps.
    accounted: BTreeMap<i64, i64>,
}

impl Offsets {
    fn observe(&mut self, offset: i64) -> (bool, Vec<Gap>) {
        let overlap = self
            .accounted
            .last_key_value()
            .is_some_and(|(_, &high)| offset <= high);
        // A rewind establishes a new starting point. Only forward movement
        // exposes gaps, even when the new offset is below the old maximum.
        let lower = self
            .previous
            .replace(offset)
            .map_or(offset, |p| p.min(offset));
        let (mut start, mut end) = (offset, offset);
        let mut gaps = vec![];
        // Merge the traversed ranges from right to left. A single jump can
        // cross previously seen offsets, splitting the missing interval.
        while let Some((&lo, &hi)) = self.accounted.range(..=start).next_back()
            && hi >= lower
        {
            if start - hi > 1 {
                gaps.push(Gap {
                    from: (hi + 1).to_string(),
                    through: (start - 1).to_string(),
                });
            }
            start = lo;
            end = end.max(hi);
            self.accounted.remove(&lo);
        }
        self.accounted.insert(start, end);
        (overlap, gaps)
    }
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
enum Outcome<'a> {
    Rejected { reason: &'a str },
    Duplicate { edition: usize, gaps: &'a [String] },
    Accepted { edition: usize, gaps: &'a [String] },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary<'a> {
    edition: usize,
    topic: Topic,
    first_at: UtcTime,
    has_alternatives: bool,
    #[serde(flatten)]
    data: &'a Edition,
}

#[derive(Serialize)]
pub(crate) struct Replay<'a> {
    mode: &'static str,
    conversion: &'static str,
    cutoff: Option<UtcTime>,
    batches: Vec<Batch<'a>>,
    editions: Vec<Summary<'a>>,
}

pub(crate) fn sweep<'a>(
    mode: &'static str,
    cutoff: Option<UtcTime>,
    records: &'a mut [Record],
) -> Replay<'a> {
    // At a tie, visit offsets in order so an entire batch cannot create a
    // spurious gap. Otherwise preserve the recording's order within a stream.
    records.sort_by_key(|r| (r.at, r.topic, r.partition, r.offset));
    let mut variants = BTreeMap::<_, BTreeSet<_>>::new();
    for row in records.iter() {
        if let Entry::Delivery {
            message:
                Message {
                    decoded: Ok(edition),
                    ..
                },
            ..
        } = &row.entry
        {
            variants
                .entry((row.topic, edition.key()))
                .or_default()
                .insert(&edition.payload_sha256);
        }
    }

    let mut timeline = BTreeMap::<_, Vec<Event>>::new();
    let mut processed = Vec::new();
    let mut offsets = BTreeMap::<_, Offsets>::new();
    let mut seen = BTreeMap::new();
    let mut editions = Vec::new();
    let mut delivery = 0;
    for row in records.iter() {
        let topic = row.topic;
        let partition = row.partition;
        let events = timeline.entry(row.at).or_default();
        let Entry::Delivery {
            broker_at,
            processed_at,
            message: Message { sha256, decoded },
        } = &row.entry
        else {
            events.push(if matches!(row.entry, Entry::Disconnect) {
                Event::Disconnect { topic, partition }
            } else {
                Event::Reconnect { topic, partition }
            });
            continue;
        };
        delivery += 1;
        if let Some(at) = processed_at {
            processed.push((*at, delivery));
        }
        let (overlap, gaps) = if let (Some(partition), Some(offset)) = (partition, row.offset) {
            let (overlap, gaps) = offsets
                .entry((topic, partition))
                .or_default()
                .observe(offset);
            (Some(overlap), gaps)
        } else {
            (None, vec![])
        };
        let mut gaps = gaps.into_iter();
        let result = match decoded {
            Err(reason) => Outcome::Rejected { reason },
            Ok(data) => {
                let next = editions.len() + 1;
                let edition = *seen.entry((topic, &data.payload_sha256)).or_insert(next);
                let gaps = &data.gaps;
                if edition == next {
                    editions.push(Summary {
                        edition,
                        topic,
                        first_at: row.at,
                        has_alternatives: variants[&(topic, data.key())].len() > 1,
                        data,
                    });
                    Outcome::Accepted { edition, gaps }
                } else {
                    Outcome::Duplicate { edition, gaps }
                }
            }
        };
        events.push(Event::Delivery {
            delivery,
            topic,
            partition,
            offset: row.offset.map(|o| o.to_string()),
            overlap,
            gap_before: gaps.next(),
            additional_gaps_before: gaps.collect(),
            broker_at: *broker_at,
            sha256,
            result,
        });
    }
    for (at, delivery) in processed {
        timeline
            .entry(at)
            .or_default()
            .push(Event::Processed { delivery });
    }
    Replay {
        mode,
        cutoff,
        conversion: time::VERSION,
        batches: timeline
            .into_iter()
            .map(|(at, events)| Batch { at, events })
            .collect(),
        editions,
    }
}
