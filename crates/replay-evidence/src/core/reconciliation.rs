//! A retrospective, derived view over immutable, eligible editions. All
//! indices refer to the reports and claims in this exact snapshot.
use super::{
    Angle, UtcTime, angles,
    position::{PositionDecision, decide_region},
    reports::{Report, Span},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Edition<'a> {
    pub number: &'a str,
    pub version: Option<&'a str>,
    pub edited_on: Option<UtcTime>,
    pub available_by: UtcTime,
    pub positions: Vec<Location<'a>>,
    pub pairing: Option<Pairing>,
}

pub(crate) struct Location<'a> {
    pub claim: usize,
    pub passage: &'a Span,
    pub event: Option<String>,
    pub instrument: &'a str,
    pub frame: Option<&'static str>,
    pub centre: [Angle; 2],
    pub radius: Option<Angle>,
}

#[derive(Debug, PartialEq, Serialize, Clone)]
pub struct Pairing {
    pub events: [String; 2],
    pub context: Span,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Discussion {
    pub report: usize,
    #[serde(flatten)]
    pub pairing: Pairing,
}

#[derive(Debug, PartialEq, Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Current,
    Earlier,
    Conflict,
    Unordered,
}

#[derive(Debug, PartialEq, Serialize, Clone, Copy, PartialOrd, Ord, Eq)]
pub struct Anchor {
    pub report: usize,
    pub claim: usize,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub origin: Anchor,
    pub at: UtcTime,
    pub event: Option<String>,
    pub instrument: String,
    pub centre_deg_decimal: [String; 2],
    pub radius_arcsec_decimal: Option<String>,
    /// None means a pending offline query. No response is assumed.
    pub deferred: Option<&'static str>,
}

#[derive(Debug, PartialEq, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub first: Anchor,
    pub second: Anchor,
    /// Report index of the direct pairing. Equal scoped events need no bridge.
    pub discussion: Option<usize>,
    pub separation_arcsec: f64,
    pub first_contains_second: Option<bool>,
    pub second_contains_first: Option<bool>,
    pub overlap: Option<bool>,
}

impl Comparison {
    fn supported(&self) -> bool {
        self.first_contains_second == Some(true) || self.second_contains_first == Some(true)
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Change {
    pub at: UtcTime,
    pub state: &'static str,
    pub evidence: Comparison,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub rule: &'static str,
    pub search_policy: &'static str,
    pub interpretation: &'static str,
    pub versions: Vec<Status>,
    pub discussions: Vec<Discussion>,
    /// Once active, now superseded or contested. A historical comparison's
    /// discussion index still resolves to its exact report and context.
    pub historical_discussions: Vec<Discussion>,
    /// Includes earlier work. Only origins with current versions remain active.
    pub work: Vec<Work>,
    pub comparisons: Vec<Comparison>,
    pub history: Vec<Change>,
    pub comparison_limit_reached: bool,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Order<'a> {
    Sequence(usize, &'a str),
    Edited(UtcTime),
    Unknown,
}

impl Edition<'_> {
    pub(super) fn chronology(reports: &[Report]) -> Vec<Edition<'_>> {
        reports
            .iter()
            .map(|r| Edition {
                number: &r.number,
                version: r.version.as_deref(),
                edited_on: r.edited_on,
                available_by: r.available_by(),
                pairing: None,
                positions: vec![],
            })
            .collect()
    }

    fn order(&self) -> Order<'_> {
        if let Some(version) = self.version {
            let digits = version.trim_start_matches('0');
            Order::Sequence(digits.len(), digits)
        } else {
            self.edited_on.map_or(Order::Unknown, Order::Edited)
        }
    }
}

#[derive(Default)]
pub(super) struct Chain<'a> {
    // All keys are scoped to this document. The token stays exact, even
    // when distinct strings tie numerically.
    seen: BTreeMap<(Option<&'a str>, Option<UtcTime>), usize>,
    // Independent maxima for sequence numbers, edit instants and unkeyed
    // variants. Never compare a timestamp against a sequence number.
    newest: [Vec<usize>; 3],
    current: Option<usize>,
}

impl<'a> Chain<'a> {
    pub(super) fn leaders(&self) -> impl Iterator<Item = usize> + '_ {
        self.newest.iter().flatten().copied()
    }

    pub(super) fn accept(&mut self, reports: &'a [Edition<'_>], i: usize, status: &mut [Status]) {
        let report = &reports[i];
        let edited = if report.version.is_none() {
            report.edited_on
        } else {
            None
        };
        let key = (report.version, edited);
        let order = report.order();
        if let Some(j) = self.current.take() {
            status[j] = Status::Unordered;
        }
        if let Some(previous) = self.seen.insert(key, i)
            && order != Order::Unknown
        {
            status[previous] = Status::Conflict;
            status[i] = Status::Conflict;
        }
        let family = match order {
            Order::Sequence(..) => 0,
            Order::Edited(..) => 1,
            Order::Unknown => 2,
        };
        let newest = &mut self.newest[family];
        let previous = newest.first().map(|&j| reports[j].order());
        if previous.is_some_and(|latest| order > latest) {
            for earlier in newest.drain(..) {
                if status[earlier] != Status::Conflict {
                    status[earlier] = Status::Earlier;
                }
            }
        }
        if previous.is_none_or(|latest| order >= latest) {
            newest.push(i);
            if status[i] != Status::Conflict {
                status[i] = Status::Unordered;
            }
        }
        let mut candidates = self.newest.iter().flatten();
        if let Some(&j) = candidates.next()
            && candidates.next().is_none()
        {
            self.current = Some(j);
            status[j] = Status::Current;
        }
    }
}

fn work(origin: Anchor, at: UtcTime, location: Location<'_>) -> Work {
    let centre = location.centre.each_ref();
    let radius = location.radius.as_ref();
    // The pilot models directly scoped EP and GRB positions as stationary.
    // An isolated instrument name or a group hint cannot establish that scope.
    let deferred = match decide_region(
        location.event.is_some(),
        location.frame.unwrap_or(""),
        "circle",
        centre,
        radius,
    ) {
        PositionDecision::Deferred(reason) => Some(reason),
        PositionDecision::Query { .. } => None,
    };
    Work {
        origin,
        at,
        event: location.event,
        instrument: location.instrument.to_owned(),
        centre_deg_decimal: location.centre.map(Angle::into_decimal),
        radius_arcsec_decimal: location.radius.map(Angle::into_decimal),
        deferred,
    }
}

type Comparisons = BTreeMap<(Anchor, Anchor), Comparison>;

fn comparisons(
    reports: &[Edition<'_>],
    active: &BTreeSet<usize>,
    budget: &mut usize,
) -> Option<Comparisons> {
    let mut links = BTreeMap::new();
    let mut positions = vec![];
    for &report in active {
        let entry = &reports[report];
        *budget = budget.checked_sub(1 + entry.positions.len())?;
        if let Some(pair) = &entry.pairing {
            let [a, b] = pair.events.each_ref();
            links.entry((a, b)).or_insert(report);
            links.entry((b, a)).or_insert(report);
        }
        for location in &entry.positions {
            if let Some(event) = &location.event
                && location.frame == Some("J2000")
            {
                positions.push((
                    Anchor {
                        report,
                        claim: location.claim,
                    },
                    event,
                    location,
                ));
            }
        }
    }
    let mut result = BTreeMap::new();
    for (i, &(first, a, left)) in positions.iter().enumerate() {
        for &(second, b, right) in &positions[i + 1..] {
            *budget = budget.checked_sub(1)?;
            let discussion = links.get(&(a, b)).copied();
            if (a != b && discussion.is_none()) || left.instrument == right.instrument {
                continue;
            }
            if result.len() >= 4096 {
                return None;
            }
            let distance = angles::between(left.centre.each_ref(), right.centre.each_ref())?;
            let within = |one: &Location<'_>| distance.within(one.radius.as_ref()?, None);
            let overlap = left
                .radius
                .as_ref()
                .zip(right.radius.as_ref())
                .and_then(|(r, s)| distance.within(r, Some(s)));
            result.insert(
                (first, second),
                Comparison {
                    first,
                    second,
                    discussion,
                    separation_arcsec: distance.arcsec,
                    overlap,
                    first_contains_second: within(left),
                    second_contains_first: within(right),
                },
            );
        }
    }
    Some(result)
}

// A document, event and instrument identify a continuing comparison only
// for a single measurement on that side. For competing positions require
// the same decoded passage at the same offset across editions. It supplies
// every coordinate and radius token used by the pinned position reader.
fn competing_positions(reports: &[Edition<'_>]) -> BTreeSet<Anchor> {
    let mut competing = BTreeSet::new();
    for (report, edition) in reports.iter().enumerate() {
        let mut seen = BTreeMap::new();
        for location in &edition.positions {
            let origin = Anchor {
                report,
                claim: location.claim,
            };
            if let Some(previous) = seen.insert((&location.event, location.instrument), origin) {
                competing.extend([previous, origin]);
            }
        }
    }
    competing
}

fn update(
    reports: &[Edition<'_>],
    competing: &BTreeSet<Anchor>,
    history: &mut Vec<Change>,
    at: UtcTime,
    old: &mut Comparisons,
    new: &Comparisons,
) -> Option<()> {
    // Superseding a passage need not remove the geometrical support of
    // these two scoped instruments. A new measurement can retain it.
    let scope = |evidence: &Comparison| {
        let mut endpoints = [evidence.first, evidence.second].map(|anchor| {
            let report = &reports[anchor.report];
            let i = report
                .positions
                .binary_search_by_key(&anchor.claim, |p| p.claim)
                .expect("comparison references an extracted position");
            let position = &report.positions[i];
            let passage = position.passage;
            (
                report.number,
                position.instrument,
                &position.event,
                competing.contains(&anchor).then_some((
                    passage.field,
                    passage.start,
                    &passage.text,
                )),
            )
        });
        endpoints.sort();
        endpoints
    };
    let supported: BTreeSet<_> = new.values().filter(|e| e.supported()).map(scope).collect();
    for (_, previous) in old.extract_if(.., |key, _| !new.contains_key(key)) {
        let state = if previous.supported() && !supported.contains(&scope(&previous)) {
            "withdrawn"
        } else {
            "superseded"
        };
        history.push(Change {
            at,
            state,
            evidence: previous,
        });
    }
    for (key, evidence) in new {
        if old.get(key) != Some(evidence) {
            let state = if evidence.supported() {
                "inside"
            } else if evidence.first_contains_second.is_some()
                || evidence.second_contains_first.is_some()
            {
                "outside"
            } else {
                "distanceOnly"
            };
            history.push(Change {
                at,
                state,
                evidence: evidence.clone(),
            });
        }
    }
    (history.len() <= 8192).then_some(())
}

/// Rebuild the eligible history in chronological batches. No intermediate
/// version in a simultaneous conflict may generate work or positive evidence.
pub(crate) fn evaluate(mut reports: Vec<Edition<'_>>) -> Analysis {
    let mut result = Analysis {
        rule: "circular-reconciliation-1",
        search_policy: "point-1",
        interpretation: "Reported discussions and central geometry only. No physical confirmation. A missing radius leaves footprint overlap unknown.",
        versions: vec![Status::Earlier; reports.len()],
        discussions: vec![],
        historical_discussions: vec![],
        work: vec![],
        comparisons: vec![],
        history: vec![],
        comparison_limit_reached: false,
    };
    let mut chains = BTreeMap::<_, Chain>::new();
    let competing = competing_positions(&reports);
    let mut activations = Vec::new();
    let mut active = BTreeSet::new();
    let mut prior = Comparisons::new();
    let mut budget = 1_000_000_usize;
    let mut index = 0;
    for batch in reports.chunk_by(|a, b| a.available_by == b.available_by) {
        let at = batch[0].available_by;
        let mut touched = BTreeSet::new();
        for r in batch {
            let chain = chains.entry(r.number).or_default();
            if let Some(j) = chain.current {
                touched.insert(j);
            }
            chain.accept(&reports, index, &mut result.versions);
            touched.insert(index);
            index += 1;
        }
        let mut changed = false;
        for i in touched {
            let r = &reports[i];
            if result.versions[i] != Status::Current {
                changed |= active.remove(&i);
            } else if (r.pairing.is_some() || !r.positions.is_empty()) && active.insert(i) {
                changed = true;
                activations.push((i, at));
            }
        }
        if changed && !result.comparison_limit_reached {
            // An exhausted join must never masquerade as an empty search or
            // retract a valid comparison. Keep the report and work views.
            if let Some(current) = comparisons(&reports, &active, &mut budget)
                && update(
                    &reports,
                    &competing,
                    &mut result.history,
                    at,
                    &mut prior,
                    &current,
                )
                .is_some()
            {
                prior = current;
            } else {
                result.comparison_limit_reached = true;
                result.history.clear();
                prior.clear();
            }
        }
    }
    // Comparisons need the exact positions and pairings through the last
    // batch. Move them into the output now, preserving activation order.
    for (report, at) in activations {
        let edition = &mut reports[report];
        if let Some(pairing) = edition.pairing.take() {
            let discussion = Discussion { report, pairing };
            if active.contains(&report) {
                result.discussions.push(discussion);
            } else {
                result.historical_discussions.push(discussion);
            }
        }
        for location in edition.positions.drain(..) {
            let origin = Anchor {
                report,
                claim: location.claim,
            };
            result.work.push(work(origin, at, location));
        }
    }
    result.comparisons = prior.into_values().collect();
    result
}
