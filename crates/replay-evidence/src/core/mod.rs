//! Normalized facts for frozen replays.
mod angles;
pub mod assessment;
mod position;
pub use position::Angle;
pub mod correlation;
pub(crate) mod decimal;
pub mod events;
pub mod lead;
pub mod lookup;
pub mod media;
pub mod reconciliation;
pub mod reports;
pub mod sky;
pub mod time;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type UtcTime = DateTime<Utc>;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Request {
    Circular(String),
    Cone(String),
    History(String),
}

#[derive(Debug, Clone)]
pub struct Delivery<'a> {
    pub received_at: UtcTime,
    pub request: Request,
    pub bytes: &'a [u8],
}

/// A schedule or stored input can lend its request until selection is complete.
pub(crate) struct BorrowedDelivery<'a> {
    pub received_at: UtcTime,
    pub request: &'a Request,
    pub bytes: &'a [u8],
}

/// Select before decoding or computing metadata. Replays use the earliest
/// delivery of identical bytes in the same scope, even after a retry.
pub(crate) fn prefix<'a>(
    schedule: impl Iterator<Item = BorrowedDelivery<'a>>,
    cutoff: UtcTime,
) -> Vec<(BorrowedDelivery<'a>, Vec<UtcTime>)> {
    let mut due: Vec<_> = schedule.filter(|d| d.received_at <= cutoff).collect();
    due.sort_unstable_by_key(|d| (d.received_at, d.request, d.bytes));
    let mut seen = BTreeMap::<_, usize>::new();
    let mut captures: Vec<(BorrowedDelivery<'_>, Vec<_>)> = Vec::new();
    for delivery in due {
        let next = captures.len();
        let index = *seen
            .entry((delivery.request, delivery.bytes))
            .or_insert(next);
        if index == next {
            captures.push((delivery, Vec::new()));
        } else {
            let (first, retries) = &mut captures[index];
            if first.received_at != delivery.received_at
                && retries.last() != Some(&delivery.received_at)
            {
                retries.push(delivery.received_at);
            }
        }
    }
    captures
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub mode: Mode,
    pub cutoff: UtcTime,
    pub entries: Vec<Receipt>,
    pub conflicting_wxt_triggers: Vec<String>,
}

pub(crate) fn trigger_conflicts(entries: &[Receipt]) -> Vec<String> {
    let mut claims = BTreeMap::<&str, BTreeSet<UtcTime>>::new();
    for entry in entries {
        if let Evidence::Circular(report) = &entry.evidence
            && let Some(trigger) = report.trigger_at
        {
            claims.entry(&report.event).or_default().insert(trigger);
        }
    }
    claims
        .into_iter()
        .filter(|(_, times)| times.len() > 1)
        .map(|(event, _)| event.to_owned())
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Mode {
    SyntheticReceived,
    StrictPublic,
    StrictReceived,
    Reconstruction,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub request: Request,
    /// Logical replay instant. In a reconstruction this is the inferred
    /// publication or exposure boundary, never evidence of a local capture.
    pub received_at: UtcTime,
    pub sha256: String,
    #[serde(skip)]
    pub bytes: Vec<u8>,
    pub evidence: Evidence,
    /// Alternate captures of the same scoped bytes in this prefix. These can
    /// answer a request that did not yet exist at the first receipt.
    #[serde(skip)]
    pub(crate) retries: Vec<UtcTime>,
}

impl Receipt {
    pub(crate) fn capture_since(&self, since: UtcTime, cutoff: UtcTime) -> Option<UtcTime> {
        std::iter::once(self.received_at)
            .chain(self.retries.iter().copied())
            .find(|at| (since..=cutoff).contains(at))
    }
}

// Compare normalized facts without counting repeat deliveries as new facts.
impl PartialEq for Receipt {
    fn eq(&self, other: &Self) -> bool {
        self.request == other.request
            && self.received_at == other.received_at
            && self.sha256 == other.sha256
            && self.bytes == other.bytes
            && self.evidence == other.evidence
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Evidence {
    Circular(Box<Circular>),
    Cone(ConeReply),
    History(History),
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Circular {
    pub number: String,
    pub version: Option<String>,
    pub published_at: UtcTime,
    pub trigger_at: Option<UtcTime>,
    pub event: String,
    pub paragraph: String,
    pub paraphrase: String,
    pub positions: Vec<Position>,
    pub mention: Option<Mention>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub instrument: String,
    pub frame: String,
    pub shape: String,
    pub stationary: bool,
    pub ra_deg: Angle,
    pub dec_deg: Angle,
    pub radius_arcsec: Option<Angle>,
    pub confidence: f64,
    pub approximate: bool,
    pub refines: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mention {
    pub object_id: String,
    pub rounded_utc: UtcTime,
    pub band: String,
    pub mag: f64,
    pub sigma_mag: f64,
    pub limit: UpperLimit,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UpperLimit {
    pub band: String,
    pub mag: f64,
    pub observed_at: UtcTime,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConeReply {
    pub origin: String,
    pub ra_deg: Angle,
    pub dec_deg: Angle,
    pub radius_arcsec: Angle,
    pub objects: Vec<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub object_id: String,
    /// Completeness within the frozen selection only, at this rounded second.
    pub complete_bin_utc: Option<UtcTime>,
    pub rows: Vec<Detection>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    pub object_id: String,
    pub candid: String,
    pub jd: String,
    pub observed_at: UtcTime,
    pub time_basis: TimeBasis,
    pub available_at: Option<UtcTime>,
    pub ra_deg: Angle,
    pub dec_deg: Angle,
    pub filter_id: u32,
    pub band: Option<&'static str>,
    pub mag: f64,
    pub sigma_mag: Option<f64>,
    pub positive_difference: Option<bool>,
}

#[derive(Debug, PartialEq, Serialize)]
pub enum TimeBasis {
    AssumedUtcForFixture,
}
