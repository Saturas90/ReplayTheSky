//! The supplemental journal has its own checked schema. It holds no mutable
//! pointer in the Circular store. A source publication stays immutable.
mod assessment;
mod event;
pub use assessment::{Assessed, LookupPin};
mod receipts;
mod witnesses;

use super::{Circulars, SqliteStore, digest, files, nonce, schema, timestamp};
use crate::adapters::{circulars::Reconciled, fink};
use crate::app::{Profile, Result, StoreError, sync::*};
use crate::core::{
    UtcTime,
    lookup::{Lookup, Measurement, ObjectId, Page, PageState, Plan, Synthetic},
    time::Tai,
};
use event::Stored;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::PathBuf;
use std::time::Duration;

pub(super) const MIGRATIONS: [&str; 1] = [include_str!("001-fink.sql")];
pub(super) const PROFILE: Profile = Profile {
    extractor: "fink-ztf-rest-1",
    rule: "point-1",
    parameters: r#"{"provider":"Fink","namespace":"ZTF","representation":"v1-json-1"}"#,
    mode: "selected-report-received-1",
};

/// One eligible report in the supplied publication. The immutable request
/// plan is safe to use after releasing the workspace's Circular store lock.
pub struct Fink {
    db: Connection,
    dir: PathBuf,
    lock_path: PathBuf,
    revision: String,
    mode: Mode,
    plan: Plan,
}

impl SqliteStore<Circulars> {
    pub fn fink(&self, revision: &str, report_sha256: &str, mode: Mode) -> Result<Fink> {
        self.open_fink(revision, report_sha256, mode, schema::open_with, None)
            .map(|(journal, _)| journal)
    }

    /// Resolve a saved view without opening a writable database. Only an
    /// explicit request for the most recent receipt omits the handle.
    pub fn saved_fink(
        &self,
        revision: &str,
        report_sha256: &str,
        mode: Mode,
        handle: Option<&str>,
    ) -> Result<Snapshot> {
        let (journal, _) = self.open_fink(revision, report_sha256, mode, schema::existing, None)?;
        match handle {
            Some(id) => journal.read(id),
            None => journal.latest()?.ok_or(StoreError::UnknownRevision),
        }
    }

    fn open_fink(
        &self,
        revision: &str,
        report_sha256: &str,
        mode: Mode,
        open: fn(&std::path::Path, &Profile, &[&str]) -> Result<Connection>,
        visible: Option<(&str, UtcTime)>,
    ) -> Result<(Fink, Reconciled)> {
        let cutoff: String = self
            .db
            .query_row(
                "SELECT cutoff FROM revisions WHERE handle=?",
                [revision],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StoreError::UnknownRevision)?;
        let root = self.dir.parent().ok_or(StoreError::Filesystem)?;
        let connect = || open(&root.join("fink.sqlite3"), &PROFILE, &MIGRATIONS);
        // Check publication metadata before any report bytes, query plan
        // or sealed lookup content. Verification still follows this gate.
        let eligible = if let Some((handle, at)) = visible {
            let bound = timestamp(at)?;
            if cutoff > bound {
                return Err(StoreError::UnknownRevision);
            }
            let db = connect()?;
            if !db
                .prepare(
                    "SELECT 1 FROM events JOIN publications USING(handle)
                 WHERE handle=? AND revision=? AND report=? AND synthetic=? AND received_at<=?",
                )?
                .exists(params![
                    handle,
                    revision,
                    report_sha256,
                    mode == Mode::Synthetic,
                    bound
                ])?
            {
                return Err(StoreError::UnknownRevision);
            }
            Some(db)
        } else {
            None
        };
        // A plan belongs to a complete source publication. A shortened
        // receipt prefix could silently reactivate a superseded position.
        Tai::from_utc(cutoff.parse().map_err(|_| StoreError::InvalidRecord)?)
            .ok_or(StoreError::InvalidRecord)?;
        let view = self
            .complete_events(revision, &Default::default())?
            .assessed
            .view;
        let plan = fink::plan(&view, report_sha256)?;
        if plan.seeds.is_empty() {
            return Err(StoreError::InvalidOperation);
        }
        let db = match eligible {
            Some(db) => db,
            None => connect()?,
        };
        Ok((
            Fink {
                db,
                dir: self.dir.clone(),
                lock_path: root.join("fink.lock"),
                revision: revision.into(),
                mode,
                plan,
            },
            view,
        ))
    }
}

// Validate the link to the report database as well as the sealed capture
// and publication index for every saved handle. A failed/restricted reply
// can have a digest without retaining any bytes. An unpublished page can
// already own its file.
pub(super) fn recovery_blobs(
    store: &SqliteStore<Circulars>,
    db: &Connection,
    mut retain: impl FnMut(String) -> Result<()>,
) -> Result<()> {
    if db.prepare(
        "WITH ranked AS (
            SELECT revision,report,synthetic,handle,
                row_number() OVER (PARTITION BY revision,report,synthetic
                                   ORDER BY received_at DESC,position DESC) AS rank
            FROM events JOIN publications USING(handle)
         ), expected AS (SELECT revision,report,synthetic,handle FROM ranked WHERE rank=1)
         SELECT 1 WHERE EXISTS(SELECT * FROM expected EXCEPT SELECT * FROM heads)
                      OR EXISTS(SELECT * FROM heads EXCEPT SELECT * FROM expected)
                      OR EXISTS(SELECT 1 FROM events e WHERE NOT EXISTS(
                          SELECT 1 FROM publications p WHERE p.handle=coalesce(e.parent,e.handle)))",
    )?.exists([])? {
        return Err(StoreError::Unavailable);
    }
    let mut keys = db.prepare(
        "SELECT synthetic,candid FROM detections JOIN events USING(handle)
         UNION SELECT synthetic,candid FROM variants
         UNION SELECT synthetic,candid FROM variant_sets",
    )?;
    let mut keys = keys.query([])?;
    while let Some(row) = keys.next()? {
        Fink::check_variant_set(db, row.get(0)?, &row.get::<_, String>(1)?)?;
    }
    let mut scopes = db.prepare("SELECT DISTINCT revision,report,synthetic FROM events")?;
    let mut handles =
        db.prepare("SELECT handle FROM events WHERE revision=? AND report=? AND synthetic=?")?;
    let mut rows = scopes.query([])?;
    while let Some(scope) = rows.next()? {
        let pin: String = scope.get(0)?;
        let report: String = scope.get(1)?;
        let synthetic: bool = scope.get(2)?;
        let mode = if synthetic {
            Mode::Synthetic
        } else {
            Mode::Live
        };
        let (journal, _) = store.open_fink(&pin, &report, mode, schema::existing, None)?;
        let mut events = handles.query(params![pin, report, synthetic])?;
        while let Some(row) = events.next()? {
            let event = journal.load(&row.get::<_, String>(0)?)?;
            if event.capture.is_some() {
                let capture = event.data()?;
                if capture.reply.is_ok() {
                    retain(capture.sha256.ok_or(StoreError::InvalidRecord)?)?;
                }
            }
        }
    }
    Ok(())
}

impl Fink {
    fn action_time(source: &impl Transport, earliest: UtcTime) -> Result<UtcTime> {
        let at = source.now();
        if at < earliest || Tai::from_utc(at).is_none() {
            return Err(StoreError::InvalidOperation);
        }
        Ok(at)
    }

    /// Each explicit refresh gets a new identity, including an empty reply.
    pub fn refresh(&mut self, source: &mut impl Transport) -> Result<Snapshot> {
        let _writer = self.writer()?;
        let at = Self::action_time(source, self.plan.scope.report_cutoff)?;
        let run = self.begin(at)?;
        self.execute(run, source)
    }

    /// A retry from any saved handle resumes the same operation at its
    /// furthest durable position. A finished operation performs no fetch.
    pub fn retry(&mut self, handle: &str, source: &mut impl Transport) -> Result<Snapshot> {
        let now = Self::action_time(source, self.plan.scope.report_cutoff)?;
        let _writer = self.writer()?;
        let run = self.restore(handle, Some(now))?;
        let mut snapshot = self.execute(run, source)?;
        snapshot.retry_at = snapshot.retry_at.filter(|until| *until > now);
        Ok(snapshot)
    }

    /// No implicit progress. A saved handle has its own cutoff, including a start or failure.
    pub fn read(&self, handle: &str) -> Result<Snapshot> {
        self.snapshot(self.restore(handle, None)?)
    }

    pub fn latest(&self) -> Result<Option<Snapshot>> {
        self.latest_handle()?
            .map(|handle| self.read(&handle))
            .transpose()
    }

    // One writer per workspace, including while waiting for the provider.
    // The OS releases this lock after an abrupt exit. No SQL lock is held.
    fn writer(&self) -> Result<File> {
        if let Ok(meta) = std::fs::symlink_metadata(&self.lock_path)
            && !meta.is_file()
        {
            return Err(StoreError::Filesystem);
        }
        let file = File::options()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&self.lock_path)?;
        file.try_lock().map_err(|_| StoreError::InvalidOperation)?;
        Ok(file)
    }

    fn execute(&self, mut run: Run, source: &mut impl Transport) -> Result<Snapshot> {
        let mut batch = Batch::new();
        while let Some((query, page)) = run.next(&self.plan)? {
            let now = Self::action_time(source, run.cutoff())?;
            if let Some(until) = self
                .cooldown(now)?
                .max(run.retry_at().filter(|at| *at > now))
            {
                // Only this attempted action sees an extended wait. Reads
                // continue to report the deadline of their own snapshot.
                let mut held = self.snapshot(run)?;
                held.progress = Progress::Deferred;
                held.retry_at = Some(until);
                return Ok(held);
            }
            if !batch.admit(&query) {
                break;
            }
            let event = self.fetch(&run, &query, page, now, source)?;
            self.apply(&mut run, &event, query, page)?;
            self.commit(&run, &event)?;
            if run.failures() > 0 {
                break;
            }
        }
        self.snapshot(run)
    }

    fn commit(&self, run: &Run, event: &Stored) -> Result<()> {
        let current = run.evaluate(&self.plan)?;
        let done = run.progress(&current) == Progress::Complete;
        let tx = self.db.unchecked_transaction()?;
        self.publish(run, event, done)?;
        tx.commit()?;
        Ok(())
    }

    fn restore(&self, handle: &str, resume_at: Option<UtcTime>) -> Result<Run> {
        let head = self.load(handle)?;
        if !head.published() {
            return Err(StoreError::UnknownRevision);
        }
        // Check the whole operation before even a pending receipt can be
        // published. Trimming its suffix would let us repeat a later fetch.
        let mut journal = self.journal(&head, resume_at)?.into_iter();
        if journal.next().as_deref() != Some(&head.refresh) {
            return Err(StoreError::Unavailable);
        }
        let first = self.load(&head.refresh)?;
        if first.parent.is_some() || first.at()? < self.plan.scope.report_cutoff {
            return Err(StoreError::Unavailable);
        }
        let mut run = Run {
            assessment_limited: false,
            previous_variants: vec![],
            refresh: head.refresh,
            started_at: first.at()?,
            blocked_until: first.retry()?,
            pages: vec![],
            attempts: vec![],
            raw_bytes: 0,
        };
        first.check(&run, &self.plan)?;
        for id in journal {
            let event = self.load(&id)?;
            let (query, page) = run.next(&self.plan)?.ok_or(StoreError::Unavailable)?;
            self.apply(&mut run, &event, query, page)?;
            if event.published() {
                event.check(&run, &self.plan)?;
            } else if resume_at.is_some() {
                self.commit(&run, &event)?;
            } else {
                return Err(StoreError::Unavailable);
            }
        }
        if resume_at.is_none() && run.handle() != handle {
            return Err(StoreError::Unavailable);
        }
        Ok(run)
    }

    fn snapshot(&self, run: Run) -> Result<Snapshot> {
        let head = self.load(run.handle())?;
        self.verify_witnesses(&run, &head)?;
        let evaluation = run.evaluate(&self.plan)?;
        let progress = run.progress(&evaluation);
        let counts = run.counts(&evaluation);
        let evaluation = serde_json::to_value(evaluation)?;
        let last_success_at = head.last_success()?;
        Ok(Snapshot {
            revision: head.revision,
            mode: self.mode,
            started_at: run.started_at,
            cutoff: run.cutoff(),
            received_at: run
                .pages
                .iter()
                .rev()
                .find(|p| usable_response(p))
                .map(|p| p.received_at),
            last_success_at,
            progress,
            assessment_limited: run.assessment_limited,
            retry_at: run.retry_at(),
            handle: head.handle,
            refresh: run.refresh,
            attempts: run.attempts,
            counts,
            previous_variants: run.previous_variants,
            evaluation,
        })
    }
}
