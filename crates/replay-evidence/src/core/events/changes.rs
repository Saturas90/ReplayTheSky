//! Compare all active discussions, independent of display filters. Report
//! payload identity includes the document, edition and exact source fields.
//! Neither vector indices nor delivery wrappers identify a scientific change.
use super::{Assessment, BTreeMap, BTreeSet, EventIndex, Report, Serialize, State};
use crate::core::assessment::Event;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    New,
    Changed,
    Withdrawn,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Withdrawn {
    pub event: String,
    pub object: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: Kind,
    /// Absent if a backdated edition removed the entire earlier discussion.
    pub current_id: Option<String>,
    /// Resolve only in the explicitly acknowledged report publication.
    pub previous_ids: Vec<String>,
    pub members: Vec<String>,
    /// Withdrawals concern individual pairs, even in a multi-candidate case.
    pub withdrawn: Vec<Withdrawn>,
    /// Replacements for earlier direct sources and effective withdrawals.
    /// Read reconciliation.versions for their status, including conflicts.
    pub replacements: BTreeSet<usize>,
}

pub(crate) struct Publication<'a> {
    pub reports: &'a [Report],
    pub assessment: &'a Assessment,
    pub index: &'a EventIndex,
}

// A successor can drop all names and measurements. Follow only the same
// document from a directly scoped authoritative edition for each member.
fn replaced_sources<'a>(
    latest: &Publication<'_>,
    previous: &Publication<'a>,
) -> BTreeMap<&'a str, BTreeSet<usize>> {
    let mut current = BTreeMap::<_, Vec<usize>>::new();
    for &i in &latest.index.leaders {
        current
            .entry(&latest.reports[i].number)
            .or_default()
            .push(i);
    }
    let mut replaced = BTreeMap::<_, BTreeSet<_>>::new();
    for (event, direct) in &previous.index.origins {
        for &report in direct {
            let old = &previous.reports[report];
            if let Some(heads) = current.get(&old.number)
                && heads
                    .iter()
                    .any(|&i| latest.reports[i].payload_sha256 != old.payload_sha256)
            {
                replaced.entry(event.as_str()).or_default().extend(heads);
            }
        }
    }
    replaced
}

type Pair<'a> = (&'a str, &'a str);

#[derive(PartialEq)]
struct Evidence<'a> {
    sources: BTreeSet<&'a str>,
    states: BTreeMap<Pair<'a>, State>,
    lineage: Vec<Vec<&'a [String]>>,
}

impl Evidence<'_> {
    fn record_losses(
        &self,
        members: &[String],
        current: Option<&Self>,
        withdrawn: &mut Vec<Withdrawn>,
    ) {
        for (&(event, object), &old) in &self.states {
            if matches!(old, State::Supported | State::Proposed)
                && members.iter().any(|m| m == event)
                && current.is_none_or(|now| !now.states.contains_key(&(event, object)))
            {
                withdrawn.push(Withdrawn {
                    event: event.into(),
                    object: object.into(),
                });
            }
        }
    }
}

impl<'a> Publication<'a> {
    fn active(&self) -> impl Iterator<Item = (&'a Event, Evidence<'a>)> {
        // A merge and its reversal can leave the very same current sources.
        // Each member has one chronological path and one active owner.
        let mut paths = BTreeMap::<_, Vec<_>>::new();
        for event in &self.assessment.events {
            for name in &event.members {
                paths
                    .entry(name)
                    .or_default()
                    .push(event.members.as_slice());
            }
        }
        self.index.rows.iter().filter_map(move |row| {
            let item = &self.assessment.events[row.event];
            if item.closed_at.is_some() {
                return None;
            }
            let sources = row
                .reports
                .iter()
                .map(|&i| self.reports[i].payload_sha256.as_str())
                .collect();
            let states = row
                .decisions
                .iter()
                .map(|&i| {
                    let d = &self.assessment.decisions[i];
                    ((d.event.as_str(), d.object.as_str()), d.state)
                })
                .collect();
            let lineage = item
                .members
                .iter()
                .filter_map(|name| paths.remove(name))
                .collect();
            Some((
                item,
                Evidence {
                    sources,
                    states,
                    lineage,
                },
            ))
        })
    }
}

// A split or merge changes the opened discussion. Match by its exact scoped
// members to retain the earlier links. A backdated duplicate can move the
// opening instant and change its opaque ID without changing the evidence.
pub(crate) fn changes(latest: Publication<'_>, previous: Option<Publication<'_>>) -> Vec<Change> {
    let replaced = previous
        .as_ref()
        .map(|p| replaced_sources(&latest, p))
        .unwrap_or_default();
    let replacements = |names: &[String]| {
        names
            .iter()
            .filter_map(|m| replaced.get(m.as_str()))
            .flatten()
            .copied()
            .collect()
    };
    let before: Vec<_> = previous.iter().flat_map(Publication::active).collect();
    let mut by_member = BTreeMap::new();
    for (i, (item, _)) in before.iter().enumerate() {
        for name in &item.members {
            by_member.insert(name, i);
        }
    }
    let mut result = vec![];
    for (item, evidence) in latest.active() {
        let prior: BTreeSet<_> = item
            .members
            .iter()
            .filter_map(|m| by_member.remove(m))
            .collect();
        if let Some(&i) = prior.first()
            && item.members == before[i].0.members
            && evidence == before[i].1
        {
            continue;
        }
        let mut withdrawn = vec![];
        for (&(event, object), &state) in &evidence.states {
            if state == State::Withdrawn
                && !prior
                    .iter()
                    .any(|&i| before[i].1.states.get(&(event, object)) == Some(&State::Withdrawn))
            {
                withdrawn.push(Withdrawn {
                    event: event.into(),
                    object: object.into(),
                });
            }
        }
        for &i in &prior {
            before[i]
                .1
                .record_losses(&item.members, Some(&evidence), &mut withdrawn);
        }
        let kind = if prior.is_empty() {
            Kind::New
        } else if !withdrawn.is_empty()
            || evidence.sources.is_empty()
                && prior.iter().any(|&i| {
                    item.members == before[i].0.members && !before[i].1.sources.is_empty()
                })
        {
            Kind::Withdrawn
        } else {
            Kind::Changed
        };
        result.push(Change {
            kind,
            current_id: Some(item.id.clone()),
            previous_ids: prior.into_iter().map(|i| before[i].0.id.clone()).collect(),
            members: item.members.clone(),
            withdrawn,
            replacements: replacements(&item.members),
        });
    }
    // A replacement may remove a name before its original receipt ever
    // becomes authoritative. The previous pin is the only valid link then.
    let missing: BTreeSet<_> = by_member.values().copied().collect();
    for i in missing {
        let item = before[i].0;
        let members: Vec<_> = item
            .members
            .iter()
            .filter(|m| by_member.contains_key(m))
            .cloned()
            .collect();
        let mut withdrawn = vec![];
        before[i].1.record_losses(&members, None, &mut withdrawn);
        result.push(Change {
            kind: Kind::Withdrawn,
            current_id: None,
            previous_ids: vec![item.id.clone()],
            replacements: replacements(&members),
            members,
            withdrawn,
        });
    }
    result
}
