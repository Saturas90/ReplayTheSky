use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct Representation {
    pub state: PageState,
    pub synthetic: Option<Synthetic>,
    pub validator: Option<Validator>,
    pub revalidated_from: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Capture {
    pub requested_at: UtcTime,
    pub page: u32,
    pub sha256: Option<String>,
    pub reply: std::result::Result<Representation, Failure>,
}

#[derive(Serialize)]
struct Publication<Time = String> {
    serial: i64,
    complete: bool,
    outcome: String,
    witnesses: String,
    last_success: Option<Time>,
    assessment_limited: bool,
}

// A refresh's initial row is sealed and published while its IDs can
// still be borrowed. Detached receipts own theirs across run updates.
pub(super) struct Stored<Id = String> {
    pub position: i64,
    pub handle: Id,
    pub refresh: Id,
    pub parent: Option<String>,
    pub revision: Id,
    pub report: Id,
    scope: String,
    pub received_at: String,
    pub query: Option<String>,
    pub retry_at: Option<String>,
    pub capture: Option<String>,
    seal: String,
    publication: Option<Publication>,
}

fn instant(text: &str) -> Result<UtcTime> {
    text.parse().map_err(|_| StoreError::InvalidRecord)
}

fn publication_seal(
    event: &str,
    state: &Publication<impl Serialize>,
    index: &str,
) -> Result<String> {
    Ok(digest(&serde_json::to_vec(&(event, state, index))?))
}

fn indexed(run: &Run) -> Result<&[Measurement]> {
    if run
        .attempts
        .last()
        .is_some_and(|a| !matches!(a.outcome, Outcome::Failed(_)))
    {
        return Ok(&run
            .pages
            .last()
            .ok_or(StoreError::InvalidRecord)?
            .detections);
    }
    Ok(&[])
}

impl Stored {
    pub fn at(&self) -> Result<UtcTime> {
        // The reply may have crossed table expiry after a valid request.
        // Preserve the receipt, but never publish it as strict evidence.
        let at = instant(&self.received_at)?;
        Tai::from_utc(at).ok_or(StoreError::Unavailable)?;
        Ok(at)
    }

    pub fn retry(&self) -> Result<Option<UtcTime>> {
        self.retry_at.as_deref().map(instant).transpose()
    }

    pub fn data(&self) -> Result<Capture> {
        Ok(serde_json::from_str(
            self.capture.as_deref().ok_or(StoreError::InvalidRecord)?,
        )?)
    }

    pub fn published(&self) -> bool {
        self.publication.is_some()
    }

    pub fn assessment_limited(&self) -> bool {
        self.publication
            .as_ref()
            .is_some_and(|p| p.assessment_limited)
    }

    pub fn outcome(&self) -> Result<Option<Outcome>> {
        match &self.publication {
            Some(p) => Ok(serde_json::from_str(&p.outcome)?),
            None => Ok(None),
        }
    }

    pub fn serial(&self) -> Option<i64> {
        self.publication.as_ref().map(|p| p.serial)
    }

    pub fn last_success(&self) -> Result<Option<UtcTime>> {
        self.publication
            .as_ref()
            .and_then(|p| p.last_success.as_deref())
            .map(instant)
            .transpose()
    }

    pub fn witnesses(&self) -> Result<Vec<Variant>> {
        let p = self.publication.as_ref().ok_or(StoreError::Unavailable)?;
        Ok(serde_json::from_str(&p.witnesses)?)
    }

    fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let publication = match row.get(12)? {
            Some(serial) => Some(Publication {
                serial,
                complete: row.get(13)?,
                outcome: row.get(14)?,
                witnesses: row.get(15)?,
                last_success: row.get(16)?,
                assessment_limited: row.get(19)?,
            }),
            None => None,
        };
        Ok(Self {
            position: row.get(0)?,
            handle: row.get(1)?,
            refresh: row.get(2)?,
            parent: row.get(3)?,
            received_at: row.get(4)?,
            query: row.get(5)?,
            retry_at: row.get(6)?,
            capture: row.get(7)?,
            seal: row.get(8)?,
            revision: row.get(9)?,
            report: row.get(10)?,
            scope: row.get(11)?,
            publication,
        })
    }

    pub fn require_query(&self, query: &Lookup) -> Result<()> {
        if self.query.as_deref() != Some(&serde_json::to_string(query)?) {
            return Err(StoreError::Unavailable);
        }
        Ok(())
    }

    pub fn check(&self, run: &Run, plan: &Plan) -> Result<()> {
        let current = run.evaluate(plan)?;
        let p = self.publication.as_ref().ok_or(StoreError::Unavailable)?;
        if p.complete != (run.progress(&current) == Progress::Complete)
            || self.outcome()? != run.attempts.last().map(|a| a.outcome)
        {
            return Err(StoreError::Unavailable);
        }
        Ok(())
    }
}

impl Fink {
    fn seal(&self, event: &Stored<impl Serialize>) -> Result<String> {
        Ok(digest(&serde_json::to_vec(&(
            event.position,
            &event.revision,
            &event.report,
            &event.scope,
            &self.mode,
            &event.handle,
            &event.refresh,
            &event.parent,
            &event.received_at,
            &event.query,
            &event.retry_at,
            &event.capture,
        ))?))
    }

    pub(super) fn load(&self, handle: &str) -> Result<Stored> {
        let event = self.evidence(handle, true)?;
        if event.scope != serde_json::to_string(&self.plan.scope)? {
            return Err(StoreError::Unavailable);
        }
        Ok(event)
    }

    // Only the conflict check can follow another source's private receipt.
    // Always check its original scope and the exact sealed row index.
    pub(super) fn evidence(&self, handle: &str, selected: bool) -> Result<Stored> {
        let (event, seal, index) = self.db.query_row(
            "SELECT position,e.handle,refresh,parent,received_at,query,retry_at,capture,e.seal,
                    e.revision,e.report,e.scope,p.serial,p.complete,p.outcome,p.witnesses,p.last_success,p.seal,
                    (SELECT json_group_array(json_array(row_number,object_id,candid) ORDER BY row_number)
                     FROM detections d WHERE d.handle=e.handle),p.assessment_limited
             FROM events e LEFT JOIN publications p USING(handle)
             WHERE e.handle=? AND synthetic=? AND (NOT ? OR (revision=? AND report=?))",
            params![
                handle, self.mode == Mode::Synthetic, selected, self.revision,
                self.plan.scope.report_sha256
            ],
            |row| Ok((Stored::row(row)?, row.get::<_, Option<String>>(17)?, row.get::<_, String>(18)?))
        ).optional()?.ok_or(if selected {
            StoreError::UnknownRevision
        } else {
            StoreError::Unavailable
        })?;
        if self.seal(&event)? != event.seal {
            return Err(StoreError::Unavailable);
        }
        if let Some(p) = &event.publication
            && seal.as_deref() != Some(&publication_seal(&event.seal, p, &index)?)
        {
            return Err(StoreError::Unavailable);
        }
        Ok(event)
    }

    fn insert<Id: Serialize + rusqlite::ToSql>(&self, mut event: Stored<Id>) -> Result<Stored<Id>> {
        // The workspace writer lock spans staging and publication.
        event.position = self.db.query_row(
            "SELECT COALESCE(MAX(position),0)+1 FROM events",
            [],
            |row| row.get(0),
        )?;
        event.seal = self.seal(&event)?;
        self.db.execute(
            "INSERT INTO events(position,handle,refresh,parent,revision,report,scope,synthetic,received_at,query,retry_at,capture,seal)
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)",
            params![
                event.position, event.handle, event.refresh, event.parent,
                event.revision, event.report, event.scope, self.mode == Mode::Synthetic,
                event.received_at, event.query, event.retry_at, event.capture, event.seal
            ],
        )?;
        Ok(event)
    }

    pub(super) fn begin(&self, at: UtcTime) -> Result<Run> {
        let refresh = nonce(&self.db)?;
        let blocked_until = self.cooldown(at)?;
        let run = Run {
            assessment_limited: false,
            previous_variants: vec![],
            refresh,
            started_at: at,
            blocked_until,
            attempts: vec![],
            pages: vec![],
            raw_bytes: 0,
        };
        let tx = self.db.unchecked_transaction()?;
        let event = self.insert(Stored {
            position: 0,
            revision: &self.revision,
            report: &self.plan.scope.report_sha256,
            scope: serde_json::to_string(&self.plan.scope)?,
            handle: &run.refresh,
            refresh: &run.refresh,
            parent: None,
            received_at: timestamp(at)?,
            query: None,
            retry_at: blocked_until.map(timestamp).transpose()?,
            capture: None,
            seal: String::new(),
            publication: None,
        })?;
        self.publish(&run, &event, false)?;
        tx.commit()?;
        Ok(run)
    }

    pub(super) fn capture(
        &self,
        run: &Run,
        query: &Lookup,
        at: UtcTime,
        retry_at: Option<UtcTime>,
        data: Capture,
    ) -> Result<Stored> {
        self.insert(Stored {
            position: 0,
            revision: self.revision.clone(),
            report: self.plan.scope.report_sha256.clone(),
            scope: serde_json::to_string(&self.plan.scope)?,
            handle: nonce(&self.db)?,
            refresh: run.refresh.clone(),
            parent: Some(run.handle().into()),
            received_at: timestamp(at)?,
            query: Some(serde_json::to_string(query)?),
            retry_at: retry_at.map(timestamp).transpose()?,
            capture: Some(serde_json::to_string(&data)?),
            seal: String::new(),
            publication: None,
        })
    }

    pub(super) fn publish(
        &self,
        run: &Run,
        event: &Stored<impl rusqlite::ToSql>,
        done: bool,
    ) -> Result<()> {
        let rows = indexed(run)?;
        let index = rows
            .iter()
            .map(|row| (row.row, &row.object_id, &row.candid))
            .collect::<Vec<_>>();
        let previous: Option<String>;
        let last_success = if done {
            Some(&event.received_at)
        } else {
            previous = self
                .db
                .query_row(
                    "SELECT received_at FROM events JOIN publications USING(handle)
                WHERE revision=? AND report=? AND synthetic=? AND complete AND received_at<=?
                ORDER BY received_at DESC LIMIT 1",
                    params![
                        self.revision,
                        self.plan.scope.report_sha256,
                        self.mode == Mode::Synthetic,
                        event.received_at
                    ],
                    |row| row.get(0),
                )
                .optional()?;
            previous.as_ref()
        };
        let state = Publication {
            serial: self.db.query_row(
                "SELECT COALESCE(MAX(serial),0)+1 FROM publications",
                [],
                |row| row.get(0),
            )?,
            complete: done,
            outcome: serde_json::to_string(&run.attempts.last().map(|a| a.outcome))?,
            witnesses: serde_json::to_string(&run.previous_variants)?,
            last_success,
            assessment_limited: run.assessment_limited,
        };
        let seal = publication_seal(&event.seal, &state, &serde_json::to_string(&index)?)?;
        self.db.execute(
            "INSERT INTO publications VALUES(?,?,?,?,?,?,?,?)",
            params![
                state.serial,
                event.handle,
                state.complete,
                state.outcome,
                state.witnesses,
                state.last_success,
                state.assessment_limited,
                seal
            ],
        )?;
        if !rows.is_empty() {
            let mut changed = std::collections::BTreeSet::new();
            let mut statement = self.db.prepare("INSERT INTO detections VALUES(?,?,?,?)")?;
            let mut variants = self.db.prepare(
                "INSERT INTO variants VALUES(?,?,?,?,?,?)
                 ON CONFLICT(synthetic,candid,science) DO UPDATE SET
                 received_at=excluded.received_at,handle=excluded.handle,row_number=excluded.row_number
                 WHERE excluded.received_at<variants.received_at",
            )?;
            for row in rows {
                statement.execute(params![
                    event.handle,
                    row.row as i64,
                    row.object_id.as_str(),
                    row.candid
                ])?;
                let science = digest(&serde_json::to_vec(&row.science())?);
                if variants.execute(params![
                    self.mode == Mode::Synthetic,
                    row.candid,
                    science,
                    event.received_at,
                    event.handle,
                    row.row as i64
                ])? > 0
                {
                    changed.insert(row.candid.as_str());
                }
            }
            for candid in changed {
                self.seal_variant_set(candid)?;
            }
        }
        self.db.execute(
            "INSERT INTO heads VALUES(?,?,?,?)
             ON CONFLICT(revision,report,synthetic) DO UPDATE SET handle=excluded.handle
             WHERE (SELECT received_at,position FROM events WHERE handle=heads.handle)<=(?,?)",
            params![
                self.revision,
                self.plan.scope.report_sha256,
                self.mode == Mode::Synthetic,
                event.handle,
                event.received_at,
                event.position
            ],
        )?;
        Ok(())
    }

    pub(super) fn cooldown(&self, now: UtcTime) -> Result<Option<UtcTime>> {
        let latest: Option<String> = self.db.query_row(
            "SELECT MAX(retry_at) FROM events
             WHERE synthetic=?1 AND parent IS NOT NULL AND received_at<=?2 AND retry_at>?2",
            params![self.mode == Mode::Synthetic, timestamp(now)?],
            |row| row.get(0),
        )?;
        latest.as_deref().map(instant).transpose()
    }

    pub(super) fn latest_handle(&self) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "SELECT handle FROM heads WHERE revision=? AND report=? AND synthetic=?",
                params![
                    self.revision,
                    self.plan.scope.report_sha256,
                    self.mode == Mode::Synthetic
                ],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub(super) fn journal(&self, head: &Stored, resume_at: Option<UtcTime>) -> Result<Vec<String>> {
        if let Some(at) = resume_at
            && self
                .db
                .prepare("SELECT 1 FROM events WHERE refresh=? AND received_at>?")?
                .exists(params![head.refresh, timestamp(at)?])?
        {
            return Err(StoreError::InvalidOperation);
        }
        Ok(self.db.prepare(
            "SELECT handle FROM events WHERE refresh=? AND (? OR position<=?) ORDER BY position",
        )?.query_map(params![head.refresh, resume_at.is_some(), head.position], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }
}
