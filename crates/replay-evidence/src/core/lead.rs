//! Offline comparison of frozen, independently adjudicated proposal and
//! reference histories. The caller pins the window, evidence and rules and
//! resolves aliases before matching. No current archive lookup is involved.
use super::{
    Mode,
    time::{Tai, Time},
};
use std::{collections::BTreeMap, ops::RangeInclusive};

/// Exact scoped keys for one frozen matching unit.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Pair<'a> {
    pub episode: &'a str,
    pub candidate: &'a str,
}

/// Each entry describes one immutable edition, including its payload and
/// request scope. The two captures are the first verified ones of their kind.
#[derive(Default)]
pub struct Dates<'a> {
    pub release: Option<&'a Time<'a>>,
    pub public_capture: Option<Tai>,
    pub received: Option<Tai>,
}

impl<'a> Dates<'a> {
    pub fn published(release: &'a Time<'a>) -> Self {
        Self {
            release: Some(release),
            ..Self::default()
        }
    }

    fn public_by(&self) -> Option<Tai> {
        match (self.release, self.public_capture) {
            (Some(date), Some(capture)) if capture < date.earliest => None,
            (Some(date), Some(capture)) => Some(date.latest.min(capture)),
            (Some(date), None) => Some(date.latest),
            (None, capture) => capture,
        }
    }
}

/// A reproduced positive decision at an actual prefix boundary. Include *all*
/// dependencies, including the scoped search response that supplied a name.
pub struct Proposal<'a> {
    pub pair: Pair<'a>,
    pub at: Tai,
    pub inputs: &'a [&'a str],
}

/// An explicit claim adjudicated against the frozen association endpoint.
pub struct Mention<'a> {
    pub pair: Pair<'a>,
    pub edition: &'a str,
}

pub struct Trial<'a> {
    pub mode: Mode,
    /// Inclusive end of the declared UTC window, converted to continuous TAI.
    pub through: Tai,
    /// Exact, scoped edition keys from a frozen manifest. An edit or a
    /// different payload always has its own key, even for the same document.
    pub editions: BTreeMap<&'a str, Dates<'a>>,
    pub proposals: &'a [Proposal<'a>],
    pub mentions: &'a [Mention<'a>],
}

/// Pair-level eligibility supplied by the independent reference assessment.
pub enum Sample {
    Development,
    Unadjudicated,
    IncompleteCoverage,
    CoveredMatch,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Exclusion {
    NonStrictClock,
    Development,
    Unadjudicated,
    IncompleteCoverage,
    NoProposal,
    UnavailableInputs,
    NoMention,
    UnknownPublication,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Lead {
    pub proposed_at: Tai,
    pub first_mention: RangeInclusive<Tai>,
}

impl Lead {
    /// Signed physical duration, retaining the precision of the reference.
    pub fn nanoseconds(&self) -> RangeInclusive<i64> {
        let at = self.proposed_at.nanoseconds();
        self.first_mention.start().nanoseconds() - at..=self.first_mention.end().nanoseconds() - at
    }
}

impl Trial<'_> {
    pub fn lead(&self, pair: Pair<'_>, sample: Sample) -> Result<Lead, Exclusion> {
        let available_by = match self.mode {
            Mode::StrictPublic => Dates::public_by,
            Mode::StrictReceived => |dates: &Dates<'_>| dates.received,
            Mode::SyntheticReceived | Mode::Reconstruction => {
                return Err(Exclusion::NonStrictClock);
            }
        };
        match sample {
            Sample::Development => return Err(Exclusion::Development),
            Sample::Unadjudicated => return Err(Exclusion::Unadjudicated),
            Sample::IncompleteCoverage => return Err(Exclusion::IncompleteCoverage),
            Sample::CoveredMatch => {}
        }
        if pair.episode.trim().is_empty() || pair.candidate.trim().is_empty() {
            return Err(Exclusion::Unadjudicated);
        }

        let mut proposals = self
            .proposals
            .iter()
            .filter(|p| p.pair == pair && p.at <= self.through)
            .peekable();
        proposals.peek().ok_or(Exclusion::NoProposal)?;
        let proposed_at = proposals
            .filter(|p| {
                !p.inputs.is_empty()
                    && p.inputs.iter().all(|id| {
                        !id.trim().is_empty()
                            && self
                                .editions
                                .get(id)
                                .and_then(available_by)
                                .is_some_and(|at| at <= p.at)
                    })
            })
            .map(|p| p.at)
            .min()
            .ok_or(Exclusion::UnavailableInputs)?;

        // A later capture alone cannot date a public statement. An undated
        // matching claim can precede every dated one, so keep it censored.
        let mut first: Option<RangeInclusive<Tai>> = None;
        for mention in self.mentions.iter().filter(|m| m.pair == pair) {
            let dates = self
                .editions
                .get(mention.edition)
                .ok_or(Exclusion::UnknownPublication)?;
            if mention.edition.trim().is_empty() {
                return Err(Exclusion::UnknownPublication);
            }
            let date = dates.release.ok_or(Exclusion::UnknownPublication)?;
            let latest = dates.public_by().ok_or(Exclusion::UnknownPublication)?;
            if date.earliest > self.through {
                continue;
            }
            first = Some(match first {
                None => date.earliest..=latest,
                Some(earlier) => date.earliest.min(*earlier.start())..=latest.min(*earlier.end()),
            });
        }
        let first_mention = first.ok_or(Exclusion::NoMention)?;
        // A later uncertain claim cannot undo an established first mention.
        if *first_mention.end() > self.through {
            return Err(Exclusion::UnknownPublication);
        }
        Ok(Lead {
            proposed_at,
            first_mention,
        })
    }
}
