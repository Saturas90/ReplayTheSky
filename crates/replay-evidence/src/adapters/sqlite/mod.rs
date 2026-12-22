//! One application profile per local store. The database and blobs directory
//! are private operational data. No provider identifier is ever a path.
mod events;
pub use events::{EventView, Visit};
pub mod evidence;
mod facts;
mod files;
mod gcn;
pub mod recovery;
mod schema;
mod sync;
pub use sync::{Assessed, Fink, LookupPin};
#[cfg(test)]
mod tests;

use super::circulars::{self, Circulars, ImportResult};
use crate::app::*;
use crate::core::{Delivery, Request, Snapshot, UtcTime, time::Tai};
use chrono::{Datelike, SecondsFormat};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

impl From<rusqlite::Error> for StoreError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Database
    }
}

impl From<std::io::Error> for StoreError {
    fn from(_: std::io::Error) -> Self {
        Self::Filesystem
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(_: serde_json::Error) -> Self {
        Self::InvalidRecord
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

// Fixed width and UTC make the SQL comparison inclusive even at nanoseconds.
fn timestamp(time: UtcTime) -> Result<String> {
    if !(0..=9999).contains(&time.year()) {
        return Err(StoreError::InvalidRecord);
    }
    Ok(time.to_rfc3339_opts(SecondsFormat::Nanos, true))
}

fn nonce(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?)
}

fn head(db: &Connection) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT revision FROM publication WHERE singleton=1",
            [],
            |row| row.get(0),
        )
        .optional()?)
}

struct Capture {
    operation: String,
    request: String,
    received_at: String,
    hash: String,
    state: String,
    document: Option<DocumentVersion>,
}

impl Capture {
    fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            operation: row.get(0)?,
            request: row.get(1)?,
            received_at: row.get(2)?,
            hash: row.get(3)?,
            state: row.get(4)?,
            document: None,
        })
    }

    fn member(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let mut capture = Self::row(row)?;
        if let Some(number) = row.get(5)? {
            let instant = |i: usize| -> rusqlite::Result<Option<UtcTime>> {
                row.get::<_, Option<String>>(i)?
                    .map(|s| {
                        s.parse().map_err(|e| {
                            rusqlite::Error::FromSqlConversionFailure(
                                i,
                                rusqlite::types::Type::Text,
                                Box::new(e),
                            )
                        })
                    })
                    .transpose()
            };
            capture.document = Some(DocumentVersion {
                number,
                token: row.get(6)?,
                edited_at: instant(7)?,
                published_at: instant(8)?,
                payload_sha256: row.get(9)?,
                has_alternatives: row.get(10)?,
            });
        }
        Ok(capture)
    }

    fn load(self, dir: &Path) -> Result<Input> {
        Ok(Input {
            bytes: files::read(dir, &self.hash)?,
            operation: self.operation,
            received_at: self
                .received_at
                .parse()
                .map_err(|_| StoreError::InvalidRecord)?,
            request: serde_json::from_str(&self.request)?,
            sha256: self.hash,
            document: self.document,
        })
    }
}

/// A non-null base is always pinned, even when a later import arrives with an
/// earlier receipt time. Pending work participates only in a new evaluation.
fn select(
    db: &Connection,
    base: Option<&str>,
    cutoff: Option<String>,
    include_ready: bool,
) -> Result<Vec<Capture>> {
    if let Some(handle) = base
        && !db
            .prepare("SELECT 1 FROM revisions WHERE handle=?")?
            .exists([handle])?
    {
        return Err(StoreError::UnknownRevision);
    }
    let mut statement = db.prepare(
        "SELECT r.operation, request, r.received_at, sha256, state, d.external_id,
             CASE WHEN v.identity_kind='token' THEN v.identity END,
             v.edited_at, v.published_at, v.payload_sha256,
             min(v.payload_sha256) OVER scoped <> max(v.payload_sha256) OVER scoped
         FROM receipts r LEFT JOIN deliveries l ON r.operation=l.operation
         LEFT JOIN versions v ON l.version=v.version
         LEFT JOIN documents d ON v.document=d.document
         WHERE (?1 IS NULL OR r.received_at<=?1)
           AND ((?2 AND state='ready') OR EXISTS (
             SELECT 1 FROM members m WHERE m.revision=?3 AND m.operation=r.operation))
         WINDOW scoped AS (PARTITION BY v.document,v.identity_kind,v.identity)
         ORDER BY r.received_at, request, sha256, r.operation",
    )?;
    Ok(statement
        .query_map(params![cutoff, include_ready, base], Capture::member)?
        .collect::<rusqlite::Result<_>>()?)
}

pub struct SqliteStore<P> {
    db: Connection,
    dir: PathBuf,
    pipeline: P,
}

impl<P: Pipeline> SqliteStore<P> {
    pub fn open(root: impl AsRef<Path>, pipeline: P) -> Result<Self> {
        Self::open_profile(root.as_ref(), pipeline, &P::PROFILE)
    }

    fn open_profile(root: &Path, pipeline: P, profile: &Profile) -> Result<Self> {
        fs::create_dir_all(root)?;
        let db = schema::open(&root.join("evidence.sqlite3"), profile, schema::CURRENT)?;
        if profile.rule == Circulars::PROFILE.rule {
            gcn::check_profile(&db, profile)?;
        }
        let dir = root.join("blobs");
        fs::create_dir_all(&dir)?;
        if !fs::symlink_metadata(&dir)?.is_dir() {
            return Err(StoreError::Filesystem);
        }
        Ok(Self { db, dir, pipeline })
    }

    fn check_input_size(&self, rows: &[Capture], verify: bool) -> Result<()> {
        let mut remaining = P::MAX_INPUT_BYTES;
        for row in rows {
            let size = if verify {
                files::read(&self.dir, &row.hash)?.len()
            } else {
                files::size(&self.dir, &row.hash)?
            };
            remaining = remaining
                .checked_sub(size)
                .ok_or(StoreError::EvaluationTooLarge)?;
        }
        Ok(())
    }

    fn load_inputs(&self, rows: Vec<Capture>) -> Result<Vec<Input>> {
        if rows.len() > P::MAX_RECEIPTS {
            return Err(StoreError::EvaluationTooLarge);
        }
        // Check the whole selected membership before retaining any payload.
        // Shared blobs count once per row. Still verify the actual contents
        // and lengths below, outside the database transaction.
        if P::MAX_INPUT_BYTES != usize::MAX
            && let Err(error) = self.check_input_size(&rows, false)
        {
            if error != StoreError::EvaluationTooLarge || !rows.iter().any(|r| r.state == "ready") {
                return Err(error);
            }
            // Resume can permanently reject ready work. Confirm the excess
            // with verified bytes, one file at a time. A damaged file may
            // have grown since capture. Pinned reads keep the cheap size cap.
            self.check_input_size(&rows, true)?;
        }
        let mut remaining = P::MAX_INPUT_BYTES;
        rows.into_iter()
            .map(|row| {
                let input = row.load(&self.dir)?;
                remaining = remaining
                    .checked_sub(input.bytes.len())
                    .ok_or(StoreError::EvaluationTooLarge)?;
                Ok(input)
            })
            .collect()
    }

    fn extract_pending(&mut self) -> Result<()> {
        let pending = self
            .db
            .prepare(
                "SELECT operation, request, received_at, sha256, state FROM receipts
             WHERE state IN ('staging','captured') ORDER BY received_at, operation",
            )?
            .query_map([], Capture::row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for capture in pending {
            let staging = capture.state == "staging";
            let input = match capture.load(&self.dir) {
                // A crash before publishing a file may leave just the intent.
                // Keep it for a retry of the same capture. It is not evidence.
                Err(StoreError::Unavailable) if staging => continue,
                other => other?,
            };
            // A GCN repair may restore a staged file after its entire
            // extraction already committed. The verified digest and original
            // operation still own the facts. Do not insert them twice.
            // Public capture can already have advanced staging to captured.
            if self.db.execute(
                    "UPDATE receipts SET state='ready' WHERE operation=?1 AND state IN ('staging','captured')
                 AND EXISTS(SELECT 1 FROM deliveries WHERE operation=?1)",
                    [&input.operation],
                )? == 1
            {
                continue;
            }
            let decoded = self.pipeline.extract(&input.delivery());
            let mut tx = self
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let changed = tx.execute(
                "UPDATE receipts SET state='ready' WHERE operation=? AND state IN ('staging','captured')",
                [&input.operation],
            )?;
            if changed == 1 {
                let rejection = match decoded {
                    Ok(facts) => {
                        // A permanent record error may be detected after writing
                        // earlier facts. Discard that entire extraction, retaining
                        // only the bounded reason. Database faults remain retryable.
                        let point = tx.savepoint()?;
                        match facts::save(&point, &input, facts) {
                            Ok(()) => {
                                point.commit()?;
                                None
                            }
                            Err(StoreError::InvalidRecord) => {
                                point.finish()?;
                                Some(Rejection::InvalidEvidence)
                            }
                            Err(other) => return Err(other),
                        }
                    }
                    Err(reason) => Some(reason),
                };
                if let Some(reason) = rejection {
                    tx.execute(
                        "UPDATE receipts SET state='rejected',rejection=? WHERE operation=?",
                        params![format!("{reason:?}"), input.operation],
                    )?;
                }
                #[cfg(test)]
                tests::checkpoint("during-extraction");
            }
            tx.commit()?;
        }
        Ok(())
    }

    fn publish(
        &mut self,
        base: Option<&str>,
        inputs: &[Input],
        ready_count: usize,
        cutoff: UtcTime,
        run: &Run,
    ) -> Result<Option<String>> {
        let evaluation = run.evaluation.to_string();
        // Evaluation can take time outside the writer transaction. Verify the
        // exact files again before switching away from a known complete view.
        let mut verified = std::collections::BTreeSet::new();
        for input in inputs {
            if verified.insert(&input.sha256) {
                files::read(&self.dir, &input.sha256)?;
            }
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if head(&tx)?.as_deref() != base {
            return Ok(None);
        }
        let handle = nonce(&tx)?;
        tx.execute(
            "INSERT INTO revisions(handle,base,cutoff,evaluation) VALUES(?,?,?,?)",
            params![handle, base, timestamp(cutoff)?, evaluation],
        )?;
        for input in inputs {
            tx.execute(
                "INSERT INTO members VALUES(?,?)",
                params![handle, input.operation],
            )?;
        }
        facts::edges(&tx, &handle, &run.candidates)?;
        let completed = tx.execute(
            "UPDATE receipts SET state='published' WHERE state='ready'
            AND operation IN (SELECT operation FROM members WHERE revision=?)",
            [&handle],
        )?;
        // A concurrent rejection can shrink ready work without moving the head.
        // Roll back stale membership just as for a concurrent publication.
        if completed != ready_count {
            return Ok(None);
        }
        #[cfg(test)]
        tests::checkpoint("before-switch");
        tx.execute(
            "INSERT INTO publication VALUES(1,?)
            ON CONFLICT(singleton) DO UPDATE SET revision=excluded.revision",
            [&handle],
        )?;
        tx.commit()?;
        Ok(Some(handle))
    }
}

impl<P: Pipeline> Repository for SqliteStore<P> {
    fn capture(
        &mut self,
        operation: &str,
        delivery: &Delivery<'_>,
        rights: Retention,
    ) -> Result<()> {
        if operation.is_empty()
            || operation.len() > 256
            || !operation
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.:".contains(&c))
        {
            return Err(StoreError::InvalidOperation);
        }
        let provider = match delivery.request {
            Request::Circular(_) => "GCN",
            Request::Cone(_) | Request::History(_) => "Fink",
        };
        let request = serde_json::to_string(&delivery.request)?;
        let received = timestamp(delivery.received_at)?;
        let hash = digest(delivery.bytes);
        let rejection = if delivery.bytes.len() > MAX_DATA_BYTES {
            Some(Rejection::TooLarge)
        } else if delivery.bytes.is_empty() {
            Some(Rejection::Empty)
        } else if rights == Retention::ReferenceOnly {
            self.pipeline.extract(delivery).err()
        } else {
            None
        };
        let (retention, state) = if rejection.is_some() {
            ("reference", "rejected")
        } else if rights == Retention::ReferenceOnly {
            ("reference", "restricted")
        } else {
            ("local", "staging")
        };

        // Durably remember the exact intended operation before filesystem I/O.
        // No available reference is committed until the file verifies.
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO receipts VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(operation) DO NOTHING",
            params![
                operation,
                provider,
                request,
                received,
                hash,
                retention,
                state,
                rejection.map(|code| format!("{code:?}"))
            ],
        )?;
        let existing: String = tx
            .query_row(
                "SELECT state FROM receipts WHERE operation=? AND request=? AND received_at=?
                AND sha256=? AND retention=?",
                params![operation, request, received, hash, retention],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StoreError::InvalidOperation)?;
        tx.commit()?;
        if existing == "staging" {
            files::publish(&self.dir, &hash, &nonce(&self.db)?, delivery.bytes)?;
            #[cfg(test)]
            tests::checkpoint("after-file");
            self.db.execute(
                "UPDATE receipts SET state='captured' WHERE operation=? AND state='staging'",
                [operation],
            )?;
            #[cfg(test)]
            tests::checkpoint("after-capture");
        }
        Ok(())
    }

    fn status(&self, operation: &str) -> Result<Status> {
        let (state, reason, hash): (String, Option<String>, String) = self
            .db
            .query_row(
                "SELECT state,rejection,sha256 FROM receipts WHERE operation=?",
                [operation],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or(StoreError::InvalidOperation)?;
        match state.as_str() {
            "restricted" => Ok(Status::Restricted),
            "rejected" => Ok(Status::Rejected(reason.ok_or(StoreError::InvalidRecord)?)),
            _ if files::read(&self.dir, &hash).is_err() => Ok(Status::Unavailable),
            "published" => Ok(Status::Published),
            "staging" | "captured" | "ready" => Ok(Status::Pending),
            _ => Err(StoreError::InvalidRecord),
        }
    }

    fn resume(&mut self) -> Result<Option<String>> {
        self.extract_pending()?;
        loop {
            let tx = self.db.transaction()?;
            let base = head(&tx)?;
            let captures = select(&tx, base.as_deref(), None, true)?;
            tx.commit()?;
            let ready: Vec<_> = captures
                .iter()
                .filter(|row| row.state == "ready")
                .map(|row| row.operation.clone())
                .collect();
            let batch = self.load_inputs(captures).and_then(|inputs| {
                if ready.is_empty() {
                    return Ok(None);
                }
                let cutoff = inputs.last().ok_or(StoreError::InvalidRecord)?.received_at;
                let run = self.pipeline.evaluate(&inputs, cutoff)?;
                Ok(Some((inputs, cutoff, run)))
            });
            let (inputs, cutoff, run) = match batch {
                Ok(None) => return Ok(base),
                Ok(Some(batch)) => batch,
                Err(StoreError::EvaluationTooLarge) if !ready.is_empty() => {
                    // This is a joint limit. Reject the attempted batch atomically
                    // instead of choosing a partial scientific result by input order.
                    // Never affect the old membership or work added during evaluation.
                    let tx = self
                        .db
                        .transaction_with_behavior(TransactionBehavior::Immediate)?;
                    if head(&tx)? != base {
                        continue;
                    }
                    for operation in ready {
                        tx.execute(
                            "UPDATE receipts SET state='rejected', rejection='EvaluationTooLarge'
                             WHERE operation=? AND state='ready'",
                            [operation],
                        )?;
                    }
                    tx.commit()?;
                    return Ok(base);
                }
                Err(error) => return Err(error),
            };
            if let Some(revision) =
                self.publish(base.as_deref(), &inputs, ready.len(), cutoff, &run)?
            {
                return Ok(Some(revision));
            }
            // Another writer advanced the pointer during evaluation. Recompute
            // against its membership instead of replacing its changes.
        }
    }

    fn latest(&self) -> Result<Option<String>> {
        head(&self.db)
    }

    fn read(&self, revision: &str, cutoff: UtcTime) -> Result<Vec<Input>> {
        let tx = self.db.unchecked_transaction()?;
        let rows = select(&tx, Some(revision), Some(timestamp(cutoff)?), false)?;
        tx.commit()?;
        self.load_inputs(rows)
    }

    fn published_run(&self, revision: &str) -> Result<Value> {
        let (cutoff, run): (String, String) = self
            .db
            .query_row(
                "SELECT cutoff,evaluation FROM revisions WHERE handle=?",
                [revision],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or(StoreError::UnknownRevision)?;
        self.read(
            revision,
            cutoff.parse().map_err(|_| StoreError::InvalidRecord)?,
        )?;
        Ok(serde_json::from_str(&run)?)
    }
}

impl SqliteStore<Frozen> {
    pub fn snapshot(&self, revision: &str, cutoff: UtcTime) -> Result<Snapshot> {
        let inputs = self.read(revision, cutoff)?;
        super::frozen::replay(&inputs, cutoff)
    }
}

impl SqliteStore<Circulars> {
    /// Scripted workspace receipts, including local uploads, must never
    /// reopen under the ordinary received profile, or vice versa.
    pub fn open_synthetic(root: impl AsRef<Path>) -> Result<Self> {
        let profile = gcn::receipt_profile(crate::app::gcn::Mode::Synthetic);
        Self::open_profile(root.as_ref(), Circulars, &profile)
    }

    /// One actual receipt per invocation. Pass None for a local file or
    /// the exact requested decimal ID for a selected Circular response.
    pub fn import_circular(
        &mut self,
        received_at: UtcTime,
        bytes: &[u8],
        requested: Option<&str>,
    ) -> Result<ImportResult> {
        if requested.is_some_and(|id| id.len() > circulars::MAX_ID || !super::digits(id)) {
            return Err(StoreError::InvalidOperation);
        }
        let receipt = nonce(&self.db)?;
        let delivery = Delivery {
            received_at,
            request: Request::Circular(requested.unwrap_or(circulars::LOCAL_FILE).to_owned()),
            bytes,
        };
        self.capture(&receipt, &delivery, Retention::Local)?;
        let revision = self.resume()?;
        let status = self.status(&receipt)?;
        let number = if status == Status::Published {
            Some(self.db.query_row(
                "SELECT external_id FROM deliveries JOIN documents USING(document) WHERE operation=?",
                [&receipt], |row| row.get(0),
            )?)
        } else {
            None
        };
        let revision = revision.filter(|_| status == Status::Published);
        Ok(ImportResult {
            receipt,
            status,
            number,
            revision,
        })
    }

    // Raw receipts and historical runs remain readable outside the table.
    // Only a supported UTC prefix can underpin a strict interpretation.
    fn received_inputs(&self, revision: &str, cutoff: UtcTime) -> Result<Vec<Input>> {
        let bound = Tai::from_utc(cutoff).ok_or(StoreError::InvalidRecord)?;
        let inputs = self.read(revision, cutoff)?;
        if inputs
            .iter()
            .any(|i| Tai::from_utc(i.received_at).is_none_or(|t| t > bound))
        {
            return Err(StoreError::Unavailable);
        }
        Ok(inputs)
    }

    pub fn cases(&self, revision: &str, cutoff: UtcTime) -> Result<crate::core::reports::Cases> {
        circulars::replay(&self.received_inputs(revision, cutoff)?, cutoff)
    }

    /// Retrospective interpretation of the same pinned prefix. The published
    /// report-only run and its stored extractor profile remain unchanged.
    pub fn reconciled_cases(
        &self,
        revision: &str,
        cutoff: UtcTime,
    ) -> Result<circulars::Reconciled> {
        circulars::reconcile(&self.received_inputs(revision, cutoff)?, cutoff)
    }
}
