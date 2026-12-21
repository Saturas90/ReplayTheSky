use super::*;
use std::borrow::Cow;
use std::collections::BTreeMap;

fn latest(number: &str) -> Result<CircularRequest> {
    CircularRequest::new(number, None).map_err(|_| StoreError::InvalidOperation)
}

fn stopped(db: &Connection, job: &CircularRequest) -> Result<Option<Limit>> {
    Ok(journal::previous_circular(db, job)?.and_then(|(previous, _)| previous.stop()))
}

#[derive(Default)]
struct Edition {
    published: bool,
    damaged: bool,
}

/// A committed delivery identifies the edition to seek and its predecessors,
/// even after losing the file or rejecting the batch for exceeding the budget.
/// Only verified published copies close a gap. Bound inferred candidates to
/// MAX_RECEIPTS + 1 even for 128-digit upper bounds.
fn gap(
    store: &SqliteStore<Circulars>,
    number: &str,
    cursor: Option<&str>,
    advance: bool,
    resume: bool,
) -> Result<Option<CircularRequest>> {
    let mut statement = store.db.prepare(
        "SELECT DISTINCT v.identity,r.sha256,r.state FROM documents d JOIN versions v USING(document)
         JOIN deliveries l USING(document,version) JOIN receipts r USING(operation)
         WHERE d.provider='GCN' AND d.namespace='Circular' AND d.external_id=?
           AND v.identity_kind='token'",
    )?;
    let mut editions = BTreeMap::<String, Edition>::new();
    let mut highest = 0;
    let mut rows = statement.query([number])?;
    while let Some(row) = rows.next()? {
        let version: String = row.get(0)?;
        highest = highest.max(version.parse::<usize>().unwrap_or(usize::MAX));
        let edition = editions.entry(version).or_default();
        if row.get::<_, String>(2)? == "published" {
            edition.published = true;
            edition.damaged |= files::read(&store.dir, &row.get::<_, String>(1)?).is_err();
        }
    }
    let limit = highest.saturating_sub(1).min(Circulars::MAX_RECEIPTS + 1);
    // Keep exact tokens even outside the inferred range. A readable copy
    // cannot repair a different damaged member of the published revision.
    let mut missing: Vec<_> = editions
        .iter()
        .filter(|(_, edition)| !edition.published || edition.damaged)
        .map(|(version, _)| Cow::Borrowed(version.as_str()))
        .chain(
            (1..=limit)
                .map(|index| index.to_string())
                .filter(|v| !editions.contains_key(v))
                .map(Cow::Owned),
        )
        .collect();
    if let Some(version) = cursor
        && let Some(i) = missing.iter().position(|v| v == version)
    {
        missing.rotate_left(i + usize::from(advance));
    }
    let mut blocked = None;
    for version in missing {
        let job = CircularRequest::from_tokens(Cow::Borrowed(number), Some(version))
            .map_err(|_| StoreError::InvalidRecord)?;
        if !resume || stopped(&store.db, &job)?.is_none() {
            return Ok(Some(job));
        }
        blocked.get_or_insert(job);
    }
    Ok(blocked)
}

impl Journal {
    pub fn received_at(&self) -> UtcTime {
        self.captured
            .as_ref()
            .map(|c| c.received_at)
            .or_else(|| self.run.attempts.last().map(|a| a.received_at))
            .unwrap_or(self.run.started_at)
    }

    fn enqueue(&mut self, job: CircularRequest) {
        if !self.pending.contains(&job) {
            self.pending.push_back(job);
        }
    }

    pub(super) fn requeue(&mut self, job: &CircularRequest) {
        let queued = self
            .pending
            .iter()
            .position(|pending| pending == job)
            .and_then(|index| self.pending.remove(index));
        self.pending.retain(|pending| pending != job);
        self.pending
            .push_back(queued.unwrap_or_else(|| job.clone()));
    }

    pub fn select(&mut self) -> Result<()> {
        for index in 0..self.run.selected.len() {
            let number = latest(&self.run.selected[index])?;
            if !self.tracked.iter().any(|id| id == number.number()) {
                if self.tracked.len() >= Circulars::MAX_RECEIPTS {
                    return Err(StoreError::EvaluationTooLarge);
                }
                self.tracked.push_back(number.number().to_owned());
            }
            self.enqueue(number);
        }
        // Reserve one position in the FIFO for an older tracked number.
        // Already pending work remains ahead of every newly observed ID.
        if self.run.discovery
            && let Some(number) = self.tracked.pop_front()
        {
            self.enqueue(latest(&number)?);
            self.tracked.push_back(number);
        }
        Ok(())
    }

    pub fn discovered(&mut self, page: &Page) -> Result<()> {
        for number in &page.numbers {
            if !self.tracked.contains(number) {
                if self.tracked.len() >= Circulars::MAX_RECEIPTS {
                    self.run.progress = Progress::Stopped;
                    self.run.limit = Some(Limit::Tracking);
                    break;
                }
                self.enqueue(latest(number)?);
                self.tracked.push_back(number.to_owned());
            }
        }
        Ok(())
    }

    fn in_scope(&self, job: &CircularRequest) -> bool {
        self.run.selected.is_empty() || self.run.selected.iter().any(|id| id == job.number())
    }

    // Local file imports and damaged evidence can create new work even
    // when the edit rotation chooses a different tracked number.
    pub fn refresh_gaps(&mut self, store: &SqliteStore<Circulars>, all: bool) -> Result<()> {
        // A missing unnumbered publication can only be sought via the latest
        // endpoint. Never invent a version token for a file or older reply.
        let mut statement=store.db.prepare(
            "SELECT DISTINCT d.external_id,r.sha256 FROM documents d JOIN versions v USING(document)
             JOIN deliveries l USING(document,version) JOIN receipts r USING(operation)
             WHERE v.identity_kind<>'token' AND r.state='published'",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let number: String = row.get(0)?;
            if self.tracked.contains(&number)
                && (all || self.run.selected.is_empty() || self.run.selected.contains(&number))
                && files::read(&store.dir, &row.get::<_, String>(1)?).is_err()
            {
                self.enqueue(latest(&number)?);
            }
        }
        for index in 0..self.tracked.len() {
            let number = &self.tracked[index];
            if !all && !self.run.selected.is_empty() && !self.run.selected.contains(number) {
                continue;
            }
            if !self
                .pending
                .iter()
                .any(|r| r.number() == number && r.version().is_some())
                && let Some(job) = gap(store, number, None, false, false)?
            {
                self.pending.push_back(job);
            }
        }
        Ok(())
    }

    pub fn next(
        &mut self,
        store: &SqliteStore<Circulars>,
        resume: bool,
    ) -> Result<Option<CircularRequest>> {
        let mut blocked = None;
        // New selections ask for the latest representation before backfill.
        for number in &self.run.selected {
            let job = latest(number)?;
            if self.pending.contains(&job) && !self.tried(&job) {
                return Ok(Some(job));
            }
        }
        let mut index = 0;
        while let Some(job) = self.pending.get(index) {
            if !self.in_scope(job) {
                index += 1;
                continue;
            }
            // A file import can supply the missing edition between actions.
            // A capped retry on one version must still allow the next gap.
            if let Some(version) = job.version() {
                let Some(next) = gap(store, job.number(), Some(version), false, resume)? else {
                    self.pending.remove(index);
                    continue;
                };
                self.pending[index] = next;
            }
            let job = &self.pending[index];
            index += 1;
            if self.tried(job) {
                continue;
            }
            if resume && let Some(limit) = stopped(&store.db, job)? {
                blocked = Some(limit);
                continue;
            }
            if resume
                && job.version().is_none()
                && self.waiting.iter().any(|(pending, _)| pending == job)
            {
                continue;
            }
            return Ok(Some(job.clone()));
        }
        if let Some(limit) = blocked {
            self.run.progress = Progress::Stopped;
            self.run.limit = Some(limit);
        }
        Ok(None)
    }

    fn tried(&self, job: &CircularRequest) -> bool {
        self.run
            .attempts
            .iter()
            .any(|a| matches!(&a.request, Request::Circular(r) if r == job))
    }

    pub fn advance(
        &mut self,
        store: &SqliteStore<Circulars>,
        job: &CircularRequest,
        success: bool,
    ) -> Result<()> {
        if job.version().is_none() && !success {
            self.requeue(job);
            return Ok(());
        }
        self.pending.retain(|pending| pending != job);
        // A newly received latest edition may itself have closed an old gap.
        // Rebuild its one queued history request from the actual publication.
        let prior = self
            .pending
            .iter()
            .find(|r| r.number() == job.number() && r.version().is_some());
        let cursor = job
            .version()
            .or_else(|| prior.and_then(CircularRequest::version));
        let next = gap(store, job.number(), cursor, job.version().is_some(), false)?;
        if prior != next.as_ref() {
            self.pending
                .retain(|r| r.number() != job.number() || r.version().is_none());
            if let Some(next) = next {
                self.enqueue(next);
            }
        }
        Ok(())
    }

    pub fn finish(&mut self, store: &SqliteStore<Circulars>, before: Option<Window>) -> Result<()> {
        self.refresh_gaps(store, false)?;
        if self.run.limit.is_none()
            && self.pending.iter().any(|job| self.in_scope(job))
            && self
                .run
                .attempts
                .iter()
                .filter(|a| matches!(a.request, Request::Circular(_)))
                .count()
                == BATCH
        {
            self.run.limit = Some(Limit::Documents);
        }
        let mut done = self.run.progress == Progress::Pending
            && !self.pending.iter().any(|job| self.in_scope(job))
            && !self.waiting.iter().any(|(job, _)| self.in_scope(job))
            && !self.run.attempts.iter().any(|attempt| {
                matches!(
                    attempt.outcome,
                    Outcome::Failed(_) | Outcome::Rejected(_) | Outcome::Pending { receipt: None }
                )
            });
        // A saved attempt only proves the publication was available at
        // capture time. Verify it again before advancing success on restart.
        if done && let Some(revision) = &self.run.revision {
            done = store.intact(revision)?;
        }
        if self.run.discovery {
            self.boundary = Some(self.check_window(before, done));
        }
        if self.run.progress == Progress::Pending {
            self.run.progress =
                if done && (!self.run.discovery || self.boundary == Some(Boundary::Complete)) {
                    self.last_success_at = Some(self.received_at());
                    Progress::Complete
                } else {
                    Progress::Partial
                };
        }
        self.checkpoint(&store.db)
    }

    fn check_window(&mut self, before: Option<Window>, done: bool) -> Boundary {
        let mut pages = self.run.attempts.iter().filter_map(|a| match &a.outcome {
            Outcome::Page(page) => Some(page),
            _ => None,
        });
        let (Some(first), Some(second)) = (pages.next(), pages.next()) else {
            return Boundary::MissingPage;
        };
        if first.numbers.iter().any(|id| second.numbers.contains(id)) {
            return Boundary::Moving;
        }
        let window = Window {
            fingerprints: [first.fingerprint.to_owned(), second.fingerprint.to_owned()],
            numbers: first
                .numbers
                .iter()
                .chain(&second.numbers)
                .cloned()
                .collect(),
            checked_at: self.received_at(),
        };
        if let Some(old) = &self.last_complete {
            let Some(start) = window
                .numbers
                .iter()
                .position(|id| old.numbers.first() == Some(id))
            else {
                return Boundary::MissingAnchor;
            };
            if !old.numbers.starts_with(&window.numbers[start..]) {
                return Boundary::Moving;
            }
        }
        let stable = before
            .as_ref()
            .is_some_and(|w| w.fingerprints == window.fingerprints);
        self.candidate = Some(window);
        if !stable {
            return if before.is_some() {
                Boundary::Moving
            } else {
                Boundary::ConfirmAgain
            };
        }
        if !done {
            return Boundary::PendingDocuments;
        }
        self.last_complete = self.candidate.clone();
        Boundary::Complete
    }
}
