//! Bridge the existing normalized fixtures to the same port as local imports.
mod bounds;
use super::{decode_evidence, snapshot_from};
use crate::app::*;
use crate::core::correlation::{Source, evaluate};
use crate::core::{Angle, BorrowedDelivery, Delivery, Evidence, Snapshot, UtcTime};
use serde_json::{Value, json, value::RawValue};
use std::collections::{BTreeMap, BTreeSet};

// Only called after the closed fixture decoder has validated every field and
// rejected duplicate keys. The fixture itself is the publication. Canonicalize
// layout, field order and string escapes without projecting numbers to f64.
fn publication(value: &RawValue, out: &mut Vec<u8>) -> serde_json::Result<()> {
    let raw = value.get();
    match raw.as_bytes()[0] {
        b'{' => {
            let fields: BTreeMap<String, &RawValue> = serde_json::from_str(raw)?;
            out.push(b'{');
            for (index, (key, item)) in fields.into_iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                serde_json::to_writer(&mut *out, &key)?;
                out.push(b':');
                publication(item, out)?;
            }
            out.push(b'}');
        }
        b'[' => {
            let items: Vec<&RawValue> = serde_json::from_str(raw)?;
            out.push(b'[');
            for (index, item) in items.into_iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                publication(item, out)?;
            }
            out.push(b']');
        }
        b'"' => serde_json::to_writer(out, &serde_json::from_str::<String>(raw)?)?,
        _ => out.extend_from_slice(raw.as_bytes()),
    }
    Ok(())
}

pub(super) fn replay(inputs: &[Input], cutoff: UtcTime) -> Result<Snapshot> {
    // The store returns chronological receipts. Equal publications in different
    // wrappers add audit history only. Preserve every search response because
    // even an identical retry may be the first answer after a new request.
    let mut versions = BTreeSet::new();
    let deliveries = inputs
        .iter()
        .filter(|input| {
            input.received_at <= cutoff
                && input.document.as_ref().is_none_or(|doc| {
                    versions.insert((&doc.number, &doc.token, doc.edited_at, &doc.payload_sha256))
                })
        })
        .map(|input| BorrowedDelivery {
            received_at: input.received_at,
            request: &input.request,
            bytes: &input.bytes,
        });
    snapshot_from(deliveries, cutoff).map_err(|_| StoreError::InvalidRecord)
}

impl Pipeline for Frozen {
    const PROFILE: Profile = Profile {
        extractor: "normalized-1",
        rule: "point-1",
        parameters: r#"{"radiusCapArcsec":20,"timeBasis":"assumed-utc-fixture"}"#,
        mode: "synthetic-received",
    };

    fn extract(&self, delivery: &Delivery<'_>) -> std::result::Result<Extraction, Rejection> {
        let evidence = decode_evidence(
            &delivery.request,
            delivery.bytes,
            delivery.received_at,
            None,
        )
        .map_err(|_| Rejection::InvalidEvidence)?;
        let mut facts = Extraction::default();
        match evidence {
            Evidence::Circular(report) => {
                // Every position repeats these keys in derived requests. Limit
                // this expansion before cloning claims or evaluating the run.
                let keys = report.event.len() + report.number.len();
                if keys.saturating_mul(report.positions.len()) > MAX_DATA_BYTES {
                    return Err(Rejection::TooLarge);
                }
                let mut claims = Vec::new();
                let mut push = |pointer: String, kind: &str, detail: Value| {
                    claims.push(Claim {
                        pointer,
                        event: Some(report.event.clone()),
                        interpretation: kind.to_owned(),
                        detail,
                    });
                };
                // All claims share the same immutable version and its attribution.
                push(
                    "/event".into(),
                    "discussion",
                    json!({
                        "paragraph":report.paragraph, "paraphrase":report.paraphrase,
                        "value":report.event
                    }),
                );
                if let Some(trigger) = report.trigger_at {
                    push("/triggerAt".into(), "reported-trigger", json!(trigger));
                }
                for (n, position) in report.positions.iter().enumerate() {
                    let scope = (
                        position.ra_deg.decimal(),
                        position.dec_deg.decimal(),
                        position.radius_arcsec.as_ref().map(Angle::decimal),
                    );
                    push(
                        format!("/positions/{n}"),
                        "localization",
                        json!({"position":position, "decimalScope":scope}),
                    );
                }
                if let Some(mention) = &report.mention {
                    push("/mention".into(), "proposed", json!(mention));
                    push("/mention/limit".into(), "upper-limit", json!(mention.limit));
                }
                let mut payload = Vec::new();
                serde_json::from_slice(delivery.bytes)
                    .and_then(|value| publication(value, &mut payload))
                    .map_err(|_| Rejection::InvalidEvidence)?;
                facts.document = Some(Document {
                    number: report.number,
                    version: report.version,
                    published_at: Some(report.published_at),
                    edited_at: None,
                    payload,
                    claims,
                });
            }
            Evidence::History(history) => {
                facts.context = Some(json!({"completeBinUtc":history.complete_bin_utc}));
                for (n, row) in history.rows.into_iter().enumerate() {
                    facts.observations.push(Observation {
                        detail: json!({"measurement":row,
                            "decimalScope":[row.ra_deg.decimal(),row.dec_deg.decimal()]}),
                        object_id: row.object_id,
                        candid: row.candid,
                        observed_at: row.observed_at,
                        pointer: format!("/rows/{n}"),
                    });
                }
            }
            Evidence::Cone(cone) => facts.context = Some(json!(cone)),
        }
        Ok(facts)
    }

    fn evaluate(&self, inputs: &[Input], cutoff: UtcTime) -> Result<Run> {
        let data = replay(inputs, cutoff)?;
        bounds::check_work(&data)?;
        let result = evaluate(&data);
        if result.rule != Self::PROFILE.rule {
            return Err(StoreError::DifferentProfile);
        }
        bounds::check_output(&result)?;
        let mut links = bounds::Budget::new();
        let mut operations = BTreeMap::new();
        for input in inputs {
            operations
                .entry(Source {
                    request: &input.request,
                    received_at: input.received_at,
                    sha256: &input.sha256,
                })
                .or_insert(&input.operation);
        }
        let mut candidates = vec![];
        for item in &result.candidates {
            let mut evidence = BTreeSet::new();
            let mut add = |source: Source<'_>, role| -> Result<()> {
                let &id = operations.get(&source).ok_or(StoreError::InvalidRecord)?;
                if evidence.insert((id, role)) {
                    links.charge(1)?;
                }
                Ok(())
            };
            for spatial in &item.spatial {
                add(spatial.position, Role::Position)?;
                add(spatial.cone_reply, Role::Cone)?;
                for &history in &spatial.history_replies {
                    add(history, Role::Measurement)?;
                }
            }
            for &(position, cone, history) in &item.unmeasured_paths {
                add(position, Role::Position)?;
                add(cone, Role::Cone)?;
                add(history, Role::Measurement)?;
            }
            for &report in &item.explicit_reports {
                add(report, Role::Report)?;
            }
            for entry in &data.entries {
                if let Evidence::Circular(report) = &entry.evidence
                    && report.event == item.event
                    && report.trigger_at.is_some()
                {
                    add(entry.into(), Role::Trigger)?;
                }
            }
            for detection in &result.detections {
                if detection.key.candid != item.detection.candid {
                    continue;
                }
                for variant in &detection.variants {
                    for &source in &variant.sources {
                        if detection.key == item.detection {
                            add(source, Role::Measurement)?;
                        }
                        if !item.opposing_evidence.is_empty() {
                            add(source, Role::Opposition)?;
                        }
                    }
                }
            }
            candidates.push(CandidateEdge {
                event: item.event.into(),
                object_id: item.detection.object_id.into(),
                candid: item.detection.candid.into(),
                assessment: format!("{:?}", item.assessment),
                detail: json!(item),
                evidence: evidence
                    .into_iter()
                    .map(|(id, role)| (id.clone(), role))
                    .collect(),
            });
        }
        Ok(Run {
            evaluation: json!(result),
            candidates,
        })
    }
}
