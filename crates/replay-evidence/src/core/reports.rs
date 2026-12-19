//! Reported statements. No document, event or object is merged on the
//! strength of a name, group hint, quotation or angular proximity.
use super::UtcTime;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Serialize, Clone)]
pub struct Span {
    pub field: &'static str,
    pub role: &'static str,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct TriggerDate {
    pub year: Option<i32>,
    pub month: u32,
    pub day: u32,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum Detail {
    Position {
        ra_deg: f64,
        dec_deg: f64,
        frame: Option<&'static str>,
        radius_arcsec: Option<f64>,
        approximate: bool,
        confidence_percent: Option<f64>,
    },
    Photometry {
        band: String,
        mag: f64,
        sigma_mag: Option<f64>,
        date: Option<String>,
        time: Option<String>,
        scale: Option<&'static str>,
    },
    Trigger {
        time: String,
        scale: Option<&'static str>,
        date: Option<TriggerDate>,
    },
    Gap {
        reason: &'static str,
    },
    None,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Reading {
    pub kind: &'static str,
    pub target: Option<String>,
    pub detail: Detail,
    pub passage: Span,
    pub context: Vec<Span>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub number: String,
    pub version: Option<String>,
    pub created_on: Option<UtcTime>,
    pub edited_on: Option<UtcTime>,
    pub received_at: UtcTime,
    pub sha256: String,
    pub payload_sha256: String,
    pub has_alternatives: bool,
    pub subject: Option<String>,
    pub group_hint: Option<String>,
    pub gaps: Vec<String>,
    pub claims: Vec<Reading>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cases {
    pub mode: &'static str,
    pub extractor: &'static str,
    pub cutoff: UtcTime,
    pub reports: Vec<Report>,
    pub trigger_discrepancies: Vec<String>,
}

/// Flag different reported clock readings, without normalizing an unknown
/// scale or inferring dates. Require an unambiguous subject or a name in the
/// trigger clause itself. A bare mention elsewhere cannot supply the scope.
pub(crate) fn discrepancies<'a>(reports: impl IntoIterator<Item = &'a Report>) -> Vec<String> {
    #[derive(Default)]
    struct Readings<'a> {
        clocks: BTreeSet<&'a str>,
        days: BTreeSet<(u32, u32)>,
        years: BTreeSet<i32>,
        unknown_scale: bool,
    }
    let mut times = BTreeMap::<_, Readings<'_>>::new();
    for report in reports {
        let names: Vec<_> = report
            .claims
            .iter()
            .filter(|claim| claim.kind == "event")
            .collect();
        let subjects: BTreeSet<_> = names
            .iter()
            .filter(|name| name.passage.field == "subject")
            .filter_map(|name| name.target.as_deref())
            .collect();
        for claim in &report.claims {
            if let (Some(instrument), Detail::Trigger { time, scale, date }) =
                (&claim.target, &claim.detail)
                && matches!(scale, None | Some("UTC"))
            {
                let local: BTreeSet<_> = names
                    .iter()
                    .filter(|name| {
                        name.passage.field == claim.passage.field
                            && name.passage.start >= claim.passage.start
                            && name.passage.end <= claim.passage.end
                    })
                    .filter_map(|name| name.target.as_deref())
                    .collect();
                let scope = if local.is_empty() {
                    if names.iter().any(|name| {
                        name.target
                            .as_deref()
                            .is_some_and(|id| !subjects.contains(id))
                    }) {
                        continue;
                    }
                    &subjects
                } else {
                    &local
                };
                let mut events = scope.iter();
                let (Some(&event), None) = (events.next(), events.next()) else {
                    continue;
                };
                let readings = times.entry((event, instrument)).or_default();
                readings.clocks.insert(time);
                readings.unknown_scale |= scale.is_none();
                if let Some(date) = date {
                    readings.days.insert((date.month, date.day));
                    readings.years.extend(date.year);
                }
            }
        }
    }
    times
        .into_iter()
        .filter(|(_, readings)| {
            readings.clocks.len() > 1 || readings.days.len() > 1 || readings.years.len() > 1
        })
        .map(|((event, instrument), readings)| {
            let note = if readings.unknown_scale {
                " (reported clocks, scale unknown)"
            } else {
                ""
            };
            format!("{event} · {instrument}{note}")
        })
        .collect()
}
