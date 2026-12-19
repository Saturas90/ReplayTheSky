//! point-1 over an explicitly pinned received prefix. Recreate each change
//! from the same immutable reports and optional verified refresh. Only the
//! unambiguous original episode can own a counterpart assertion.
mod detections;
mod lineage;
pub(crate) use detections::Selected;
pub use detections::{Observation, Rival, Uncompared};
pub use lineage::Event;

use super::{
    UtcTime,
    correlation::PhysicalIdentity,
    reconciliation::{Analysis, Anchor, Chain, Edition, Status},
    reports::{Report, Span},
};
use detections::{Context, Detection};
use lineage::Lineage;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Serialize)]
pub struct Withdrawal {
    pub event: String,
    pub object: String,
    pub number: String,
    pub version: String,
    pub passage: Span,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Link {
    pub events: [String; 2],
    pub joined: bool,
    pub context: Span,
}

pub(crate) struct Trigger {
    pub event: String,
    pub claim: usize,
    pub at: Option<UtcTime>,
}

#[derive(Default)]
pub(crate) struct Scope {
    pub events: BTreeSet<String>,
    pub positions: Vec<(String, usize)>,
    pub statements: Vec<(String, usize)>,
    pub triggers: Vec<Trigger>,
    pub withdrawal: Option<Withdrawal>,
    pub link: Option<Link>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Supported,
    Proposed,
    Disputed,
    Unresolved,
    RejectedUnderCircle,
    Withdrawn,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Removal {
    pub report: usize,
    pub support: Anchor,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPassage {
    Claim(Anchor),
    Withdrawal(usize),
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub at: UtcTime,
    pub case_id: String,
    pub event: String,
    pub object: String,
    pub state: State,
    pub reason: &'static str,
    pub support: Vec<Anchor>,
    pub opposition: Vec<Anchor>,
    pub withdrawals: Vec<Removal>,
    pub conflicts: BTreeSet<usize>,
    /// Only statements on this pair. A competing edition may have none.
    pub conflict_passages: BTreeSet<ConflictPassage>,
    pub replacements: BTreeSet<usize>,
    pub triggers: Vec<Anchor>,
    pub observations: Vec<Observation>,
    pub uncompared: Vec<Uncompared>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assessment {
    pub rule: &'static str,
    pub interpretation: &'static str,
    pub physical_identity: PhysicalIdentity,
    pub limited: bool,
    pub events: Vec<Event>,
    /// Keys are report indices in the accompanying received prefix.
    pub links: BTreeMap<usize, Link>,
    pub withheld_discussions: BTreeSet<usize>,
    pub withdrawals: BTreeMap<usize, Withdrawal>,
    /// Append on a change of state, identity, reason or exact evidence.
    pub decisions: Vec<Decision>,
    /// Indices in decisions, sorted by category and scoped identifiers.
    pub current: Vec<usize>,
}

impl Assessment {
    pub(crate) fn new(limited: bool) -> Self {
        Self {
            rule: "point-1",
            interpretation: "circular-assessment-1",
            physical_identity: PhysicalIdentity::Open,
            limited,
            events: vec![],
            links: BTreeMap::new(),
            withheld_discussions: BTreeSet::new(),
            withdrawals: BTreeMap::new(),
            decisions: vec![],
            current: vec![],
        }
    }
}

type Key<'a> = (&'a str, &'a str);
const MAX_EVIDENCE: usize = 32_768;

#[derive(Default)]
struct Evidence<'a> {
    claims: Vec<Anchor>,
    rows: Vec<&'a Detection<'a>>,
    active_once: bool,
    latest: Option<usize>,
}

impl Decision {
    fn empty((event, object): Key<'_>, case_id: &str, at: UtcTime) -> Self {
        Self {
            at,
            case_id: case_id.into(),
            event: event.into(),
            object: object.into(),
            state: State::Unresolved,
            reason: "No active evidence",
            support: vec![],
            opposition: vec![],
            withdrawals: vec![],
            conflicts: BTreeSet::new(),
            conflict_passages: BTreeSet::new(),
            replacements: BTreeSet::new(),
            triggers: vec![],
            observations: vec![],
            uncompared: vec![],
        }
    }

    fn classify(&mut self, exposures: usize, active_once: bool) {
        use State::*;
        (self.state, self.reason) = if !self.conflicts.is_empty() {
            (Disputed, "Competing or unordered report editions")
        } else if !self.opposition.is_empty() {
            (Disputed, "Explicit denial of this candidate")
        } else if self.observations.iter().any(|o| o.conflict) {
            (Disputed, "Conflicting versions of a ZTF detection")
        } else if self
            .observations
            .iter()
            .flat_map(|o| &o.rivals)
            .any(|r| !r.overlap)
        {
            (
                Disputed,
                "Disjoint reported circles disagree on central containment",
            )
        } else if !self.support.is_empty() {
            (Supported, "Explicitly reported candidate")
        } else if exposures >= 2 {
            (
                Supported,
                "Distinct follow-up exposures inside the reported circle",
            )
        } else if exposures == 1 {
            (
                Proposed,
                "Central position inside the circle after all dated triggers",
            )
        } else if active_once || !self.withdrawals.is_empty() {
            (Withdrawn, "Previous support removed or superseded")
        } else if self.observations.iter().any(|o| o.inside) {
            (
                Unresolved,
                "Central position only. Follow-up timing unestablished",
            )
        } else if !self.observations.is_empty() {
            (
                RejectedUnderCircle,
                "Outside the tested central circle only",
            )
        } else {
            (Unresolved, "No active evidence")
        };
    }
}

type Documents<'a> = BTreeMap<&'a str, Chain<'a>>;

impl Context<'_> {
    fn collect(
        &self,
        pair: &mut Decision,
        evidence: &Evidence<'_>,
        documents: &Documents<'_>,
        actions: &[usize],
        budget: &mut usize,
    ) -> Option<()> {
        for &origin in &evidence.claims {
            let r = origin.report;
            let source = &self.reports[r];
            let chain = documents.get(source.number.as_str())?;
            if !self.leaders.contains(&r) {
                // Replacement is certain even when the new variants
                // disagree about a different target. Only a competing
                // assertion on this pair can dispute it.
                for i in chain.leaders() {
                    *budget = budget.checked_sub(1)?;
                    pair.replacements.insert(i);
                }
                continue;
            }
            if self.status[r] != Status::Current {
                pair.conflict_passages
                    .insert(ConflictPassage::Claim(origin));
                for i in chain.leaders() {
                    *budget = budget.checked_sub(1)?;
                    pair.conflicts.insert(i);
                }
                continue;
            }
            if source.claims[origin.claim].kind == "denied" {
                pair.opposition.push(origin);
                continue;
            }
            let mut retained = true;
            *budget = budget.checked_sub(actions.len())?;
            for &i in actions {
                let action = self.scopes[i].withdrawal.as_ref()?;
                if action.event != pair.event
                    || action.object != pair.object
                    || action.number != source.number
                    || Some(&action.version) != source.version.as_ref()
                {
                    continue;
                }
                if !self.leaders.contains(&i) {
                    // A correction of the withdrawal can restore support.
                    // Keep the exact replacement explaining that change.
                    let newer = documents.get(self.reports[i].number.as_str())?;
                    for j in newer.leaders() {
                        *budget = budget.checked_sub(1)?;
                        pair.replacements.insert(j);
                    }
                } else if self.status[i] == Status::Current {
                    retained = false;
                    pair.withdrawals.push(Removal {
                        report: i,
                        support: origin,
                    });
                } else {
                    pair.conflict_passages
                        .insert(ConflictPassage::Withdrawal(i));
                    let alternatives = documents.get(self.reports[i].number.as_str())?;
                    for j in alternatives.leaders() {
                        *budget = budget.checked_sub(1)?;
                        pair.conflicts.insert(j);
                    }
                }
            }
            if retained {
                pair.support.push(origin)
            }
        }
        let exposures = self.observe(pair, &evidence.rows, documents, budget)?;
        pair.classify(exposures, evidence.active_once);
        if pair.state == State::Unresolved
            && !evidence.rows.is_empty()
            && pair.observations.is_empty()
        {
            pair.reason = "Original lookup position superseded. No eligible circle remains";
        }
        Some(())
    }
}

fn sweep(
    reports: &[Report],
    analysis: &Analysis,
    scopes: &[Scope],
    rows: &[Detection<'_>],
    mut budget: usize,
) -> Option<Assessment> {
    let mut result = Assessment::new(false);
    let mut lineage = Lineage::default();
    let editions: Vec<_> = reports
        .iter()
        .map(|r| Edition {
            number: &r.number,
            version: r.version.as_deref(),
            edited_on: r.edited_on,
            available_by: r.received_at,
            pairing: None,
            positions: vec![],
        })
        .collect();
    let mut documents = Documents::new();
    let mut status = vec![Status::Earlier; reports.len()];
    let mut pairs = BTreeMap::<Key<'_>, Evidence<'_>>::new();
    let mut instants: BTreeSet<_> = reports.iter().map(|r| r.received_at).collect();
    let mut due = BTreeMap::<_, Vec<_>>::new();
    for row in rows {
        instants.insert(row.at);
        instants.extend(row.conflict_at);
        due.entry(row.at).or_default().push(row);
    }
    let mut end = 0;
    let mut output_budget = MAX_EVIDENCE;
    let mut leaders = BTreeSet::<usize>::new();
    let mut actions = vec![];
    let mut trigger_reports = vec![];
    for at in instants {
        let start = end;
        while end < reports.len() && reports[end].received_at == at {
            let source = &reports[end];
            let chain = documents.entry(&source.number).or_default();
            for i in chain.leaders() {
                budget = budget.checked_sub(1)?;
                leaders.remove(&i);
            }
            chain.accept(&editions, end, &mut status);
            leaders.extend(chain.leaders());
            end += 1;
        }
        if end != start {
            for i in start..end {
                if !leaders.contains(&i) {
                    continue;
                }
                if scopes[i].withdrawal.is_some() {
                    actions.push(i);
                }
                if !scopes[i].triggers.is_empty() {
                    trigger_reports.push(i);
                }
                let mut unique = BTreeSet::new();
                for (event, claim) in &scopes[i].statements {
                    let reading = &reports[i].claims[*claim];
                    let object = reading.target.as_deref()?;
                    if unique.insert((event, object, reading.kind)) {
                        pairs
                            .entry((event, object))
                            .or_default()
                            .claims
                            .push(Anchor {
                                report: i,
                                claim: *claim,
                            });
                    }
                }
            }
        }
        let context = Context {
            at,
            reports,
            scopes,
            status: &status,
            leaders: &leaders,
            trigger_reports: &trigger_reports,
            analysis,
        };
        let mut changed = end != start;
        for row in due.remove(&at).unwrap_or_default() {
            if !lineage.active.contains_key(row.event) {
                lineage.record_origin(row.event, row.origin.report);
                changed = true;
            }
            pairs
                .entry((row.event, row.row.object_id.as_str()))
                .or_default()
                .rows
                .push(row);
        }
        if changed {
            budget = budget.checked_sub(leaders.len() + lineage.active.len())?;
            lineage.advance(&context, &documents, &mut budget)?;
        }
        budget = budget.checked_sub(leaders.len() + pairs.len())?;
        for (&key, evidence) in &mut pairs {
            budget = budget.checked_sub(evidence.claims.len() + evidence.rows.len())?;
            let case = &lineage.events[*lineage.active.get(key.0)?];
            let mut decision = Decision::empty(key, &case.id, at);
            context.collect(&mut decision, evidence, &documents, &actions, &mut budget)?;
            evidence.active_once |= matches!(decision.state, State::Supported | State::Proposed)
                || !decision.support.is_empty();
            if let Some(i) = evidence.latest {
                decision.at = result.decisions[i].at;
                if decision == result.decisions[i] {
                    continue;
                }
                decision.at = at;
            }
            if result.decisions.len() >= 8192 {
                return None;
            }
            output_budget = output_budget.checked_sub(
                1 + decision.support.len()
                    + decision.opposition.len()
                    + decision
                        .observations
                        .iter()
                        .map(|o| 1 + o.rivals.len())
                        .sum::<usize>()
                    + decision.triggers.len()
                    + decision.conflicts.len()
                    + decision.conflict_passages.len()
                    + decision.uncompared.len()
                    + decision.replacements.len()
                    + decision.withdrawals.len(),
            )?;
            evidence.latest = Some(result.decisions.len());
            result.decisions.push(decision);
        }
    }
    result.events = lineage.events;
    result.withheld_discussions = lineage.withheld;
    result.current = pairs.values().filter_map(|e| e.latest).collect();
    result.current.sort_by_key(|&i| result.decisions[i].state);
    Some(result)
}

pub(crate) fn evaluate(
    reports: &[Report],
    analysis: &Analysis,
    scopes: Vec<Scope>,
    lookup: Option<Selected<'_>>,
) -> Assessment {
    let mut budget = 1_000_000;
    let rows = lookup.map_or_else(|| Some(vec![]), |selected| selected.detections(&mut budget));
    let Some(mut result) = rows.and_then(|rows| sweep(reports, analysis, &scopes, &rows, budget))
    else {
        return Assessment::new(true);
    };
    for (i, scope) in scopes.into_iter().enumerate() {
        if let Some(link) = scope.link {
            result.links.insert(i, link);
        }
        if let Some(action) = scope.withdrawal {
            result.withdrawals.insert(i, action);
        }
    }
    result
}
