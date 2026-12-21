//! Only the latest report overview can include a last-visit comparison.
use super::{
    Workspace,
    http::{SavedLookup, identifier},
};
use replay_evidence::adapters::sqlite::{EventView, LookupPin};
use replay_evidence::app::{Repository, Result, StoreError, sync::Mode};
use replay_evidence::core::{
    UtcTime,
    events::EventFilter,
    reports::ReportClock,
    time::{self, Format, Rounding, Time},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub struct Query {
    revision: Option<String>,
    lookup: Option<SavedLookup>,
    at: Option<UtcTime>,
    clock: ReportClock,
    review: Option<String>,
    filter: EventFilter,
}

fn utc(value: &str) -> Option<UtcTime> {
    let (whole, fraction) = value.strip_suffix('Z')?.split_at_checked(19)?;
    if whole.as_bytes()[10] != b'T'
        || (!fraction.is_empty()
            && !(fraction.starts_with('.')
                && (2..=10).contains(&fraction.len())
                && fraction[1..].bytes().all(|c| c.is_ascii_digit())))
    {
        return None;
    }
    Time::parse(value, Format::Utc, Rounding::Exact)?
        .latest
        .utc()
}

impl Query {
    pub fn parse(
        revision: Option<String>,
        lookup: Option<SavedLookup>,
        query: &str,
    ) -> Option<Self> {
        // Use the same form encoding as URLSearchParams. Never resolve a
        // client-provided URL, or silently accept two different cutoffs.
        let mut url = reqwest::Url::parse("http://localhost/").ok()?;
        url.set_query(Some(query));
        let mut values = serde_json::Map::new();
        let mut at = None;
        let mut clock = None;
        let mut review = None;
        for (key, value) in url.query_pairs() {
            if value.contains(char::REPLACEMENT_CHARACTER) || value.is_empty() {
                return None;
            }
            if key == "review" {
                if review.is_some()
                    || revision.is_some()
                    || lookup.is_some()
                    || !identifier(&value, 32)
                {
                    return None;
                }
                review = Some(value.into_owned());
                continue;
            }
            if key == "at" {
                if at.is_some() || revision.is_none() {
                    return None;
                }
                at = Some(utc(&value)?);
                continue;
            }
            if key == "clock" {
                if clock.is_some() {
                    return None;
                }
                clock = Some(match value.as_ref() {
                    "received" => ReportClock::Received,
                    "public" => ReportClock::Public,
                    "archive" => ReportClock::Archive,
                    _ => return None,
                });
                continue;
            }
            // A whole-day range includes the final leap second. An explicit
            // 23:59:59.999999999Z must still end before that second.
            let value = match key.as_ref() {
                "until" if value.len() == 10 => {
                    let end = utc(&format!("{value}T23:59:60.999999999Z"))
                        .or_else(|| utc(&format!("{value}T23:59:59.999999999Z")))?;
                    serde_json::to_value(end).ok()?
                }
                "from" | "until" => serde_json::to_value(utc(&value)?).ok()?,
                _ => Value::String(value.into_owned()),
            };
            if values.insert(key.into_owned(), value).is_some() {
                return None;
            }
        }
        if clock.is_some() && at.is_none() {
            return None;
        }
        let filter = serde_json::from_value(Value::Object(values)).ok()?;
        Some(Self {
            revision,
            lookup,
            at,
            clock: clock.unwrap_or(ReportClock::Received),
            review,
            filter,
        })
    }
}

#[derive(Serialize)]
struct Snapshot {
    #[serde(rename = "finkMode")]
    fink_mode: Mode,
    #[serde(rename = "timeVersion")]
    time_version: &'static str,
    synthetic: bool,
    #[serde(flatten)]
    view: EventView,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Acknowledgement {
    revision: String,
}

impl Workspace {
    pub fn events(&self, query: Query) -> Result<Vec<u8>> {
        let Query {
            revision,
            lookup,
            at,
            clock,
            review,
            filter,
        } = query;
        let store = self.store.lock().map_err(|_| StoreError::Database)?;
        let fink_mode = self.provider.mode();
        let view = if let Some(review) = review {
            store.resume_event_review(&review, &filter)?
        } else if revision.is_none() && lookup.is_none() {
            let Some(view) = store.latest_events(&filter)? else {
                return Ok(br#"{"revision":null,"cases":null}"#.to_vec());
            };
            view
        } else {
            let revision = match revision {
                Some(handle) => handle,
                None => store.latest()?.ok_or(StoreError::UnknownRevision)?,
            };
            // A rewind must not read or require the later publication's
            // complete evidence. Its own prefix is independently verified.
            let pin = lookup.as_ref().map(|p| LookupPin {
                revision: &p.revision,
                report_sha256: &p.report,
                mode: fink_mode,
                handle: &p.handle,
            });
            let view = if let Some(cutoff) = at {
                store.events_on(&revision, cutoff, clock, pin, &filter)?
            } else {
                let complete = store.complete_events(&revision, &filter)?;
                if let Some(lookup) = &lookup {
                    let cutoff = complete.assessed.view.cases.cutoff.max(lookup.received);
                    store.events_at(&revision, cutoff, pin, &filter)?
                } else {
                    complete
                }
            };
            if view.assessed.lookup.as_ref().map(|run| run.received_at)
                != lookup.map(|p| p.received)
            {
                return Err(StoreError::UnknownRevision);
            }
            view
        };
        Ok(serde_json::to_vec(&Snapshot {
            fink_mode,
            time_version: time::VERSION,
            synthetic: self.provider.synthetic_receipts(),
            view,
        })?)
    }

    pub fn acknowledge(&self, bytes: &[u8]) -> Result<Vec<u8>> {
        if bytes.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
            return Err(StoreError::InvalidRecord);
        }
        let Acknowledgement { revision } = serde_json::from_slice(bytes)?;
        if !identifier(&revision, 32) {
            return Err(StoreError::InvalidRecord);
        }
        match self
            .writer
            .try_lock()
            .map_err(|_| StoreError::InvalidOperation)?
            .acknowledge_events(&revision)
        {
            Err(StoreError::UnknownRevision) => Err(StoreError::InvalidOperation),
            Err(error) => Err(error),
            Ok(()) => Ok(serde_json::to_vec(&json!({"revision":revision}))?),
        }
    }
}
