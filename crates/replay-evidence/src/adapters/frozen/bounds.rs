//! The frozen evaluator uses borrowed sources. Bound both the number of paths
//! it may construct and the eventual cost of expanding those sources into JSON.
use crate::app::{Result, StoreError};
use crate::core::{Evidence, Snapshot, correlation::Evaluation};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};

const MAX_TERMS: usize = 65_536;
const MAX_RUN_BYTES: usize = 16 * 1024 * 1024;

pub(super) struct Budget(usize);

impl Budget {
    pub(super) fn new() -> Self {
        Self(MAX_TERMS)
    }

    pub(super) fn charge(&mut self, count: usize) -> Result<()> {
        self.0 = self
            .0
            .checked_sub(count)
            .ok_or(StoreError::EvaluationTooLarge)?;
        Ok(())
    }
}

// Use upper bounds within each origin and object. Clock, geometric and
// duplicate checks in the core can only reduce the number of comparisons.
pub(super) fn check_work(data: &Snapshot) -> Result<()> {
    let mut budget = Budget::new();
    let mut origin_bytes = MAX_RUN_BYTES;
    let mut origins = BTreeMap::<String, usize>::new();
    let mut rows = BTreeMap::<&str, usize>::new();
    let mut objects_by_id = BTreeMap::<&str, BTreeSet<&str>>::new();
    budget.charge(data.entries.len())?;
    for entry in &data.entries {
        match &entry.evidence {
            Evidence::Circular(report) => {
                budget.charge(report.positions.len())?;
                for position in &report.positions {
                    // This is the one repeated key that the core constructs
                    // as an owned String, even before serializing a result.
                    origin_bytes = origin_bytes
                        .checked_sub(
                            "GCN//".len() + report.number.len() + position.instrument.len(),
                        )
                        .ok_or(StoreError::EvaluationTooLarge)?;
                    let origin = format!("GCN/{}/{}", report.number, position.instrument);
                    *origins.entry(origin).or_default() += 1;
                }
            }
            Evidence::History(history) => {
                budget.charge(history.rows.len())?;
                *rows.entry(&history.object_id).or_default() += history.rows.len();
                for row in &history.rows {
                    objects_by_id
                        .entry(&row.candid)
                        .or_default()
                        .insert(&row.object_id);
                }
            }
            Evidence::Cone(cone) => budget.charge(cone.objects.len())?,
        }
    }
    for objects in objects_by_id.values() {
        // Each detection can list every other object with the same candid.
        budget.charge(objects.len().saturating_mul(objects.len() - 1))?;
    }
    let count = |id: &str| rows.get(id).copied().unwrap_or_default();
    for entry in &data.entries {
        match &entry.evidence {
            Evidence::Cone(cone) => {
                let searches = origins.get(&cone.origin).copied().unwrap_or_default();
                budget.charge(searches)?;
                for object in &cone.objects {
                    budget.charge(searches.saturating_mul(1 + count(object)))?;
                }
            }
            Evidence::Circular(report) => {
                if let Some(mention) = &report.mention {
                    budget.charge(count(&mention.object_id))?;
                }
            }
            Evidence::History(_) => {}
        }
    }
    Ok(())
}

struct ByteLimit(usize);

impl Write for ByteLimit {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(bytes.len())
            .ok_or(io::ErrorKind::FileTooLarge)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Measure the wire form including escaped strings, nested requests, causes
/// and repeated localizations. Stop at the cap without allocating that form.
pub(super) fn check_output(result: &Evaluation<'_>) -> Result<()> {
    serde_json::to_writer(ByteLimit(MAX_RUN_BYTES), result).map_err(|error| {
        if error.io_error_kind() == Some(io::ErrorKind::FileTooLarge) {
            StoreError::EvaluationTooLarge
        } else {
            StoreError::InvalidRecord
        }
    })
}
