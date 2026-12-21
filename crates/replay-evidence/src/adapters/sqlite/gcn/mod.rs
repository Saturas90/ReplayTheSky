//! An explicit action owns a single writer across short durable checkpoints.
//! Provider I/O runs with no SQLite transaction open.
mod journal;
mod requests;
mod schedule;

use super::{Circulars, SqliteStore, digest, files, nonce, timestamp};
use crate::adapters::circulars::archive;
use crate::app::gcn::*;
use crate::app::{
    MAX_DATA_BYTES, Pipeline, Profile, Repository, Result, Retention, Status, StoreError,
};
use crate::core::{Delivery, Request as Evidence, UtcTime};
use journal::{Captured, Journal};
use rusqlite::{Connection, OptionalExtension, params};
use std::fs::File;

pub(super) use journal::public_capture;
pub(super) use journal::recovery_intent;

pub(super) fn receipt_profile(mode: Mode) -> Profile {
    match mode {
        Mode::Live => Circulars::PROFILE,
        Mode::Synthetic => Profile {
            mode: "synthetic-received",
            ..Circulars::PROFILE
        },
    }
}

// Before scripted stores had a separate profile the checked checkpoint
// already bound every GCN action in the store to a single provider mode.
pub(super) fn check_profile(db: &Connection, profile: &Profile) -> Result<()> {
    profiled_journal(db, profile).map(|_| ())
}

fn profiled_journal(db: &Connection, profile: &Profile) -> Result<Option<Journal>> {
    let journal = Journal::load(db)?;
    if journal
        .as_ref()
        .is_some_and(|s| receipt_profile(s.run.mode).mode != profile.mode)
    {
        return Err(StoreError::DifferentProfile);
    }
    Ok(journal)
}

impl SqliteStore<Circulars> {
    // A published revision already satisfied the evaluation limits. A file
    // that grew on disk may fail the aggregate size check before hashing.
    // Neither failure is a reason to reject a new, independent receipt.
    fn intact(&self, revision: &str) -> Result<bool> {
        let members = super::select(&self.db, Some(revision), None, false)?;
        match self.load_inputs(members) {
            Ok(_) => Ok(true),
            Err(StoreError::Unavailable | StoreError::EvaluationTooLarge) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Operational status only. No startup, replay or inspection issues a request.
    pub fn gcn_progress(&self) -> Result<Option<Snapshot>> {
        Ok(Journal::load(&self.db)?.map(Journal::snapshot))
    }

    pub fn import_gcn(&mut self, action: Action, source: &mut impl Transport) -> Result<Snapshot> {
        if let Action::Import(ids) = &action
            && (ids.is_empty()
                || ids.len() > BATCH
                || ids.iter().any(|id| !crate::app::bounded_decimal_id(id)))
        {
            return Err(StoreError::InvalidOperation);
        }
        let mode = source.mode();
        if !self
            .db
            .prepare("SELECT 1 FROM profile WHERE singleton=1 AND mode=?")?
            .exists([receipt_profile(mode).mode])?
        {
            return Err(StoreError::DifferentProfile);
        }
        let path = self
            .dir
            .parent()
            .ok_or(StoreError::Filesystem)?
            .join("gcn.lock");
        if let Ok(meta) = std::fs::symlink_metadata(&path)
            && !meta.is_file()
        {
            return Err(StoreError::Filesystem);
        }
        let writer = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        writer
            .try_lock()
            .map_err(|_| StoreError::InvalidOperation)?;
        let mut saved = Journal::load(&self.db)?;
        let was_waiting = saved.as_ref().is_some_and(|s| !s.waiting.is_empty());
        let now = source.now();
        timestamp(now)?;
        if let Some(state) = &mut saved {
            if state.run.mode != mode || now < state.received_at() {
                return Err(StoreError::InvalidOperation);
            }
            if state.captured.is_some() {
                self.complete_capture(state)?;
            }
            if !state.waiting.is_empty() {
                self.recover_waiting(state, false)?;
                state.checkpoint(&self.db)?;
            }
        }
        let resume = matches!(action, Action::Resume);
        if resume
            && let Some(state) = &saved
            && state.retry_at.is_some_and(|until| now < until)
        {
            let mut view = saved.ok_or(StoreError::InvalidOperation)?.snapshot();
            view.run.progress = Progress::Deferred;
            return Ok(view);
        }
        let mut discovery = matches!(action, Action::Discover)
            || (resume
                && saved
                    .as_ref()
                    .and_then(|s| s.boundary)
                    .is_some_and(|b| b != Boundary::Complete));
        // A stopped page blocks this archive walk as a whole. It does not
        // prevent the explicit resume from servicing independent numbers.
        let mut held = None;
        if resume && discovery {
            for page in [ArchivePage::First, ArchivePage::Second] {
                if let Some(limit) = journal::previous(&self.db, &Request::Archive(page))?
                    .and_then(|(a, _)| a.stop())
                {
                    held = Some(limit);
                    discovery = false;
                    break;
                }
            }
        }
        if resume && !discovery && held.is_none() && !was_waiting {
            let state = saved.as_mut().ok_or(StoreError::InvalidOperation)?;
            if state.pending.is_empty() {
                if state.run.progress == Progress::Pending {
                    state.finish(self, None)?;
                    return Ok(saved.ok_or(StoreError::InvalidOperation)?.snapshot());
                }
                state.refresh_gaps(self, true)?;
                if state.pending.is_empty() {
                    return Ok(saved.ok_or(StoreError::InvalidOperation)?.snapshot());
                }
            }
        }
        let selected = match action {
            Action::Import(numbers) => numbers,
            _ => Vec::new(),
        };
        let run = Run {
            id: nonce(&self.db)?,
            mode,
            started_at: now,
            discovery,
            selected,
            progress: Progress::Pending,
            limit: held,
            attempts: Vec::new(),
            revision: self.latest()?,
        };
        let mut state = match saved {
            Some(mut state) => {
                state.run = run;
                state
            }
            None => Journal::new(run),
        };
        state.select()?;
        if state.retry_at.is_some_and(|until| now < until) {
            state.run.progress = Progress::Deferred;
            if discovery && matches!(state.boundary, None | Some(Boundary::Complete)) {
                state.boundary = Some(Boundary::Interrupted);
            }
            state.checkpoint(&self.db)?;
            return Ok(state.snapshot());
        }
        state.retry_at = None;
        let before = if discovery {
            state.boundary = Some(Boundary::Interrupted);
            state.candidate.take()
        } else {
            None
        };
        state.checkpoint(&self.db)?;
        if discovery {
            for page in [ArchivePage::First, ArchivePage::Second] {
                self.request(&mut state, Request::Archive(page), resume, source)?;
                if state.run.progress != Progress::Pending {
                    break;
                }
            }
        }
        state.refresh_gaps(self, false)?;
        for _ in 0..BATCH {
            if state.run.progress != Progress::Pending {
                break;
            }
            let Some(request) = state.next(self, resume)? else {
                break;
            };
            self.request(&mut state, Request::Circular(request), resume, source)?;
        }
        if held.is_some() && state.run.progress == Progress::Pending {
            state.run.progress = Progress::Stopped;
        }
        state.finish(self, before)?;
        Ok(state.snapshot())
    }
}
