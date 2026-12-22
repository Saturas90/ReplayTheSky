//! GCN Circulars. A file has no requested identity. An explicit
//! number is checked against the very same decoder before publication.
pub mod archive;
mod assessment;
pub mod case_b;
pub(crate) use assessment::scoped;
mod decode;
mod grammar;
mod https;
pub use https::GcnHttps;
mod reconciliation;
pub(crate) use crate::app::MAX_ID;
pub(super) use grammar::object as ztf_object;
pub use reconciliation::Reconciled;
pub(crate) use reconciliation::reconcile;

use crate::app::{
    Claim, Document, Extraction, Input, Pipeline, Profile, Rejection, Result, Run, Status,
    StoreError,
};
use crate::core::{
    Delivery, UtcTime,
    reports::{Availability, Cases, Reading, Receipt, Report, ReportClock, discrepancies},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub struct Circulars;

// This reserved request scope cannot coincide with a decimal document number.
pub(crate) const LOCAL_FILE: &str = "local-file";

pub struct ImportResult {
    pub receipt: String,
    pub status: Status,
    pub number: Option<String>,
    pub revision: Option<String>,
}

#[derive(Default)]
struct Publication {
    number: String,
    version: Option<String>,
    created: Option<UtcTime>,
    edited: Option<UtcTime>,
    format: Option<String>,
    subject: Option<String>,
    body: Option<String>,
    group: Option<String>,
    gaps: Vec<String>,
    claims: Vec<Reading>,
}

impl Publication {
    // Keep per-delivery layout, mutable group hints and archive enrichment
    // out of the publication identity, including on retrospective reads.
    fn payload(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&(
            &self.number,
            &self.version,
            self.created,
            self.edited,
            &self.format,
            &self.subject,
            &self.body,
        ))
    }

    fn verify(&self, doc: &crate::app::DocumentVersion) -> Result<()> {
        if self.number != doc.number
            || self.version != doc.token
            || self.created != doc.published_at
            || self.edited != doc.edited_at
            || format!("{:x}", Sha256::digest(self.payload()?)) != doc.payload_sha256
        {
            return Err(StoreError::Unavailable);
        }
        Ok(())
    }
}

/// Check the publication itself, independently of any saved extraction.
pub(super) fn verify_edition(input: &Input) -> Result<()> {
    let doc = input.document.as_ref().ok_or(StoreError::Unavailable)?;
    decode::decode(&input.request, &input.bytes, ReportClock::Public)
        .map_err(|_| StoreError::Unavailable)?
        .verify(doc)
}

impl Pipeline for Circulars {
    const MAX_RECEIPTS: usize = 4096;
    const MAX_INPUT_BYTES: usize = 32 * 1024 * 1024;
    const PROFILE: Profile = Profile {
        extractor: "gcn-text-1",
        rule: "report-only-1",
        parameters: r#"{"namespace":"GCN/Circular","network":false}"#,
        mode: ReportClock::Received.mode(),
    };

    fn extract(&self, delivery: &Delivery<'_>) -> std::result::Result<Extraction, Rejection> {
        let report = decode::decode(&delivery.request, delivery.bytes, ReportClock::Received)?;
        let payload = report.payload().map_err(|_| Rejection::InvalidEvidence)?;
        let mut claims = Vec::with_capacity(report.claims.len());
        for reading in report.claims {
            let span = &reading.passage;
            let detail = serde_json::to_value(&reading).map_err(|_| Rejection::InvalidEvidence)?;
            claims.push(Claim {
                pointer: format!("/{}#bytes={}-{}", span.field, span.start, span.end),
                interpretation: reading.kind.into(),
                event: if reading.kind == "event" {
                    reading.target
                } else {
                    None
                },
                detail,
            });
        }
        Ok(Extraction {
            document: Some(Document {
                number: report.number,
                version: report.version,
                edited_at: report.edited,
                published_at: report.created,
                payload,
                claims,
            }),
            context: Some(json!({"groupHint": report.group, "gaps": report.gaps})),
            observations: vec![],
        })
    }

    fn evaluate(&self, inputs: &[Input], cutoff: UtcTime) -> Result<Run> {
        Ok(Run {
            evaluation: serde_json::to_value(replay(inputs, cutoff)?)?,
            candidates: vec![],
        })
    }
}

/// The repository supplies the pinned, chronological receipt prefix. Re-read
/// verified inputs with the pinned extractor to return exact source passages.
/// Charge even repetitions against the input budget, and each eligible
/// publication against the bounded serialized view before retaining it.
pub(crate) fn replay(inputs: &[Input], cutoff: UtcTime) -> Result<Cases> {
    replay_with(inputs, cutoff, ReportClock::Received, |_, _| Ok(()))
}

fn replay_with(
    inputs: &[Input],
    cutoff: UtcTime,
    clock: ReportClock,
    mut visit: impl FnMut(&Report, Option<&str>) -> Result<()>,
) -> Result<Cases> {
    let mut versions = BTreeSet::new();
    let mut reports = vec![];
    let mut source_budget = Circulars::MAX_INPUT_BYTES;
    let mut output_budget = 8 * 1024 * 1024_usize;
    // A caller can supply a larger pinned membership than this prefix.
    // Rebuild conflicts from eligible payloads using the store's M2 scope.
    // Non-receipt clocks have already selected and verified the version
    // prefix before opening any files. Recheck each date against its bytes.
    let eligible = || {
        inputs
            .iter()
            .filter(|i| clock != ReportClock::Received || i.received_at <= cutoff)
    };
    let mut variants = BTreeMap::<_, BTreeSet<_>>::new();
    for (index, input) in eligible().enumerate() {
        source_budget = source_budget
            .checked_sub(input.bytes.len())
            .ok_or(StoreError::EvaluationTooLarge)?;
        if index >= Circulars::MAX_RECEIPTS {
            return Err(StoreError::EvaluationTooLarge);
        }
        let doc = input.document.as_ref().ok_or(StoreError::InvalidRecord)?;
        variants
            .entry(identity(doc))
            .or_default()
            .insert(&doc.payload_sha256);
    }
    for input in eligible() {
        let doc = input.document.as_ref().ok_or(StoreError::InvalidRecord)?;
        if !versions.insert((&doc.number, &doc.payload_sha256)) {
            continue;
        }
        let source = decode::decode(&input.request, &input.bytes, clock)
            .map_err(|_| StoreError::InvalidRecord)?;
        let availability = if clock == ReportClock::Received {
            Availability::Received(Receipt {
                received_at: input.received_at,
                sha256: input.sha256.clone(),
            })
        } else {
            source.verify(doc)?;
            let (available_by, basis) = clock
                .release(
                    source.version.as_deref(),
                    source.created,
                    source.edited,
                    input.received_at,
                )
                .filter(|(at, _)| *at <= cutoff)
                .ok_or(StoreError::Unavailable)?;
            Availability::Release {
                available_by,
                basis,
            }
        };
        let report = Report {
            number: source.number,
            version: source.version,
            created_on: source.created,
            edited_on: source.edited,
            availability,
            payload_sha256: doc.payload_sha256.clone(),
            has_alternatives: variants[&identity(doc)].len() > 1,
            subject: source.subject,
            group_hint: source.group,
            gaps: source.gaps,
            claims: source.claims,
        };
        // Account for a prefix changing true back to the longer false spelling.
        let size = serde_json::to_vec(&report)?.len() + usize::from(report.has_alternatives);
        output_budget = output_budget
            .checked_sub(size)
            .ok_or(StoreError::EvaluationTooLarge)?;
        visit(&report, source.body.as_deref())?;
        reports.push(report);
    }
    Ok(Cases {
        mode: clock.mode(),
        extractor: Circulars::PROFILE.extractor,
        cutoff,
        trigger_discrepancies: discrepancies(&reports),
        reports,
    })
}

fn identity(doc: &crate::app::DocumentVersion) -> (&str, Option<&str>, Option<UtcTime>) {
    crate::core::reports::edition_key(&doc.number, doc.token.as_deref(), doc.edited_at)
}

/// Recorded messages have no requested archive number. Keep wrapper gaps
/// with this delivery, outside the same payload digest used by the store.
pub(super) fn recorded(
    bytes: &[u8],
) -> std::result::Result<crate::app::recording::Edition, Rejection> {
    let report = decode::document(bytes, LOCAL_FILE)?;
    let payload = report.payload().map_err(|_| Rejection::InvalidEvidence)?;
    Ok(crate::app::recording::Edition {
        id: report.number,
        version: report.version,
        edited_on: report.edited,
        payload_sha256: format!("{:x}", Sha256::digest(payload)),
        source: json!({"createdOn": report.created, "editedOn": report.edited}),
        gaps: report.gaps,
    })
}
