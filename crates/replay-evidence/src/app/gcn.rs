//! The only remote GCN selections accepted by the transport.
pub use super::sync::{Failure, Mode, Progress, Validator};
use super::{Rejection, bounded_decimal_id};
use crate::core::UtcTime;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::time::Duration;

pub const BATCH: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Request {
    Circular(CircularRequest),
    Archive(ArchivePage),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArchivePage {
    First,
    Second,
}

impl ArchivePage {
    pub fn number(self) -> u8 {
        match self {
            Self::First => 1,
            Self::Second => 2,
        }
    }
}

/// Keep decimal tokens exact even when they have leading zeroes or exceed u64.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct CircularRequest {
    number: String,
    version: Option<String>,
}

impl<'de> Deserialize<'de> for CircularRequest {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Tokens {
            number: String,
            version: Option<String>,
        }
        let tokens = Tokens::deserialize(input)?;
        Self::from_tokens(Cow::Owned(tokens.number), tokens.version.map(Cow::Owned))
            .map_err(|_| serde::de::Error::custom("invalid Circular selection"))
    }
}

impl CircularRequest {
    pub fn new(number: &str, version: Option<&str>) -> Result<Self, Rejection> {
        Self::from_tokens(Cow::Borrowed(number), version.map(Cow::Borrowed))
    }

    pub(crate) fn from_tokens(
        number: Cow<'_, str>,
        version: Option<Cow<'_, str>>,
    ) -> Result<Self, Rejection> {
        if !bounded_decimal_id(&number) {
            return Err(Rejection::InvalidCircularId);
        }
        if version.as_deref().is_some_and(|v| !bounded_decimal_id(v)) {
            return Err(Rejection::InvalidVersion);
        }
        Ok(Self {
            number: number.into_owned(),
            version: version.map(Cow::into_owned),
        })
    }

    pub fn number(&self) -> &str {
        &self.number
    }

    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }
}

pub enum Action {
    Import(Vec<String>),
    Discover,
    /// Explicitly resume pending numbers, historical revisions and any
    /// interrupted archive window. Reading a saved revision never does this.
    Resume,
}

pub struct Fetch<'a> {
    pub request: &'a Request,
    pub timeout: Duration,
    pub validator: Option<&'a Validator>,
}

pub enum Reply {
    Data {
        bytes: Vec<u8>,
        validator: Option<Validator>,
    },
    NotModified,
    Failed {
        reason: Failure,
        retry_after: Option<UtcTime>,
    },
}

pub trait Transport {
    fn mode(&self) -> Mode;
    fn now(&self) -> UtcTime;
    fn fetch(&mut self, request: Fetch<'_>) -> Reply;
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub numbers: Vec<String>,
    pub fingerprint: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Page(Page),
    /// Captured but outside any visible membership. A damaged base or
    /// missing bytes can be repaired independently by a later receipt.
    Pending {
        receipt: Option<String>,
    },
    Published {
        receipt: String,
        version: Option<String>,
        repeated: bool,
        conflict: bool,
    },
    Rejected(Rejection),
    Failed(Failure),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub handle: String,
    pub request: Request,
    pub requested_at: UtcTime,
    pub received_at: UtcTime,
    pub sha256: Option<String>,
    pub revalidated_from: Option<String>,
    pub retry_at: Option<UtcTime>,
    pub transient_failures: u8,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub fingerprints: [String; 2],
    pub numbers: Vec<String>,
    pub checked_at: UtcTime,
}

/// Only two observed pages are ever in scope. Even stable overlap cannot
/// establish the contents of an earlier or unobserved part of the archive.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Boundary {
    Interrupted,
    MissingPage,
    Moving,
    MissingAnchor,
    ConfirmAgain,
    PendingDocuments,
    Complete,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Limit {
    Documents,
    Tracking,
    Retries,
    FreshAction,
}

impl Attempt {
    pub(crate) fn stop(&self) -> Option<Limit> {
        if self.transient_failures >= 3 {
            return Some(Limit::Retries);
        }
        match self.outcome {
            Outcome::Failed(
                Failure::Denied
                | Failure::Oversize
                | Failure::Format
                | Failure::Redirect
                | Failure::Restricted
                | Failure::EvaluationTooLarge,
            ) => Some(Limit::FreshAction),
            Outcome::Rejected(reason)
                if !matches!(reason, Rejection::WrongVersion | Rejection::WrongIdentity) =>
            {
                Some(Limit::FreshAction)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub mode: Mode,
    pub started_at: UtcTime,
    pub selected: Vec<String>,
    pub discovery: bool,
    pub progress: Progress,
    pub limit: Option<Limit>,
    pub attempts: Vec<Attempt>,
    pub revision: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub run: Run,
    pub retry_at: Option<UtcTime>,
    pub last_success_at: Option<UtcTime>,
    pub boundary: Option<Boundary>,
    pub last_complete: Option<Window>,
    pub tracked_count: usize,
    pub pending_count: usize,
    /// Number of documents with missing revisions. One historical request
    /// per document is materialized at a time, even for huge version tokens.
    pub gap_count: usize,
    pub pending: Vec<CircularRequest>,
}
