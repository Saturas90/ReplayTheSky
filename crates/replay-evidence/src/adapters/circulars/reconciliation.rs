//! Derived interpretation. Keep the report-only pipeline's byte spans,
//! identity, serialization and decoder profile intact.
use super::{grammar, replay_with};
use crate::app::{Input, Result, StoreError};
use crate::core::{
    UtcTime,
    reconciliation::{Analysis, Edition, Location, Pairing, Status, evaluate},
    reports::{Cases, Reading, Report, ReportClock, Span, discrepancies},
};
use serde::Serialize;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reconciled {
    pub cases: Cases,
    pub reconciliation: Analysis,
    pub current_trigger_discrepancies: Vec<String>,
}

pub(super) fn locations(claims: &[Reading]) -> Result<Vec<Location<'_>>> {
    claims
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == "position")
        .map(|(i, r)| grammar::location(i, r).ok_or(StoreError::InvalidRecord))
        .collect()
}

/// Only a whole, affirmative subject and explicitly scoped context qualify.
/// Match complete fields so a comparison, quotation or denial cannot supply
/// a positive fragment. Supported example:
/// "EP260101a and GRB 260101B are paired"
/// "References for EP260101a and GRB 260101B: GCNs 70, 71."
pub(super) fn pairing(
    subject: &str,
    body: &str,
    claims: &[Reading],
    number: &str,
    verified_archive_context: bool,
) -> Option<Pairing> {
    let mut names = claims
        .iter()
        .filter(|r| r.kind == "event" && r.passage.field == "subject");
    let (a, b) = (names.next()?, names.next()?);
    if names.next().is_some() {
        return None;
    }
    let (first, second) = (a.target.as_ref()?, b.target.as_ref()?);
    let phrase = format!("{} and {}", a.passage.text, b.passage.text);
    if first == second || subject.trim() != format!("{phrase} are paired") {
        return None;
    }
    let text = body.trim();
    if !verified_archive_context {
        let marker = format!("References for {phrase}: ");
        let list = text.strip_prefix(&marker)?.strip_suffix('.')?;
        let ids = list
            .strip_prefix("GCNs ")
            .or_else(|| list.strip_prefix("GCN "))?;
        let refs: Vec<_> = claims
            .iter()
            .filter(|r| r.kind == "reference")
            .filter_map(|r| r.target.as_deref())
            .collect();
        if refs.is_empty() || refs.contains(&number) || refs.join(", ") != ids {
            return None;
        }
    }
    let start = body.len() - body.trim_start().len();
    Some(Pairing {
        events: [first.clone(), second.clone()],
        context: Span {
            field: "body",
            role: "context",
            start,
            end: start + text.len(),
            text: text.to_owned(),
        },
    })
}

pub(crate) fn reconcile(inputs: &[Input], cutoff: UtcTime) -> Result<Reconciled> {
    reconcile_with(inputs, cutoff, ReportClock::Received, |_, _, _| Ok(()))
}

pub(super) fn reconcile_with(
    inputs: &[Input],
    cutoff: UtcTime,
    clock: ReportClock,
    mut visit: impl FnMut(&Report, Option<&str>, Option<&Pairing>) -> Result<()>,
) -> Result<Reconciled> {
    // The full body is available only during decoding. Keep its verified
    // pairing, then borrow the remaining fields from the finished reports.
    let mut pairings = Vec::new();
    let cases = replay_with(inputs, cutoff, clock, |r, body| {
        let pair = r
            .subject
            .as_deref()
            .zip(body)
            .and_then(|(subject, body)| pairing(subject, body, &r.claims, &r.number, false));
        visit(r, body, pair.as_ref())?;
        pairings.push(pair);
        Ok(())
    })?;
    let editions = cases
        .reports
        .iter()
        .zip(pairings)
        .map(|(r, pairing)| {
            Ok(Edition {
                number: &r.number,
                version: r.version.as_deref(),
                edited_on: r.edited_on,
                available_by: r.available_by(),
                positions: locations(&r.claims)?,
                pairing,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let reconciliation = evaluate(editions);
    let current_trigger_discrepancies = discrepancies(
        cases
            .reports
            .iter()
            .zip(&reconciliation.versions)
            .filter_map(|(report, status)| (*status == Status::Current).then_some(report)),
    );
    Ok(Reconciled {
        cases,
        reconciliation,
        current_trigger_discrepancies,
    })
}
