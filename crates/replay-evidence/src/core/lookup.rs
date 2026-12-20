//! One explicit refresh of a selected source report. The caller pins a
//! revision and supplies successful pages belonging to this refresh only.
mod evaluate;

use super::{Angle, UtcTime, correlation::MentionState, reconciliation::Anchor, time::ExactUtc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct ObjectId(pub(crate) String);

impl ObjectId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Circle {
    pub(crate) centre_deg: [String; 2],
    pub(crate) radius_arcsec: String,
}

impl Circle {
    pub fn centre_deg(&self) -> [&str; 2] {
        self.centre_deg.each_ref().map(String::as_str)
    }

    pub fn radius_arcsec(&self) -> &str {
        &self.radius_arcsec
    }
}

/// Only validated report fields or a decoded cone can supply parameters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Lookup {
    Cone(Circle),
    History(ObjectId),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub policy: &'static str,
    pub report: usize,
    pub report_sha256: String,
    pub report_cutoff: UtcTime,
}

#[derive(Debug)]
pub(crate) struct Description {
    pub anchor: Anchor,
    pub object: ObjectId,
    pub utc: Option<UtcTime>,
    pub band: String,
    pub mag: String,
    pub sigma_mag: Option<String>,
    pub rounding: String,
}

#[derive(Debug)]
pub struct Plan {
    pub(crate) scope: Scope,
    pub(crate) seeds: BTreeMap<Lookup, Vec<Origin>>,
    pub(crate) descriptions: Vec<Description>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quarantine {
    pub row: usize,
    pub field: &'static str,
    pub reason: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConeRow {
    pub row: usize,
    pub object_id: ObjectId,
}

/// Original scientific decimal spellings and selected uninterpreted metadata.
/// The REST JD scale and historical public availability are unknown.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measurement {
    pub row: usize,
    pub object_id: ObjectId,
    pub candid: String,
    pub jd: String,
    pub filter_id: u32,
    pub band: Option<&'static str>,
    pub ra_deg: String,
    pub dec_deg: String,
    pub mag: String,
    pub sigma_mag: Option<String>,
    pub metadata: BTreeMap<&'static str, String>,
    #[serde(skip)]
    pub(crate) decimal_metadata: &'static [&'static str],
    pub synthetic_start_utc: Option<UtcTime>,
    #[serde(skip)]
    pub(crate) centre: [Angle; 2],
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PageState {
    Last,
    More,
    Truncated,
}

/// Synthetic controls travel outside provider bytes. The bin denotes only
/// the controlled selection and only if every page was received intact.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Synthetic {
    #[serde(deserialize_with = "unique_starts")]
    pub start_utc_by_candid: BTreeMap<String, UtcTime>,
    #[serde(default, deserialize_with = "optional_bin")]
    pub complete_bin_utc: Option<UtcTime>,
}

fn optional_bin<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<UtcTime>, D::Error> {
    Ok(Option::<ExactUtc>::deserialize(d)?.map(|bin| bin.0))
}

fn unique_starts<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<BTreeMap<String, UtcTime>, D::Error> {
    struct Starts;
    impl<'de> serde::de::Visitor<'de> for Starts {
        type Value = BTreeMap<String, UtcTime>;

        fn expecting(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            out.write_str("one synthetic start per detection")
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut starts = BTreeMap::new();
            while let Some((id, ExactUtc(at))) = map.next_entry()? {
                if starts.insert(id, at).is_some() {
                    return Err(serde::de::Error::custom("duplicate synthetic detection ID"));
                }
            }
            Ok(starts)
        }
    }
    de.deserialize_map(Starts)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    #[serde(skip)]
    pub(crate) query: Lookup,
    pub number: u32,
    pub state: PageState,
    pub received_at: UtcTime,
    pub sha256: String,
    pub synthetic: bool,
    pub complete_bin_utc: Option<UtcTime>,
    pub objects: Vec<ConeRow>,
    pub detections: Vec<Measurement>,
    pub quarantine: Vec<Quarantine>,
    /// Zero-based row and member offsets, never raw untrusted field names.
    pub unknown_fields: Vec<(usize, usize)>,
}

/// Every anchor resolves against the pinned report view. A returned object
/// points back through a cone request to all its contributing positions.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    Position(Anchor),
    Named(Anchor),
    Returned { cone: usize, page: u32, row: usize },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work<'a> {
    pub query: Lookup,
    pub origins: Vec<Origin>,
    pub pages: Vec<&'a Page>,
    pub next_page: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spatial<'a> {
    pub cone: usize,
    pub history: usize,
    pub page: u32,
    pub row: usize,
    pub candid: &'a str,
    pub separation_arcsec: f64,
    /// Central comparison only. An optical error radius is unknown.
    pub inside: bool,
    pub candidate: bool,
}

/// Indices in this evaluation's requests. The history may already have
/// answered a named lookup before this cone first returned the object.
#[derive(Debug, Serialize)]
pub struct PendingFollowup {
    pub cone: usize,
    pub history: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment<'a> {
    pub origin: Anchor,
    pub state: MentionState,
    pub possible: BTreeSet<&'a str>,
    pub reason: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation<'a> {
    pub scope: &'a Scope,
    pub cutoff: UtcTime,
    pub requests: Vec<Work<'a>>,
    pub conflicting_candids: BTreeSet<&'a str>,
    pub pending_followups: Vec<PendingFollowup>,
    pub spatial: Vec<Spatial<'a>>,
    pub attachments: Vec<Attachment<'a>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidRefresh {
    WrongScope,
    InconsistentPages,
    TooLarge,
}
