//! Retrospective read. Both publications must be explicitly selected.
//! No head, transport, write transaction or live variant index participates.
use super::*;
use crate::adapters::circulars;
use crate::core::assessment::{self, Assessment, Scope, Selected};
use crate::core::{reports::ReportClock, time::Tai};
use serde::Serialize;

#[derive(Clone, Copy)]
pub struct LookupPin<'a> {
    pub revision: &'a str,
    pub report_sha256: &'a str,
    pub mode: Mode,
    pub handle: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assessed {
    pub revision: String,
    #[serde(flatten)]
    pub view: Reconciled,
    pub assessment: Assessment,
    /// Receipt indices inside the lookup refer to its original publication.
    /// This is the index of its same exact source in the selected prefix.
    pub lookup_report: Option<usize>,
    pub lookup: Option<Snapshot>,
}

impl SqliteStore<Circulars> {
    /// Reassess the received prefix, optionally with one pinned refresh.
    /// A later report revision can test previous candidates against a
    /// correction. It cannot change which requests the refresh answered.
    pub fn assessed_cases(
        &self,
        revision: &str,
        cutoff: UtcTime,
        pin: Option<LookupPin<'_>>,
    ) -> Result<Assessed> {
        self.assessed_with_scopes(revision, cutoff, ReportClock::Received, pin)
            .map(|(assessed, _)| assessed)
    }

    fn pinned_lookup(
        &self,
        revision: &str,
        bound: Tai,
        pin: LookupPin<'_>,
    ) -> Result<(Fink, Reconciled)> {
        // A pin from another publication can contribute prior work
        // only when its whole report membership belongs to this view.
        if pin.revision!=revision && self.db.prepare(
            "SELECT 1 FROM members prior WHERE prior.revision=?1 AND NOT EXISTS (
                SELECT 1 FROM members here WHERE here.revision=?2 AND here.operation=prior.operation)"
        )?.exists(params![pin.revision,revision])? {
            return Err(StoreError::UnknownRevision);
        }
        let (journal, original) = self.open_fink(
            pin.revision,
            pin.report_sha256,
            pin.mode,
            schema::existing,
            Some((pin.handle, bound.utc().ok_or(StoreError::InvalidRecord)?)),
        )?;
        let head = journal.load(pin.handle)?;
        if Tai::from_utc(head.at()?).is_none_or(|t| t > bound) {
            return Err(StoreError::UnknownRevision);
        }
        Ok((journal, original))
    }

    /// Keep the original plan for identifying missing pages in this prefix.
    pub(in crate::adapters::sqlite) fn lookup_run(
        &self,
        revision: &str,
        bound: Tai,
        pin: LookupPin<'_>,
    ) -> Result<(Run, Plan)> {
        let (journal, _) = self.pinned_lookup(revision, bound, pin)?;
        let run = journal.restore(pin.handle, None)?;
        journal.verify_witnesses(&run, &journal.load(pin.handle)?)?;
        Ok((run, journal.plan))
    }

    // Keep the already resolved, direct claim scopes for the display index.
    // Links and withdrawals move into the assessment as usual.
    pub(in crate::adapters::sqlite) fn assessed_with_scopes(
        &self,
        revision: &str,
        cutoff: UtcTime,
        clock: ReportClock,
        pin: Option<LookupPin<'_>>,
    ) -> Result<(Assessed, Vec<Scope>)> {
        let bound = Tai::from_utc(cutoff).ok_or(StoreError::InvalidRecord)?;
        let selected = if let Some(pin) = pin {
            if clock != ReportClock::Received {
                return Err(StoreError::InvalidRecord);
            }
            let (journal, original) = self.pinned_lookup(revision, bound, pin)?;
            Some((pin, journal, original))
        } else {
            None
        };
        let inputs = if clock == ReportClock::Received {
            self.received_inputs(revision, cutoff)?
        } else {
            self.releases(revision, clock, bound)?
        };
        let (view, mut scopes) = circulars::scoped(&inputs, cutoff, clock)?;
        let reports = &view.cases.reports;
        let (assessment, lookup_report, lookup) = if let Some((pin, journal, original)) = selected {
            // The plan authenticates the raw pin in its own publication.
            // A later prefix may choose a different delivery of the very
            // same document payload, with identical version-bound claims.
            let source = &original.cases.reports[journal.plan.scope.report];
            let report = reports
                .iter()
                .position(|r| {
                    r.number == source.number && r.payload_sha256 == source.payload_sha256
                })
                .ok_or(StoreError::UnknownRevision)?;
            let run = journal.restore(pin.handle, None)?;
            let evaluation = run.evaluate(&journal.plan)?;
            let mut witnesses = BTreeMap::new();
            let mut times = BTreeMap::new();
            for witness in &run.previous_variants {
                let at = if let Some(&known) = times.get(&witness.handle) {
                    known
                } else {
                    let at = journal.evidence(&witness.handle, false)?.at()?;
                    times.insert(&witness.handle, at);
                    at
                };
                witnesses.insert(witness.candid.as_str(), at);
            }
            let selected = Selected {
                evaluation: &evaluation,
                original: &original.reconciliation,
                report,
                witnesses,
            };
            let assessment = if run.assessment_limited {
                Assessment::new(true)
            } else {
                assessment::evaluate(reports, &view.reconciliation, &mut scopes, Some(selected))
            };
            // Reverify every witness and its bytes before returning either
            // the derived view or the pinned lookup.
            (assessment, Some(report), Some(journal.snapshot(run)?))
        } else {
            (
                assessment::evaluate(reports, &view.reconciliation, &mut scopes, None),
                None,
                None,
            )
        };
        Ok((
            Assessed {
                revision: revision.into(),
                view,
                assessment,
                lookup_report,
                lookup,
            },
            scopes,
        ))
    }
}
