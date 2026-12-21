//! Display-only index into one assessed prefix. Event membership comes only
//! from lineage. A searchable counterpart retains its scoped decision.
mod changes;
pub use changes::{Change, Kind, Withdrawn};
pub(crate) use changes::{Publication, changes};

use super::{
    UtcTime,
    assessment::{Assessment, Decision, Scope, State},
    reconciliation::{Anchor, Chain, Edition, Status},
    reports::{Detail, Report},
};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum Lifecycle {
    Current,
    Historical,
    Unassessed,
}

#[derive(Debug, Deserialize, Clone, Copy)]
#[serde(untagged)]
pub enum EventStatus {
    Lifecycle(Lifecycle),
    Decision(State),
}

/// Both bounds are inclusive UTC instants on the selected event clock.
/// Names preserve suffixes and case. A GRB can also use its spaced form.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EventFilter {
    pub name: String,
    pub from: Option<UtcTime>,
    pub until: Option<UtcTime>,
    pub instrument: Option<String>,
    pub status: Option<EventStatus>,
}

impl EventFilter {
    pub(crate) fn valid(&self) -> bool {
        self.name.len() <= 128
            && !self.name.contains(char::is_control)
            && self
                .instrument
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 64 && !s.contains(char::is_control))
            && !self.from.zip(self.until).is_some_and(|(a, b)| a > b)
            && [self.from, self.until]
                .into_iter()
                .flatten()
                .all(|t| super::time::Tai::from_utc(t).is_some())
    }

    fn accepts(&self, row: &EventRow, assessment: &Assessment) -> bool {
        let event = &assessment.events[row.event];
        if self.from.is_some_and(|t| event.opened_at < t)
            || self.until.is_some_and(|t| event.opened_at > t)
            || self
                .instrument
                .as_ref()
                .is_some_and(|s| !row.instruments.contains(s))
        {
            return false;
        }
        let query = self.name.trim();
        let by_name = event.members.iter().any(|m| {
            m.contains(query)
                || query.strip_prefix("GRB ").is_some_and(|suffix| {
                    m.strip_prefix("GRB").is_some_and(|s| s.starts_with(suffix))
                })
        });
        let decisions = || row.decisions.iter().map(|&i| &assessment.decisions[i]);
        if let Some(EventStatus::Decision(state)) = self.status {
            // A different object on the same event cannot supply this status.
            return decisions().any(|d| d.state == state && (by_name || d.object.contains(query)));
        }
        let lifecycle = match self.status {
            Some(EventStatus::Lifecycle(Lifecycle::Current)) => event.closed_at.is_none(),
            Some(EventStatus::Lifecycle(Lifecycle::Historical)) => event.closed_at.is_some(),
            Some(EventStatus::Lifecycle(Lifecycle::Unassessed)) => row.decisions.is_empty(),
            _ => true,
        };
        lifecycle && (by_name || decisions().any(|d| d.object.contains(query)))
    }
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventRow {
    /// Index in assessment.events. All other indices use that same snapshot.
    pub event: usize,
    /// Last decision on each scoped pair while this event was open.
    pub decisions: Vec<usize>,
    /// Direct reports and the origins of the decision evidence.
    pub reports: BTreeSet<usize>,
    pub instruments: BTreeSet<String>,
    /// All current, directly attributed position and trigger claims.
    pub measurements: Vec<Anchor>,
    /// Only J2000 positions on the selected instrument, including unknown radii.
    pub positions: Vec<Anchor>,
    pub unmapped: Option<&'static str>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct EventIndex {
    pub limited: bool,
    pub instruments: BTreeSet<String>,
    /// Keep a selected case addressable even outside a display filter.
    pub rows: Vec<EventRow>,
    /// Indices in rows. Count cases once even when several positions qualify.
    pub visible: Vec<usize>,
    pub mapped: usize,
    /// Direct editions and effective withdrawals per current member.
    #[serde(skip)]
    origins: BTreeMap<String, BTreeSet<usize>>,
    /// Include competing maximal editions, even when no event survives.
    #[serde(skip)]
    leaders: BTreeSet<usize>,
}

impl EventRow {
    fn record(&mut self, decision: &Decision) {
        if (!decision.observations.is_empty() || !decision.uncompared.is_empty())
            && !self.instruments.contains("ZTF")
        {
            self.instruments.insert("ZTF".into());
        }
        self.reports.extend(
            decision
                .support
                .iter()
                .chain(&decision.opposition)
                .chain(&decision.triggers)
                .map(|a| a.report),
        );
        self.reports.extend(&decision.conflicts);
        self.reports.extend(&decision.replacements);
        for action in &decision.withdrawals {
            self.reports.extend([action.report, action.support.report]);
        }
        for o in &decision.observations {
            self.reports.extend([o.queried.report, o.position.report]);
            self.reports
                .extend(o.rivals.iter().map(|r| r.position.report));
        }
        self.reports
            .extend(decision.uncompared.iter().map(|o| o.queried.report));
    }

    fn project(&mut self, reports: &[Report], instrument: Option<&str>) {
        self.measurements.sort_by_key(|a| {
            let r = &reports[a.report];
            (
                &r.claims[a.claim].target,
                &r.number,
                &r.payload_sha256,
                a.claim,
            )
        });
        let mut unknown_frame = false;
        for &origin in &self.measurements {
            let reading = &reports[origin.report].claims[origin.claim];
            let Some(name) = &reading.target else {
                continue;
            };
            if !self.instruments.contains(name) {
                self.instruments.insert(name.clone());
            }
            if instrument.is_some_and(|s| s != name) {
                continue;
            }
            if let Detail::Position { frame, .. } = reading.detail {
                if frame == Some("J2000") {
                    self.positions.push(origin);
                } else {
                    unknown_frame = true;
                }
            }
        }
        self.unmapped = if !self.positions.is_empty() {
            None
        } else if unknown_frame {
            Some("The reported position lacks a verified J2000 frame.")
        } else if instrument.is_some() {
            Some("No direct position for this instrument in an uncontested edition.")
        } else {
            Some("No direct position in an uncontested edition.")
        };
    }
}

// Read the editions effective just before closure for a historical event.
// Advance each report once, using the same simultaneous-batch and competing
// edition rules as the assessment. Never use a later position for an old ID.
fn assemble(
    reports: &[Report],
    scopes: &[Scope],
    assessment: &Assessment,
    filter: &EventFilter,
) -> Option<EventIndex> {
    let events = &assessment.events;
    let mut order: Vec<_> = (0..events.len()).collect();
    order.sort_by_key(|&i| (events[i].closed_at.is_none(), events[i].closed_at));
    let mut direct = BTreeMap::<_, Vec<usize>>::new();
    for (i, scope) in scopes.iter().enumerate() {
        for name in &scope.events {
            direct.entry(name).or_default().push(i);
        }
    }
    let mut pairs = BTreeMap::<_, BTreeMap<_, usize>>::new();
    for (i, d) in assessment.decisions.iter().enumerate() {
        pairs
            .entry(&d.case_id)
            .or_default()
            .insert((&d.event, &d.object), i);
    }
    let editions = Edition::chronology(reports);
    let mut documents = BTreeMap::<_, Chain<'_>>::new();
    let mut status = vec![Status::Earlier; reports.len()];
    let mut leaders = BTreeSet::new();
    let mut end = 0;
    let mut index = EventIndex::default();
    let mut origins = BTreeMap::<_, BTreeSet<usize>>::new();
    let mut work = 1_000_000usize;
    let mut output = 32_768usize;
    for next in order.into_iter().map(Some).chain([None]) {
        let closed_at = next.and_then(|i| events[i].closed_at);
        while end < reports.len() && closed_at.is_none_or(|at| reports[end].available_by() < at) {
            let chain = documents.entry(&reports[end].number).or_default();
            for i in chain.leaders() {
                work = work.checked_sub(1)?;
                leaders.remove(&i);
            }
            chain.accept(&editions, end, &mut status);
            leaders.extend(chain.leaders());
            end += 1;
        }
        let Some(event) = next else { break };
        let item = &events[event];
        let mut row = EventRow {
            event,
            ..Default::default()
        };
        if let Some(last) = pairs.remove(&item.id) {
            for i in last.into_values() {
                let decision = &assessment.decisions[i];
                row.record(decision);
                // A backdated correction can suppress a withdrawal throughout
                // the new history. Keep its exact source on the affected member.
                if closed_at.is_none() && !decision.withdrawals.is_empty() {
                    origins
                        .entry(&decision.event)
                        .or_default()
                        .extend(decision.withdrawals.iter().map(|action| action.report));
                }
                row.decisions.push(i);
            }
            row.decisions
                .sort_by_key(|&i| assessment.decisions[i].state);
        }
        for member in &item.members {
            for &i in direct.get(member).into_iter().flatten() {
                work = work.checked_sub(1)?;
                if !leaders.contains(&i) {
                    continue;
                }
                row.reports.insert(i);
                if status[i] != Status::Current {
                    for j in documents.get(&reports[i].number)?.leaders() {
                        work = work.checked_sub(1)?;
                        row.reports.insert(j);
                    }
                    continue;
                }
                let scope = &scopes[i];
                if closed_at.is_none() {
                    origins.entry(member).or_default().insert(i);
                }
                work = work.checked_sub(scope.positions.len() + scope.triggers.len())?;
                for (event, claim) in &scope.positions {
                    if event == member {
                        row.measurements.push(Anchor {
                            report: i,
                            claim: *claim,
                        });
                    }
                }
                for t in &scope.triggers {
                    if &t.event == member {
                        row.measurements.push(Anchor {
                            report: i,
                            claim: t.claim,
                        });
                    }
                }
            }
        }
        output = output
            .checked_sub(1 + row.reports.len() + row.measurements.len() + row.decisions.len())?;
        row.project(reports, filter.instrument.as_deref());
        for name in &row.instruments {
            if !index.instruments.contains(name) {
                index.instruments.insert(name.clone());
            }
        }
        index.rows.push(row);
    }
    index.origins = origins
        .into_iter()
        .map(|(name, ids)| (name.clone(), ids))
        .collect();
    index.leaders = leaders;
    index.rows.sort_by_key(|row| {
        let e = &events[row.event];
        (
            e.closed_at.is_some(),
            Reverse(e.opened_at),
            &e.members,
            &e.id,
        )
    });
    for (i, row) in index.rows.iter().enumerate() {
        if filter.accepts(row, assessment) {
            index.visible.push(i);
            index.mapped += usize::from(!row.positions.is_empty());
        }
    }
    Some(index)
}

pub(crate) fn index(
    reports: &[Report],
    scopes: &[Scope],
    assessment: &Assessment,
    filter: &EventFilter,
) -> EventIndex {
    if !assessment.limited
        && let Some(index) = assemble(reports, scopes, assessment, filter)
    {
        return index;
    }
    EventIndex {
        limited: true,
        ..Default::default()
    }
}
