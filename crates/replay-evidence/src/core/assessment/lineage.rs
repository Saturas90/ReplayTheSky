//! Discussion identity is deliberately separate from counterpart evidence.
//! Each episode may participate in at most one uncontested direct pair.
use super::{BTreeMap, BTreeSet, Context, Documents, Scope, Status, UtcTime};
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    pub members: Vec<String>,
    pub opened_at: UtcTime,
    pub opened_by: Vec<usize>,
    pub predecessors: Vec<String>,
    pub closed_at: Option<UtcTime>,
    pub closed_by: Vec<usize>,
    pub successors: Vec<String>,
}

#[derive(Default)]
pub(super) struct Lineage<'a> {
    pub events: Vec<Event>,
    pub active: BTreeMap<&'a str, usize>,
    pub withheld: BTreeSet<usize>,
    links: Vec<usize>,
    origins: BTreeMap<&'a str, BTreeSet<usize>>,
}

#[derive(Default)]
struct Pair {
    positive: Vec<usize>,
    opposed: Vec<usize>,
}

type Reasons<'a> = BTreeMap<&'a str, BTreeSet<usize>>;

fn groups<'a>(
    scopes: &'a [Scope],
    status: &[Status],
    leaders: &BTreeSet<usize>,
    withheld: &mut BTreeSet<usize>,
    why: &mut Reasons<'a>,
) -> BTreeMap<&'a str, &'a str> {
    let mut links = BTreeMap::<_, Pair>::new();
    for &i in leaders {
        let Some(link) = &scopes[i].link else {
            continue;
        };
        let mut names = link.events.each_ref().map(String::as_str);
        names.sort();
        let pair = links.entry(names).or_default();
        if link.joined && status[i] == Status::Current {
            pair.positive.push(i);
        } else {
            pair.opposed.push(i);
        }
        for name in names {
            why.entry(name).or_default().insert(i);
        }
    }
    let mut neighbours = BTreeMap::<_, Vec<_>>::new();
    for (&[a, b], link) in &links {
        if !link.positive.is_empty() && link.opposed.is_empty() {
            neighbours.entry(a).or_default().push(b);
            neighbours.entry(b).or_default().push(a);
        }
    }
    withheld.clear();
    let mut partners = BTreeMap::new();
    for ([a, b], link) in links {
        if link.positive.is_empty() {
            continue;
        }
        if link.opposed.is_empty() && neighbours[a].len() == 1 && neighbours[b].len() == 1 {
            partners.insert(a, b);
            partners.insert(b, a);
        } else {
            withheld.extend(link.positive);
        }
    }
    partners
}

impl<'a> Lineage<'a> {
    // A verified historical request still identifies its own episode
    // when a backdated replacement drops the original position entirely.
    pub fn record_origin(&mut self, event: &'a str, report: usize) {
        self.origins.entry(event).or_default().insert(report);
    }

    pub fn advance(
        &mut self,
        context: &Context<'_, 'a>,
        documents: &Documents<'_>,
        budget: &mut usize,
    ) -> Option<()> {
        let Context {
            scopes,
            status,
            leaders,
            at,
            ..
        } = *context;
        let mut why = Reasons::new();
        for i in self.links.drain(..) {
            if leaders.contains(&i) {
                continue;
            }
            // A replacement may remove a discussion without mentioning
            // either old name. Record it for both former participants.
            for replacement in documents.get(context.reports[i].number.as_str())?.leaders() {
                *budget = budget.checked_sub(1)?;
                for event in &scopes[i].events {
                    why.entry(event.as_str()).or_default().insert(replacement);
                }
            }
        }
        for &i in leaders {
            if scopes[i].link.is_some() {
                self.links.push(i);
                if status[i] != Status::Current {
                    // The contrary edition need not repeat either name.
                    // It still explains why this pairing lost authority.
                    for j in documents.get(context.reports[i].number.as_str())?.leaders() {
                        *budget = budget.checked_sub(1)?;
                        for event in &scopes[i].events {
                            why.entry(event.as_str()).or_default().insert(j);
                        }
                    }
                }
            }
            *budget = budget.checked_sub(scopes[i].events.len())?;
            for event in &scopes[i].events {
                self.record_origin(event, i);
            }
        }
        let partners = groups(scopes, status, leaders, &mut self.withheld, &mut why);
        let mut next = BTreeMap::new();
        for &name in self.origins.keys() {
            if next.contains_key(name) {
                continue;
            }
            // Active keys borrow the input names. Only stored episodes own their members.
            let members: Vec<_> = std::iter::once(name)
                .chain(partners.get(name).copied())
                .collect();
            let previous: BTreeSet<_> = members
                .iter()
                .filter_map(|m| self.active.get(m).copied())
                .collect();
            let index = if let Some(&j) = previous.first()
                && self.events[j].members == members
            {
                j
            } else {
                let mut sources = BTreeSet::<usize>::new();
                let mut predecessors = vec![];
                for &j in &previous {
                    let old = &self.events[j];
                    predecessors.push(old.id.clone());
                    for former in &old.members {
                        if let Some(indices) = why.get(former.as_str()) {
                            sources.extend(indices)
                        }
                    }
                }
                for &member in &members {
                    if let Some(indices) = why.get(member) {
                        sources.extend(indices)
                    }
                    if previous.is_empty() {
                        sources.extend(&self.origins[member])
                    }
                }
                *budget = budget.checked_sub(1 + sources.len())?;
                if self.events.len() >= 8192 {
                    return None;
                }
                predecessors.sort();
                let mut hash = Sha256::new();
                hash.update(at.to_rfc3339());
                for key in members
                    .iter()
                    .copied()
                    .chain(predecessors.iter().map(String::as_str))
                {
                    hash.update([0]);
                    hash.update(key);
                }
                let id = format!("{:x}", hash.finalize());
                for j in previous {
                    let old = &mut self.events[j];
                    old.closed_at = Some(at);
                    old.closed_by.extend(&sources);
                    old.closed_by.sort_unstable();
                    old.closed_by.dedup();
                    old.successors.push(id.clone());
                }
                let index = self.events.len();
                self.events.push(Event {
                    id,
                    members: members.iter().copied().map(str::to_owned).collect(),
                    opened_at: at,
                    opened_by: sources.into_iter().collect(),
                    predecessors,
                    closed_at: None,
                    closed_by: vec![],
                    successors: vec![],
                });
                index
            };
            for member in members {
                next.insert(member, index);
            }
        }
        self.active = next;
        Some(())
    }
}
