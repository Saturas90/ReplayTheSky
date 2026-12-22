//! Explicit Fink transport and scheduling. Reads never invoke this port.
//! The caller supplies an independent clock and enforces the request deadline.
use super::{Result, StoreError};
use crate::core::{
    UtcTime,
    lookup::{Evaluation, Lookup, Page, PageState, Plan, Synthetic},
};
use chrono::TimeDelta;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Live,
    Synthetic,
}

/// Transport metadata stays private. Use only a validated provider validator
/// for the exact representation and omit all other response headers.
#[derive(Serialize, Deserialize, Debug)]
pub enum Validator {
    ETag(String),
    LastModified(String),
}

impl Validator {
    pub(crate) fn valid(&self) -> bool {
        match self {
            Self::ETag(text) => {
                text.len() <= 256
                    && text
                        .strip_prefix("W/")
                        .unwrap_or(text)
                        .strip_prefix('"')
                        .and_then(|v| v.strip_suffix('"'))
                        .is_some_and(|tag| {
                            tag.bytes().all(|b| b == b'!' || (b'#'..=b'~').contains(&b))
                        })
            }
            Self::LastModified(text) => {
                const IMF: &str = "%a, %d %b %Y %H:%M:%S GMT";
                text.len() == 29
                    && chrono::NaiveDateTime::parse_from_str(text, IMF)
                        .is_ok_and(|at| at.format(IMF).to_string() == *text)
            }
        }
    }
}

pub struct Request<'a> {
    pub query: &'a Lookup,
    pub page: u32,
    pub timeout: Duration,
    pub validator: Option<&'a Validator>,
}

pub enum Reply {
    /// The caller has authorized local retention of this representation.
    Page {
        bytes: Vec<u8>,
        state: PageState,
        synthetic: Option<Synthetic>,
        validator: Option<Validator>,
    },
    NotModified,
    ReferenceOnly(Vec<u8>),
    Failed {
        reason: Failure,
        /// Absolute UTC after parsing either supported Retry-After spelling.
        retry_after: Option<UtcTime>,
    },
}

pub trait Transport {
    fn now(&self) -> UtcTime;
    fn fetch(&mut self, request: Request<'_>) -> Reply;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Failure {
    Timeout,
    RateLimited,
    Server(u16),
    Denied,
    Provider,
    Pending,
    Uncovered,
    Transport,
    Redirect,
    Format,
    Oversize,
    Restricted,
    EvaluationTooLarge,
}

impl Failure {
    pub(crate) fn local_gap(self) -> bool {
        matches!(self, Self::Pending | Self::Uncovered)
    }

    pub(crate) fn transient(self) -> bool {
        matches!(
            self,
            Self::Timeout | Self::RateLimited | Self::Server(500..=599)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Accepted,
    Empty,
    Partial,
    Truncated,
    Failed(Failure),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub handle: String,
    pub query: Lookup,
    pub page: u32,
    pub requested_at: UtcTime,
    pub received_at: UtcTime,
    pub sha256: Option<String>,
    pub revalidated_from: Option<String>,
    pub outcome: Outcome,
    pub retry_at: Option<UtcTime>,
}

/// Completeness refers to the request sequence. It never asserts survey
/// coverage, public availability or a live exposure time scale.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Progress {
    Pending,
    Deferred,
    Complete,
    Partial,
    Stopped,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub revision: String,
    pub report_sha256: String,
    pub candid: String,
    pub handle: String,
    pub row: usize,
}

/// One accepted or conflicted key per distinct detection. Repeats count
/// additional occurrences of an unchanged key in this refresh. A limited
/// assessment counts only established conflicts and quarantined rows.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub accepted: usize,
    pub repeated: usize,
    pub conflicted: usize,
    pub rejected_rows: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub revision: String,
    pub mode: Mode,
    pub refresh: String,
    pub handle: String,
    pub started_at: UtcTime,
    /// Time of this sealed prefix, including starts and failed attempts.
    pub cutoff: UtcTime,
    /// Latest usable response in this refresh, including a completed empty page.
    pub received_at: Option<UtcTime>,
    pub last_success_at: Option<UtcTime>,
    pub progress: Progress,
    /// Input pages remain available. Neither candidate nor attachment
    /// decisions could be made within the assessment budget.
    pub assessment_limited: bool,
    pub retry_at: Option<UtcTime>,
    pub attempts: Vec<Attempt>,
    pub counts: Counts,
    pub previous_variants: Vec<Variant>,
    pub evaluation: serde_json::Value,
}

pub(crate) struct Batch {
    queries: BTreeMap<Lookup, usize>,
}

impl Batch {
    pub fn new() -> Self {
        Self {
            queries: BTreeMap::new(),
        }
    }

    /// One sequential provider. Bound both the seed cones and the number
    /// of expanded objects. Pagination beyond this batch stays resumable.
    pub fn admit(&mut self, query: &Lookup) -> bool {
        if let Some(count) = self.queries.get_mut(query) {
            if *count >= 2 {
                return false;
            }
            *count += 1;
        } else {
            let history = matches!(query, Lookup::History(_));
            if self
                .queries
                .keys()
                .filter(|q| matches!(q, Lookup::History(_)) == history)
                .count()
                >= 10
            {
                return false;
            }
            self.queries.insert(query.clone(), 1);
        }
        true
    }
}

pub(crate) struct Run {
    pub assessment_limited: bool,
    pub previous_variants: Vec<Variant>,
    pub raw_bytes: usize,
    pub refresh: String,
    pub started_at: UtcTime,
    pub blocked_until: Option<UtcTime>,
    pub attempts: Vec<Attempt>,
    pub pages: Vec<Page>,
}

/// A partial page can date its returned rows. Only a completed page
/// without rejected rows can establish an empty response.
pub(crate) fn usable_response(page: &Page) -> bool {
    !page.objects.is_empty()
        || !page.detections.is_empty()
        || (page.state == PageState::Last && page.quarantine.is_empty())
}

impl Run {
    pub fn handle(&self) -> &str {
        self.attempts.last().map_or(&self.refresh, |a| &a.handle)
    }

    pub fn cutoff(&self) -> UtcTime {
        self.attempts
            .last()
            .map_or(self.started_at, |a| a.received_at)
    }

    pub fn retry_at(&self) -> Option<UtcTime> {
        self.attempts
            .last()
            .map_or(self.blocked_until, |a| a.retry_at)
    }

    pub fn failures(&self) -> usize {
        let Some(last) = self.attempts.last() else {
            return 0;
        };
        self.attempts
            .iter()
            .rev()
            .take_while(|a| {
                a.query == last.query
                    && a.page == last.page
                    && matches!(a.outcome, Outcome::Failed(f) if f.transient())
            })
            .count()
    }

    pub fn evaluate<'a>(&'a self, plan: &'a Plan) -> Result<Evaluation<'a>> {
        let conflicts = self
            .previous_variants
            .iter()
            .map(|v| v.candid.as_str())
            .collect();
        if self.assessment_limited {
            plan.evidence(&self.pages, self.cutoff(), &conflicts)
        } else {
            plan.evaluate_with_conflicts(&self.pages, self.cutoff(), &conflicts)
        }
        .map_err(|error| match error {
            crate::core::lookup::InvalidRefresh::TooLarge => StoreError::EvaluationTooLarge,
            _ => StoreError::InvalidRecord,
        })
    }

    fn actionable(&self, query: &Lookup, page: u32) -> bool {
        !self.attempts.iter().any(|a| {
            a.page == page
                && a.query == *query
                && matches!(a.outcome,Outcome::Failed(f) if f.local_gap())
        })
    }

    pub fn progress(&self, evaluation: &Evaluation<'_>) -> Progress {
        if self.assessment_limited {
            return Progress::Stopped;
        }
        if let Some(Outcome::Failed(reason)) = self.attempts.last().map(|a| a.outcome)
            && !reason.local_gap()
        {
            return if reason.transient() && self.failures() <= 2 {
                Progress::Deferred
            } else {
                Progress::Stopped
            };
        }
        // A whole page without one recognizable row can indicate schema
        // drift. Preserve its quarantine evidence and stop this batch.
        if self.pages.last().is_some_and(|p| {
            !p.quarantine.is_empty() && p.objects.is_empty() && p.detections.is_empty()
        }) {
            return Progress::Stopped;
        }
        if evaluation.requests.iter().any(|work| {
            work.next_page
                .is_some_and(|page| self.actionable(&work.query, page))
        }) {
            if self.retry_at().is_some() {
                Progress::Deferred
            } else {
                Progress::Pending
            }
        } else if self.pages.is_empty() {
            Progress::Stopped
        } else if self
            .attempts
            .iter()
            .any(|a| matches!(a.outcome,Outcome::Failed(f) if f.local_gap()))
            || self
                .pages
                .iter()
                .any(|p| p.state == PageState::Truncated || !p.quarantine.is_empty())
        {
            Progress::Partial
        } else {
            Progress::Complete
        }
    }

    pub fn counts(&self, evaluation: &Evaluation<'_>) -> Counts {
        let mut keys = BTreeSet::new();
        let mut repeated = 0;
        for row in self.pages.iter().flat_map(|page| &page.detections) {
            if !self.assessment_limited
                && !evaluation.conflicting_candids.contains(row.candid.as_str())
                && !keys.insert(&row.candid)
            {
                repeated += 1;
            }
        }
        Counts {
            accepted: keys.len(),
            repeated,
            conflicted: evaluation.conflicting_candids.len(),
            rejected_rows: self.pages.iter().map(|p| p.quarantine.len()).sum(),
        }
    }

    pub fn within_budget(&self) -> bool {
        self.pages.len() <= 128
            && self
                .pages
                .iter()
                .map(|p| p.objects.len() + p.quarantine.len() + p.detections.len())
                .sum::<usize>()
                <= 16_384
            && self
                .pages
                .iter()
                .map(|p| p.unknown_fields.len())
                .sum::<usize>()
                <= 100_000
    }

    pub fn next(&self, plan: &Plan) -> Result<Option<(Lookup, u32)>> {
        let evaluation = self.evaluate(plan)?;
        if !matches!(
            self.progress(&evaluation),
            Progress::Pending | Progress::Deferred
        ) {
            return Ok(None);
        }
        Ok(evaluation.requests.into_iter().find_map(|work| {
            work.next_page
                .filter(|n| self.actionable(&work.query, *n))
                .map(|n| (work.query, n))
        }))
    }

    /// Retries are user-driven. Persist the deadline before returning. A
    /// third transient response also throttles the next explicit refresh.
    pub fn backoff(
        &self,
        at: UtcTime,
        retry_after: Option<UtcTime>,
        jitter: u8,
    ) -> Result<UtcTime> {
        if let Some(until) = retry_after {
            return Ok(until.max(at));
        }
        let delay = 1000_i64 << self.failures().min(2);
        at.checked_add_signed(TimeDelta::milliseconds(delay + i64::from(jitter)))
            .ok_or(StoreError::InvalidRecord)
    }
}
