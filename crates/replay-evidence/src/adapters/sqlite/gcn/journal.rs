use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};

#[derive(Serialize, Deserialize)]
pub(super) struct Journal {
    pub run: Run,
    pub tracked: VecDeque<String>,
    pub pending: VecDeque<CircularRequest>,
    pub waiting: Vec<(CircularRequest, String)>,
    pub captured: Option<Captured>,
    pub retry_at: Option<UtcTime>,
    pub last_success_at: Option<UtcTime>,
    pub boundary: Option<Boundary>,
    pub candidate: Option<Window>,
    pub last_complete: Option<Window>,
}

/// A durable intent precedes the first file publication. Recovery must
/// verify the exact bytes before using this operation and receipt time.
#[derive(Serialize, Deserialize)]
pub(super) struct Captured {
    pub handle: String,
    pub request: CircularRequest,
    pub requested_at: UtcTime,
    pub received_at: UtcTime,
    pub hash: String,
    pub revalidated_from: Option<String>,
    pub validator: Option<Validator>,
}

fn checked((data, hash): (Vec<u8>, String)) -> Result<Vec<u8>> {
    if digest(&data) != hash {
        return Err(StoreError::Unavailable);
    }
    Ok(data)
}

// Old attempts have two fields. Their mode was only in the mutable run
// summary, so they cannot authenticate a public receipt or a validator.
#[derive(Deserialize)]
struct StoredAttempt(Attempt, Option<Validator>, #[serde(default)] Option<Mode>);

// A GCN operation can own a receipt before extraction. A later repeat
// may reuse that receipt, but must never supply its request or clock.
fn recorded_capture(
    db: &Connection,
    handle: &str,
    job: &CircularRequest,
    received_at: UtcTime,
    hash: &str,
) -> Result<bool> {
    let receipt = db
        .query_row(
            "SELECT request, provider='GCN' AND retention='local' AND received_at=? AND sha256=?
         FROM receipts WHERE operation=?",
            params![timestamp(received_at)?, hash, handle],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
        )
        .optional()?;
    let Some((request, matches)) = receipt else {
        return Ok(false);
    };
    if !matches
        || !matches!(serde_json::from_str(&request)?, Evidence::Circular(id) if id == job.number())
    {
        return Err(StoreError::Unavailable);
    }
    Ok(true)
}

// Archive pages and rejected replies also have hashes. Only the checkpoint
// can own a local file before the corresponding receipt has been inserted.
pub(in crate::adapters::sqlite) fn recovery_intent(
    db: &Connection,
    profile: &Profile,
) -> Result<Option<(String, bool)>> {
    let Some(state) = profiled_journal(db, profile)? else {
        return Ok(None);
    };
    // Each run and its attempts commit together. The checkpoint witnesses
    // the current run independently. A capture before record() belongs to
    // neither list of attempts yet, even if its publication already exists.
    // The single writer inserts each run before its attempts, then updates
    // that same row in place. Its insertion order breaks clock ties without
    // relying on the serial whose order previous() will use on restart.
    let mut runs = db.prepare("SELECT id,data,revision FROM gcn_runs ORDER BY rowid")?;
    let mut attempts = db.prepare(
        "SELECT a.run,a.data,a.sha256,a.scope,a.receipt,r.sha256,a.serial FROM gcn_attempts a
         LEFT JOIN receipts r ON r.operation=a.receipt ORDER BY a.serial",
    )?;
    let mut rows = runs.query([])?;
    let mut entries = attempts.query([])?;
    let mut witnessed = false;
    let mut next_serial = 1_i64;
    let mut last = None;
    while let Some(row) = rows.next()? {
        let run: Run = serde_json::from_slice(&row.get::<_, Vec<u8>>(1)?)?;
        if run.id != row.get::<_, String>(0)?
            || run.revision != row.get::<_, Option<String>>(2)?
            || run.mode != state.run.mode
            || last.is_some_and(|at| run.started_at < at)
            || witnessed
        {
            return Err(StoreError::Unavailable);
        }
        if run.id == state.run.id {
            witnessed = serde_json::to_vec(&run)? == serde_json::to_vec(&state.run)?;
        }
        let mut previous = run.started_at;
        for expected in &run.attempts {
            let entry = entries.next()?.ok_or(StoreError::Unavailable)?;
            let StoredAttempt(attempt, validator, mode) =
                serde_json::from_slice(&checked((entry.get(1)?, entry.get(2)?))?)?;
            if entry.get::<_, i64>(6)? != next_serial
                || entry.get::<_, String>(0)? != run.id
                || mode.is_some_and(|mode| mode != run.mode)
                || serde_json::to_vec(&attempt)? != serde_json::to_vec(expected)?
                || entry.get::<_, String>(3)? != archive::request_url(&attempt.request)
                || validator.is_some_and(|v| !v.valid())
                || attempt.requested_at < previous
                || attempt.received_at < attempt.requested_at
            {
                return Err(StoreError::Unavailable);
            }
            next_serial += 1;
            previous = attempt.received_at;
            let receipt = match attempt.outcome {
                Outcome::Published { receipt, .. } => Some(receipt),
                Outcome::Pending { receipt } => receipt,
                _ => None,
            };
            if receipt != entry.get::<_, Option<String>>(4)?
                || (receipt.is_some() && attempt.sha256 != entry.get::<_, Option<String>>(5)?)
            {
                return Err(StoreError::Unavailable);
            }
            if receipt.as_deref() == Some(&attempt.handle) {
                let Request::Circular(job) = &attempt.request else {
                    return Err(StoreError::Unavailable);
                };
                let hash = attempt.sha256.as_deref().ok_or(StoreError::Unavailable)?;
                if !recorded_capture(db, &attempt.handle, job, attempt.received_at, hash)? {
                    return Err(StoreError::Unavailable);
                }
            }
        }
        last = Some(previous);
    }
    if !witnessed || entries.next()?.is_some() {
        return Err(StoreError::Unavailable);
    }
    let Some(capture) = state.captured else {
        return Ok(None);
    };
    if last.is_some_and(|at| capture.requested_at < at)
        || capture.received_at < capture.requested_at
    {
        return Err(StoreError::Unavailable);
    }
    let recorded = recorded_capture(
        db,
        &capture.handle,
        &capture.request,
        capture.received_at,
        &capture.hash,
    )?;
    // The first file publication always precedes the GCN receipt.
    Ok(Some((capture.hash, !recorded)))
}

/// Only the exact successful operation can authenticate this member. A later
/// validation of identical bytes is outside the pinned publication.
pub(in crate::adapters::sqlite) fn public_capture(
    db: &Connection,
    operation: &str,
    hash: &str,
    received_at: UtcTime,
    doc: &crate::app::DocumentVersion,
) -> Result<Option<(CircularRequest, UtcTime)>> {
    let matches = |job: &CircularRequest| {
        job.number() == doc.number
            && (job.version().is_none() || job.version() == doc.token.as_deref())
    };
    // The receipt column is an index, shared with later revalidations.
    // Find the owner by handle even if the index moved. Either the index
    // or an outcome can still witness a reference when the owner is lost.
    let mut statement = db.prepare(
        "WITH candidates AS (
            SELECT serial,data,sha256,scope,receipt IS ?1 AS bound,
                   CASE WHEN json_valid(CAST(data AS TEXT)) THEN CAST(data AS TEXT) END AS entry
            FROM gcn_attempts
         )
         SELECT data,sha256,scope,bound,json_extract(entry,'$[0].handle') IS ?1 AS owns
         FROM candidates WHERE owns OR bound
            OR json_extract(entry,'$[0].outcome.published.receipt') IS ?1
            OR json_extract(entry,'$[0].outcome.pending.receipt') IS ?1
         ORDER BY owns DESC,bound DESC,serial",
    )?;
    let mut rows = statement.query([operation])?;
    let mut conflicting_reference = false;
    let mut unverified_handles = BTreeSet::new();
    while let Some(row) = rows.next()? {
        let raw = checked((row.get(0)?, row.get(1)?))?;
        let StoredAttempt(attempt, _, mode) =
            serde_json::from_slice(&raw).map_err(|_| StoreError::Unavailable)?;
        let owner = attempt.handle == operation;
        if owner && mode != Some(Mode::Live) {
            return Ok(None);
        }
        let accepted = match &attempt.outcome {
            Outcome::Published {
                receipt,
                version,
                repeated,
                ..
            } => receipt == operation && *version == doc.token && *repeated != owner,
            Outcome::Pending {
                receipt: Some(receipt),
            } => receipt == operation,
            _ => false,
        };
        let consistent = row.get::<_, bool>(3)?
            && accepted
            && matches!(&attempt.request, Request::Circular(job) if matches(job))
            && row.get::<_, String>(2)? == archive::request_url(&attempt.request)
            && attempt.requested_at <= attempt.received_at
            && attempt.sha256.as_deref() == Some(hash);
        if !owner {
            // existing_capture only reuses another operation in live mode
            // after authenticating its owner. Even one such repeat or pending
            // repair contradicts a missing owner and intent. Older formats and
            // synthetic runs can reuse unproven bytes under distinct handles.
            conflicting_reference |= mode == Some(Mode::Live)
                || !consistent
                || attempt.received_at < received_at
                || !unverified_handles.insert(attempt.handle);
            continue;
        }
        if !consistent || attempt.received_at != received_at {
            return Err(StoreError::Unavailable);
        }
        let Request::Circular(request) = attempt.request else {
            return Err(StoreError::Unavailable);
        };
        return Ok(Some((request, attempt.requested_at)));
    }

    // Publication can commit immediately before the attempt is journalled.
    // The verified capture intent then still owns the same operation. No
    // other checkpoint, later request or visit can fill this gap.
    let intent = db
        .query_row(
            "SELECT data,sha256 FROM gcn_checkpoint WHERE singleton=1
         AND json_extract(CAST(data AS TEXT),'$.captured.handle')=?",
            [operation],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some(raw) = intent else {
        if conflicting_reference {
            return Err(StoreError::Unavailable);
        }
        return Ok(None);
    };
    let state: Journal =
        serde_json::from_slice(&checked(raw)?).map_err(|_| StoreError::Unavailable)?;
    if state.run.mode != Mode::Live {
        return Ok(None);
    }
    let capture = state.captured.ok_or(StoreError::Unavailable)?;
    if capture.handle != operation
        || capture.hash != hash
        || capture.received_at != received_at
        || capture.requested_at > received_at
        || !matches(&capture.request)
    {
        return Err(StoreError::Unavailable);
    }
    Ok(Some((capture.request, capture.requested_at)))
}

pub(super) fn previous(
    db: &Connection,
    request: &Request,
) -> Result<Option<(Attempt, Option<Validator>)>> {
    previous_for(db, archive::request_url(request), |stored| {
        stored == request
    })
}

pub(super) fn previous_circular(
    db: &Connection,
    job: &CircularRequest,
) -> Result<Option<(Attempt, Option<Validator>)>> {
    previous_for(
        db,
        archive::circular_url(job),
        |stored| matches!(stored, Request::Circular(document) if document == job),
    )
}

fn previous_for(
    db: &Connection,
    scope: String,
    matches_request: impl FnOnce(&Request) -> bool,
) -> Result<Option<(Attempt, Option<Validator>)>> {
    let row = db
        .query_row(
            "SELECT data,sha256 FROM gcn_attempts WHERE scope=? ORDER BY serial DESC LIMIT 1",
            [scope],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some(row) = row else { return Ok(None) };
    let StoredAttempt(attempt, validator, mode) = serde_json::from_slice(&checked(row)?)?;
    if !matches_request(&attempt.request) || validator.as_ref().is_some_and(|v| !v.valid()) {
        return Err(StoreError::Unavailable);
    }
    Ok(Some((attempt, mode.and(validator))))
}

impl Journal {
    pub fn new(run: Run) -> Self {
        Self {
            run,
            tracked: VecDeque::new(),
            pending: VecDeque::new(),
            waiting: Vec::new(),
            captured: None,
            retry_at: None,
            last_success_at: None,
            boundary: None,
            candidate: None,
            last_complete: None,
        }
    }

    pub fn load(db: &Connection) -> Result<Option<Self>> {
        // A separate writer can commit the very first run while this reader
        // distinguishes a fresh store from a missing checkpoint.
        let snapshot = db.unchecked_transaction()?;
        let row = snapshot
            .query_row(
                "SELECT data,sha256 FROM gcn_checkpoint WHERE singleton=1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if row.is_none() && snapshot.prepare("SELECT 1 FROM gcn_runs")?.exists([])? {
            return Err(StoreError::Unavailable);
        }
        snapshot.commit()?;
        row.map(|row| Ok(serde_json::from_slice(&checked(row)?)?))
            .transpose()
    }

    fn save(&self, db: &Connection) -> Result<()> {
        let state = serde_json::to_vec(self)?;
        db.execute(
            "INSERT INTO gcn_runs VALUES(?,?,?) ON CONFLICT(id) DO UPDATE
             SET data=excluded.data, revision=excluded.revision",
            params![
                self.run.id,
                serde_json::to_vec(&self.run)?,
                self.run.revision
            ],
        )?;
        db.execute(
            "INSERT INTO gcn_checkpoint VALUES(1,?,?) ON CONFLICT(singleton) DO UPDATE
             SET data=excluded.data, sha256=excluded.sha256",
            params![state, digest(&state)],
        )?;
        Ok(())
    }

    pub fn checkpoint(&self, db: &Connection) -> Result<()> {
        let tx = db.unchecked_transaction()?;
        self.save(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub fn record(
        &mut self,
        db: &Connection,
        attempt: Attempt,
        validator: Option<Validator>,
    ) -> Result<()> {
        self.retry_at = attempt.retry_at;
        if let Some(limit) = attempt.stop() {
            self.run.progress = Progress::Stopped;
            self.run.limit = Some(limit);
        }
        let receipt = match &attempt.outcome {
            Outcome::Published { receipt, .. } => Some(receipt.as_str()),
            Outcome::Pending { receipt } => receipt.as_deref(),
            _ => None,
        };
        let row = serde_json::to_vec(&(&attempt, validator, self.run.mode))?;
        let tx = db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO gcn_attempts(run,scope,data,sha256,receipt) VALUES(?,?,?,?,?)",
            params![
                self.run.id,
                archive::request_url(&attempt.request),
                row,
                digest(&row),
                receipt
            ],
        )?;
        self.run.attempts.push(attempt);
        self.save(&tx)?;
        tx.commit()?;
        #[cfg(test)]
        if self
            .run
            .attempts
            .last()
            .is_some_and(|a| matches!(a.outcome, Outcome::Published { .. }))
        {
            super::super::tests::checkpoint("gcn-after-published");
        }
        Ok(())
    }

    pub fn snapshot(self) -> Snapshot {
        Snapshot {
            run: self.run,
            retry_at: self.retry_at,
            last_success_at: self.last_success_at,
            boundary: self.boundary,
            last_complete: self.last_complete,
            tracked_count: self.tracked.len(),
            pending_count: self.pending.len(),
            gap_count: self
                .pending
                .iter()
                .filter(|r| r.version().is_some())
                .count(),
            pending: self.pending.into_iter().take(BATCH * 2).collect(),
        }
    }
}
