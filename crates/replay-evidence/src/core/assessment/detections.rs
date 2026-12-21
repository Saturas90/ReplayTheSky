//! Only validated cone-to-history paths from the selected refresh can
//! introduce a spatial alternative. A named lookup retains its own separate
//! attachment result in the pinned lookup.
use super::{BTreeMap, BTreeSet, ConflictPassage, Decision, Documents, Scope, Status, UtcTime};
use crate::core::{
    Angle, angles,
    correlation::Timing,
    lookup::{Evaluation, Measurement, Origin},
    reconciliation::{Analysis, Anchor, Work},
    reports::{Detail, Report},
    time::Tai,
};
use serde::Serialize;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rival {
    pub position: Anchor,
    /// Distance between the two reported centres, independent of the ZTF row.
    pub separation_arcsec: f64,
    pub overlap: bool,
}

/// A verified cone path can outlive its circle. Preserve the actual
/// receipt without asserting a new distance, timing or containment.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Uncompared {
    pub cone: usize,
    pub history: usize,
    pub page: u32,
    pub row: usize,
    pub candid: String,
    pub queried: Anchor,
    pub conflict: bool,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    /// Indices in the pinned evaluation. Keep the actual query origin
    /// separate from any later geometric recheck of this same row.
    pub cone: usize,
    pub history: usize,
    pub page: u32,
    pub row: usize,
    pub candid: String,
    pub queried: Anchor,
    pub position: Anchor,
    pub separation_arcsec: f64,
    pub inside: bool,
    /// Each containing circle links to every rival excluding this row's centre.
    pub rivals: Vec<Rival>,
    pub timing: Timing,
    pub conflict: bool,
}

pub(crate) struct Selected<'a> {
    pub evaluation: &'a Evaluation<'a>,
    pub original: &'a Analysis,
    pub report: usize,
    pub witnesses: BTreeMap<&'a str, UtcTime>,
}

pub(super) struct Detection<'a> {
    pub at: UtcTime,
    pub row: &'a Measurement,
    pub queried: &'a Work,
    pub origin: Anchor,
    pub event: &'a str,
    pub conflict_at: Option<UtcTime>,
    cone: usize,
    history: usize,
    page: u32,
}

impl<'a> Selected<'a> {
    pub(super) fn detections(self, budget: &mut usize) -> Option<Vec<Detection<'a>>> {
        let work: BTreeMap<_, _> = self.original.work.iter().map(|w| (w.origin, w)).collect();
        let evaluation = self.evaluation;
        let mut rows = BTreeMap::new();
        let mut conflicts = self.witnesses;
        for (i, request) in evaluation.requests.iter().enumerate() {
            for page in &request.pages {
                *budget = budget.checked_sub(1 + page.detections.len())?;
                for row in &page.detections {
                    rows.insert((i, page.number, row.row), (page.received_at, row));
                }
            }
        }
        // Request order is not receipt order. Conflict starts only once
        // both changed variants have actually become visible.
        let mut timed: Vec<_> = rows.values().copied().collect();
        timed.sort_by_key(|(at, _)| *at);
        let mut first = BTreeMap::new();
        for (time, row) in timed {
            let earlier = first.entry(&row.candid).or_insert(row);
            if !earlier.same_science(row) {
                conflicts
                    .entry(row.candid.as_str())
                    .and_modify(|t| *t = time.min(*t))
                    .or_insert(time);
            }
        }
        let mut result = vec![];
        let mut observed = BTreeSet::new();
        for path in &evaluation.spatial {
            let origins = &evaluation.requests.get(path.cone)?.origins;
            *budget = budget.checked_sub(1 + origins.len())?;
            let &(at, row) = rows.get(&(path.history, path.page, path.row))?;
            // The lookup retains repeated receipts even for conflicted
            // keys. Keep each scientific variant once per cone here.
            if !observed.insert((path.cone, &row.candid, row.science())) {
                continue;
            }
            if result.len() + origins.len() > super::MAX_EVIDENCE {
                return None;
            }
            for origin in origins {
                let Origin::Position(anchor) = origin else {
                    continue;
                };
                let index = Anchor {
                    report: self.report,
                    claim: anchor.claim,
                };
                let queried = *work.get(anchor)?;
                let event = queried.event.as_deref()?;
                result.push(Detection {
                    at,
                    row,
                    queried,
                    origin: index,
                    event,
                    conflict_at: conflicts.get(row.candid.as_str()).copied(),
                    cone: path.cone,
                    history: path.history,
                    page: path.page,
                });
            }
        }
        result.sort_by_key(|r| {
            (
                r.event,
                r.row.object_id.as_str(),
                &r.row.candid,
                r.origin,
                r.at,
                r.page,
                r.row.row,
            )
        });
        Some(result)
    }
}

fn timing(start: Option<Tai>, times: &[Option<Tai>]) -> Timing {
    let Some(t) = start else {
        return Timing::Unresolved;
    };
    if !times.is_empty() && times.iter().all(|v| v.is_some_and(|x| x < t)) {
        Timing::AfterAllTriggers
    } else if !times.is_empty() && times.iter().all(|v| v.is_some_and(|x| x > t)) {
        Timing::BeforeAllTriggers
    } else {
        Timing::Unresolved
    }
}

pub(super) struct Context<'a, 'scope> {
    pub at: UtcTime,
    pub reports: &'a [Report],
    pub scopes: &'scope [Scope],
    pub status: &'a [Status],
    pub leaders: &'a BTreeSet<usize>,
    pub trigger_reports: &'a [usize],
    pub analysis: &'a Analysis,
}

impl Context<'_, '_> {
    pub fn observe(
        &self,
        pair: &mut Decision,
        rows: &[&Detection<'_>],
        documents: &Documents<'_>,
        budget: &mut usize,
    ) -> Option<usize> {
        if rows.is_empty() {
            return Some(0);
        }
        let mut times = vec![];
        for &i in self.trigger_reports {
            *budget = budget.checked_sub(1 + self.scopes[i].triggers.len())?;
            for trigger in &self.scopes[i].triggers {
                if trigger.event == pair.event {
                    if self.status[i] != Status::Current {
                        let alternatives = documents.get(self.reports[i].number.as_str())?;
                        for j in alternatives.leaders() {
                            *budget = budget.checked_sub(1)?;
                            if self.leaders.contains(&i) {
                                pair.conflicts.insert(j);
                            } else {
                                pair.replacements.insert(j);
                            }
                        }
                        if !self.leaders.contains(&i) {
                            continue;
                        }
                    }
                    let origin = Anchor {
                        report: i,
                        claim: trigger.claim,
                    };
                    pair.triggers.push(origin);
                    if self.status[i] == Status::Current {
                        times.push(trigger.at)
                    } else {
                        pair.conflict_passages
                            .insert(ConflictPassage::Claim(origin));
                        times.push(None)
                    }
                }
            }
        }
        let mut exposures = BTreeSet::new();
        let mut remaining = super::MAX_EVIDENCE;
        for row in rows {
            let origin = row.origin;
            let number = &self.reports[origin.report].number;
            if self.status[origin.report] != Status::Current {
                let alternatives = documents.get(number.as_str())?;
                let mut disputed = false;
                for i in alternatives.leaders() {
                    let positions = &self.scopes[i].positions;
                    *budget = budget.checked_sub(1 + positions.len())?;
                    if self.status[i] != Status::Current {
                        for (event, claim) in positions {
                            if event == row.event
                                && self.reports[i].claims[*claim].target.as_ref()
                                    == Some(&row.queried.instrument)
                            {
                                disputed = true;
                                pair.conflict_passages
                                    .insert(ConflictPassage::Claim(Anchor {
                                        report: i,
                                        claim: *claim,
                                    }));
                            }
                        }
                    }
                }
                for i in alternatives.leaders() {
                    if disputed {
                        pair.conflicts.insert(i);
                    } else {
                        pair.replacements.insert(i);
                    }
                }
            }
            *budget = budget.checked_sub(1 + self.analysis.work.len())?;
            let mut compared: Vec<(usize, [Angle; 2], Angle)> = vec![];
            let conflict = row.conflict_at.is_some_and(|t| t <= self.at);
            for location in &self.analysis.work {
                let i = location.origin.report;
                // Only a verified query can supply this row. Its already
                // known centre can be checked against every rival circle
                // of that scoped measurement, including revisions.
                // The 20 arcsec cap applies only to discovery.
                if self.status[i] != Status::Current
                    || self.reports[i].number != *number
                    || location.event != row.queried.event
                    || location.instrument != row.queried.instrument
                    || !matches!(
                        self.reports[i].claims[location.origin.claim].detail,
                        Detail::Position {
                            frame: Some("J2000"),
                            radius_arcsec: Some(_),
                            ..
                        }
                    )
                {
                    continue;
                }
                let [a, b] = location.centre_deg_decimal.each_ref();
                let ra = Angle::right_ascension(a).ok()?;
                let dec = Angle::declination(b).ok()?;
                let radius =
                    Angle::positive_arcseconds(location.radius_arcsec_decimal.as_deref()?).ok()?;
                let distance = angles::between([&ra, &dec], row.row.centre.each_ref())?;
                let inside = distance.within(&radius, None)?;
                let start = row.row.synthetic_start_utc.and_then(Tai::from_utc);
                let timing = if conflict {
                    Timing::Unresolved
                } else {
                    *budget = budget.checked_sub(times.len())?;
                    timing(start, &times)
                };
                if inside
                    && timing == Timing::AfterAllTriggers
                    && let Some(t) = start
                {
                    exposures.insert(t);
                }
                remaining = remaining.checked_sub(1)?;
                let index = pair.observations.len();
                pair.observations.push(Observation {
                    cone: row.cone,
                    history: row.history,
                    page: row.page,
                    row: row.row.row,
                    candid: row.row.candid.clone(),
                    queried: origin,
                    position: location.origin,
                    separation_arcsec: distance.arcsec,
                    inside,
                    rivals: vec![],
                    timing,
                    conflict,
                });
                // A disjoint rival can dispute the pair while another overlaps.
                // Record both comparisons for this exact row and query origin.
                *budget = budget.checked_sub(compared.len())?;
                for (previous, centre, bound) in &compared {
                    if pair.observations[*previous].inside == inside {
                        continue;
                    }
                    remaining = remaining.checked_sub(1)?;
                    let distance = angles::between([&ra, &dec], centre.each_ref())?;
                    let (containing, excluding) = if inside {
                        (index, *previous)
                    } else {
                        (*previous, index)
                    };
                    let position = pair.observations[excluding].position;
                    pair.observations[containing].rivals.push(Rival {
                        position,
                        separation_arcsec: distance.arcsec,
                        overlap: distance.within(&radius, Some(bound))?,
                    });
                }
                compared.push((index, [ra, dec], radius));
            }
            if compared.is_empty() {
                remaining = remaining.checked_sub(1)?;
                pair.uncompared.push(Uncompared {
                    cone: row.cone,
                    history: row.history,
                    page: row.page,
                    row: row.row.row,
                    candid: row.row.candid.clone(),
                    queried: origin,
                    conflict,
                });
            }
        }
        Some(exposures.len())
    }
}
