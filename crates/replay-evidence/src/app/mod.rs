//! The storage boundary for one local dataset. Only the application owns the
//! choice of extractor, rules and parameters. Operation IDs are stable across
//! retries of one capture, but a fresh delivery always gets a new ID.
pub mod gcn;
pub(crate) mod recording;
pub mod sync;

use crate::core::{Delivery, Request, UtcTime};
use serde_json::Value;
use std::collections::BTreeSet;

pub const MAX_DATA_BYTES: usize = 5 * 1024 * 1024;
pub(crate) const MAX_ID: usize = 128;

pub(crate) fn bounded_decimal_id(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_ID && text.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Debug, PartialEq, Eq)]
pub enum StoreError {
    Database,
    Filesystem,
    SchemaDrift,
    DifferentProfile,
    UnknownRevision,
    Unavailable,
    InvalidOperation,
    InvalidRecord,
    /// The new batch cannot be evaluated within the pipeline's durable limits.
    EvaluationTooLarge,
}

pub type Result<T> = std::result::Result<T, StoreError>;

impl std::fmt::Display for StoreError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::Database => "SQLite operation failed",
            Self::Filesystem => "Local file operation failed",
            Self::SchemaDrift => "Unsupported or altered database schema",
            Self::DifferentProfile => "The dataset uses a different replay profile",
            Self::UnknownRevision => "Revision unavailable",
            Self::Unavailable => "Evidence missing or damaged",
            Self::InvalidOperation => "Unknown or conflicting capture operation",
            Self::InvalidRecord => "Invalid evidence record",
            Self::EvaluationTooLarge => "Evaluation exceeds the local replay budget",
        })
    }
}

impl std::error::Error for StoreError {}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Retention {
    Local,
    /// Retain the request, time and digest only. No replay or derived data.
    ReferenceOnly,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    Published,
    Rejected(String),
    Restricted,
    Unavailable,
}

pub trait Repository {
    fn capture(
        &mut self,
        operation: &str,
        delivery: &Delivery<'_>,
        rights: Retention,
    ) -> Result<()>;
    fn status(&self, operation: &str) -> Result<Status>;
    /// Finish interrupted work and return the latest complete revision handle.
    fn resume(&mut self) -> Result<Option<String>>;
    fn latest(&self) -> Result<Option<String>>;
    /// Internal evidence for a pinned, inclusive received-time prefix.
    fn read(&self, revision: &str, cutoff: UtcTime) -> Result<Vec<Input>>;
    /// The complete evaluation at publication, never a response to an earlier cutoff.
    fn published_run(&self, revision: &str) -> Result<Value>;
}

pub struct Input {
    pub operation: String,
    pub received_at: UtcTime,
    pub request: Request,
    pub sha256: String,
    pub bytes: Vec<u8>,
    pub document: Option<DocumentVersion>,
}

pub struct DocumentVersion {
    pub number: String,
    pub token: Option<String>,
    pub edited_at: Option<UtcTime>,
    pub published_at: Option<UtcTime>,
    pub payload_sha256: String,
    /// Multiple payloads for this token (or fallback edit time) conflict.
    /// With neither key they are unordered. This flag only considers versions
    /// in this revision and cutoff. No arrival order can select a winner.
    pub has_alternatives: bool,
}

impl Input {
    pub fn delivery(&self) -> Delivery<'_> {
        Delivery {
            received_at: self.received_at,
            request: self.request.clone(),
            bytes: &self.bytes,
        }
    }
}

/// A change to any component requires a separate dataset or a planned upgrade.
pub struct Profile {
    pub extractor: &'static str,
    pub rule: &'static str,
    pub parameters: &'static str,
    pub mode: &'static str,
}

/// Only these bounded codes cross the diagnostic boundary. Parser messages can
/// contain raw text, identifiers, private paths or credentials.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum Rejection {
    InvalidEvidence,
    InvalidCircularId,
    InvalidVersion,
    InvalidCreatedOn,
    InvalidEditedOn,
    InvalidSubject,
    InvalidBody,
    InvalidFormat,
    InvalidEventId,
    Empty,
    TooLarge,
    WrongIdentity,
    WrongVersion,
    UnsupportedFormat,
}

/// Adapters supply a deterministic decoder and call the core for decisions.
/// Neither callback runs under a database transaction. An evaluator receives
/// the entire fixed membership in chronological order, including retries.
pub trait Pipeline {
    const PROFILE: Profile;
    /// Limits on the materialized receipt set, counting every delivery even
    /// when multiple receipts share the same content-addressed file.
    const MAX_RECEIPTS: usize = usize::MAX;
    const MAX_INPUT_BYTES: usize = usize::MAX;

    fn extract(&self, delivery: &Delivery<'_>) -> std::result::Result<Extraction, Rejection>;
    fn evaluate(&self, inputs: &[Input], cutoff: UtcTime) -> Result<Run>;
}

/// The existing synthetic delivery schedule, deliberately isolated from imports.
pub struct Frozen;

#[derive(Default)]
pub struct Extraction {
    pub document: Option<Document>,
    pub observations: Vec<Observation>,
    /// Search context, coverage or extraction gaps attributable to this receipt.
    pub context: Option<Value>,
}

pub struct Document {
    pub number: String,
    pub version: Option<String>,
    /// Only a trustworthy source revision timestamp belongs here.
    pub edited_at: Option<UtcTime>,
    pub published_at: Option<UtcTime>,
    /// Canonical publication without delivery wrappers or mutable enrichments.
    pub payload: Vec<u8>,
    pub claims: Vec<Claim>,
}

pub struct Claim {
    pub pointer: String,
    pub interpretation: String,
    pub event: Option<String>,
    /// Include decoded-field spans for original text or explicit attribution
    /// for normalized selections. Never synthesize offsets for a paraphrase.
    pub detail: Value,
}

pub struct Observation {
    pub object_id: String,
    pub candid: String,
    pub observed_at: UtcTime,
    pub pointer: String,
    pub detail: Value,
}

pub struct Run {
    /// Includes pending work, search origins, response coverage and reasons.
    pub evaluation: Value,
    pub candidates: Vec<CandidateEdge>,
}

/// The scoped detection -> event relation implemented by point-1.
pub struct CandidateEdge {
    pub event: String,
    pub object_id: String,
    pub candid: String,
    pub assessment: String,
    pub detail: Value,
    pub evidence: BTreeSet<(String, Role)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Position,
    Cone,
    Measurement,
    Report,
    Trigger,
    Opposition,
}
