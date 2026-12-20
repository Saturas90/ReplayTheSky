use super::*;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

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

pub(super) fn previous(
    db: &Connection,
    request: &Request,
) -> Result<Option<(Attempt, Option<Validator>)>> {
    let row = db
        .query_row(
            "SELECT data,sha256 FROM gcn_attempts WHERE scope=? ORDER BY serial DESC LIMIT 1",
            [archive::request_url(request)],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some(row) = row else { return Ok(None) };
    let (attempt, validator): (Attempt, Option<Validator>) =
        serde_json::from_slice(&checked(row)?)?;
    if &attempt.request != request || validator.as_ref().is_some_and(|v| !v.valid()) {
        return Err(StoreError::Unavailable);
    }
    Ok(Some((attempt, validator)))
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
        let row = serde_json::to_vec(&(&attempt, validator))?;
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
