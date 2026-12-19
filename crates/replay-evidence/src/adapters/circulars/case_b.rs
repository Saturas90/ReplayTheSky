//! Offline reconstructions over a small, attributed selection. Public
//! release and synthetic receipt schedules are independent input sets.
use super::{
    grammar,
    reconciliation::{locations, pairing},
};
use crate::app::{Result, StoreError};
use crate::core::{
    UtcTime,
    reconciliation::{Analysis, Edition, evaluate},
    reports::Reading,
};
use serde::Serialize;

#[path = "../../../fixtures/case_b.rs"]
mod data;

#[derive(Clone, Copy, Debug, Serialize)]
pub enum Selection {
    V2Only,
    V2AndPublication,
    Supplemented,
    SyntheticReceipts,
    SyntheticAmendment,
    ComparisonOnly,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub number: &'static str,
    pub public_by: &'static str,
    pub source: &'static str,
    pub evidence: &'static str,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub number: &'static str,
    pub version: Option<&'static str>,
    pub public_by: &'static str,
    pub original: Option<&'static str>,
    pub version_evidence: Option<&'static str>,
    pub passage: &'static str,
    pub subject: &'static str,
    pub body: &'static str,
    pub contextual_references: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    #[serde(flatten)]
    pub source: Source,
    pub available_by: UtcTime,
    pub synthetic_receipts: Vec<UtcTime>,
    pub claims: Vec<Reading>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reconstruction {
    pub mode: &'static str,
    pub cutoff: UtcTime,
    pub attribution: &'static str,
    pub missing_text: Option<Notice>,
    pub reports: Vec<Report>,
    pub reconciliation: Analysis,
}

fn time(input: &str) -> UtcTime {
    input.parse().expect("fixed Case B UTC instant")
}

/// No delivery or archive text is inspected before it becomes eligible.
/// The separate notice is the only evidence allowed to expose missing text.
pub fn replay(selection: Selection, cutoff: UtcTime) -> Result<Reconstruction> {
    use Selection::*;
    use data::*;
    let schedule = match selection {
        SyntheticReceipts => Some(RECEIPTS),
        SyntheticAmendment => Some(AMENDMENT),
        _ => None,
    };
    let mut due: Vec<_> = if let Some(schedule) = schedule {
        schedule
            .iter()
            .map(|&(at, source)| (time(at), source))
            .collect()
    } else {
        let sources = match selection {
            V2Only | V2AndPublication => vec![V2],
            Supplemented => vec![TRIGGER, OPTICAL, V1, V2, PAIR, REFINEMENT],
            ComparisonOnly => vec![TRIGGER, OPTICAL, V1, V2, COMPARISON, REFINEMENT],
            _ => unreachable!(),
        };
        sources
            .into_iter()
            .map(|s| (time(s.public_by), s))
            .collect()
    };
    due.retain(|(at, _)| *at <= cutoff);
    due.sort_by_key(|(at, s)| (*at, s.number, s.version));
    let mut reports = Vec::<Report>::new();
    for (available_by, source) in due {
        if let Some(prior) = reports.iter_mut().find(|r| {
            r.source.number == source.number
                && r.source.version == source.version
                && r.source.body == source.body
                && r.source.subject == source.subject
                && r.source.public_by == source.public_by
        }) {
            prior.synthetic_receipts.push(available_by);
            continue;
        }
        let claims = grammar::extract(Some(source.subject), Some(source.body))
            .map_err(|_| StoreError::InvalidRecord)?;
        reports.push(Report {
            source,
            available_by,
            synthetic_receipts: if schedule.is_some() {
                vec![available_by]
            } else {
                vec![]
            },
            claims,
        });
    }
    let editions = reports
        .iter()
        .map(|report| {
            let source = report.source;
            Ok(Edition {
                number: source.number,
                version: source.version,
                edited_on: None,
                available_by: report.available_by,
                positions: locations(&report.claims)?,
                pairing: pairing(
                    source.subject,
                    source.body,
                    &report.claims,
                    source.number,
                    source.contextual_references,
                ),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let reconciliation = evaluate(editions);
    let missing_text = (matches!(selection, V2AndPublication)
        && time(PUBLICATION.public_by) <= cutoff
        && !reports
            .iter()
            .any(|r| r.source.number == PUBLICATION.number))
    .then_some(PUBLICATION);
    Ok(Reconstruction {
        mode: if schedule.is_some() {
            "synthetic-strict-received"
        } else {
            "strict-public"
        },
        cutoff,
        attribution: "GCN facts in independently authored titles and sentences. Spans refer to these paraphrases. J2000 and stationary targets are normalization assumptions. Unlinked entries are synthetic controls.",
        missing_text,
        reports,
        reconciliation,
    })
}
