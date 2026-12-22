use super::super::Capture;
use super::*;
use crate::core::reports::ReportClock;
use chrono::TimeDelta;
use std::borrow::Cow;
use std::time::Duration;

struct Response {
    handle: String,
    requested_at: UtcTime,
    received_at: UtcTime,
    hash: Option<String>,
    revalidated_from: Option<String>,
    validator: Option<Validator>,
}

impl Response {
    fn attempt(self, request: Request, outcome: Outcome) -> Attempt {
        Attempt {
            handle: self.handle,
            request,
            requested_at: self.requested_at,
            received_at: self.received_at,
            sha256: self.hash,
            revalidated_from: self.revalidated_from,
            retry_at: None,
            transient_failures: 0,
            outcome,
        }
    }
}

impl SqliteStore<Circulars> {
    pub(super) fn request(
        &mut self,
        state: &mut Journal,
        request: Request,
        resume: bool,
        source: &mut impl Transport,
    ) -> Result<()> {
        let previous = journal::previous(&self.db, &request)?;
        let failures = previous.as_ref().map_or(0, |(a, _)| a.transient_failures);
        if resume && let Some(limit) = previous.as_ref().and_then(|(a, _)| a.stop()) {
            state.run.progress = Progress::Stopped;
            state.run.limit = Some(limit);
            return Ok(());
        }
        // Never ask the provider to validate a representation we cannot
        // serve. An unconditional response may independently repair the blob.
        let cached = previous
            .and_then(|(a, v)| v.map(|v| (a, v)))
            .filter(|(old, _)| {
                matches!(request, Request::Archive(_))
                    || old
                        .sha256
                        .as_ref()
                        .is_some_and(|hash| files::read(&self.dir, hash).is_ok())
            });
        let requested_at = source.now();
        if requested_at < state.received_at() {
            return Err(StoreError::InvalidOperation);
        }
        let reply = source.fetch(Fetch {
            request: &request,
            timeout: Duration::from_secs(10),
            validator: cached.as_ref().map(|(_, v)| v),
        });
        let received_at = source.now();
        timestamp(received_at)?;
        if received_at < requested_at {
            return Err(StoreError::InvalidRecord);
        }
        let mut response = Response {
            handle: nonce(&self.db)?,
            requested_at,
            received_at,
            hash: None,
            revalidated_from: None,
            validator: None,
        };
        let mut delay = None;
        let outcome = match reply {
            Reply::Failed {
                reason,
                retry_after,
            } => {
                delay = retry_after;
                Outcome::Failed(reason)
            }
            Reply::NotModified => match cached {
                Some((old, validator)) => {
                    response.hash = old.sha256;
                    response.validator = Some(validator);
                    response.revalidated_from = Some(old.handle);
                    match (&request, old.outcome) {
                        (Request::Archive(_), Outcome::Page(page)) => Outcome::Page(page),
                        (Request::Circular(_), Outcome::Published { .. }) => {
                            let hash = response.hash.as_deref().ok_or(StoreError::Unavailable)?;
                            let bytes = files::read(&self.dir, hash)?;
                            return self.document(state, request, response, &bytes);
                        }
                        _ => return Err(StoreError::Unavailable),
                    }
                }
                None => Outcome::Failed(Failure::Format),
            },
            Reply::Data { bytes, .. } if bytes.len() > MAX_DATA_BYTES => {
                Outcome::Failed(Failure::Oversize)
            }
            Reply::Data { bytes, validator } => {
                response.hash = Some(digest(&bytes));
                response.validator = validator.filter(Validator::valid);
                match &request {
                    Request::Archive(page) => match archive::parse_page(*page, &bytes) {
                        Ok(parsed) => Outcome::Page(Page {
                            numbers: parsed.numbers,
                            fingerprint: parsed.fingerprint,
                        }),
                        Err(_) => Outcome::Failed(Failure::Format),
                    },
                    Request::Circular(_) => return self.document(state, request, response, &bytes),
                }
            }
        };
        let validator = if let Outcome::Page(page) = &outcome {
            state.discovered(page)?;
            response.validator.take()
        } else {
            None
        };
        let mut attempt = response.attempt(request, outcome);
        if let Outcome::Failed(reason) = attempt.outcome {
            if let Request::Circular(job) = &attempt.request {
                if reason.transient() {
                    state.requeue(job);
                } else {
                    state.advance(self, job, false)?;
                }
            }
            if reason.transient() {
                let prior = if failures >= 3 { 0 } else { failures };
                attempt.transient_failures = prior + 1;
                if delay.is_none() {
                    let jitter: u8 = self
                        .db
                        .query_row("SELECT random() & 255", [], |row| row.get(0))?;
                    let wait = TimeDelta::milliseconds((1000_i64 << prior) + i64::from(jitter));
                    delay = Some(
                        received_at
                            .checked_add_signed(wait)
                            .ok_or(StoreError::InvalidRecord)?,
                    );
                }
            }
            if let Some(until) = delay {
                attempt.retry_at = Some(until.max(received_at));
                state.run.progress = Progress::Deferred;
            }
        }
        state.record(&self.db, attempt, validator)
    }

    fn document(
        &mut self,
        state: &mut Journal,
        request: Request,
        response: Response,
        bytes: &[u8],
    ) -> Result<()> {
        let Request::Circular(job) = request else {
            return Err(StoreError::InvalidRecord);
        };
        if let Err(reason) = archive::check_document(&job, bytes) {
            state.advance(self, &job, false)?;
            let attempt = response.attempt(Request::Circular(job), Outcome::Rejected(reason));
            return state.record(&self.db, attempt, None);
        }
        let hash = response.hash.ok_or(StoreError::InvalidRecord)?;
        state.captured = Some(Captured {
            handle: response.handle,
            request: job,
            requested_at: response.requested_at,
            received_at: response.received_at,
            hash,
            revalidated_from: response.revalidated_from,
            validator: response.validator,
        });
        state.checkpoint(&self.db)?;
        let intent = state.captured.as_ref().ok_or(StoreError::InvalidRecord)?;
        files::publish(&self.dir, &intent.hash, &nonce(&self.db)?, bytes)?;
        #[cfg(test)]
        super::super::tests::checkpoint("gcn-first-file");
        self.complete_capture(state)
    }

    pub(super) fn complete_capture(&mut self, state: &mut Journal) -> Result<()> {
        let captured = state.captured.take().ok_or(StoreError::InvalidRecord)?;
        let job = &captured.request;
        let outcome = match files::read(&self.dir, &captured.hash) {
            Ok(bytes) => self.publish_capture(state, &captured, &bytes)?,
            Err(StoreError::Unavailable) => {
                self.defer_missing(&captured.handle)?;
                // A crash can leave this exact operation already published.
                // Keep its proof even if the bytes must first be restored.
                let receipt = self
                    .db
                    .query_row(
                        "SELECT operation FROM receipts WHERE operation=?",
                        [&captured.handle],
                        |row| row.get(0),
                    )
                    .optional()?;
                Outcome::Pending { receipt }
            }
            Err(error) => return Err(error),
        };
        let validator = if matches!(outcome, Outcome::Published { .. }) {
            captured.validator
        } else {
            None
        };
        if let Outcome::Pending { receipt: Some(id) } = &outcome
            && !state
                .waiting
                .iter()
                .any(|(request, receipt)| request == job && receipt == id)
        {
            state.waiting.push((job.clone(), id.to_owned()));
        }
        // A historical response can wait on another missing edition.
        // Continue rotating the gaps while this receipt remains durable.
        if matches!(outcome, Outcome::Pending { .. }) && job.version().is_some() {
            state.advance(self, job, false)?;
        }
        #[cfg(test)]
        super::super::tests::checkpoint("gcn-before-record");
        state.record(
            &self.db,
            Attempt {
                handle: captured.handle,
                request: Request::Circular(captured.request),
                requested_at: captured.requested_at,
                received_at: captured.received_at,
                sha256: Some(captured.hash),
                revalidated_from: captured.revalidated_from,
                retry_at: None,
                transient_failures: 0,
                outcome,
            },
            validator,
        )
    }

    // An earlier upload, unverified receipt, or reply predating its own
    // edit cannot stand in for the first plausible public capture.
    fn existing_capture(&self, mode: Mode, captured: &Captured) -> Result<Option<String>> {
        let mut query = self.db.prepare(
            "SELECT r.operation,r.request,r.received_at,r.sha256,r.state,d.external_id,
                    CASE WHEN v.identity_kind='token' THEN v.identity END,
                    v.edited_at,v.published_at,v.payload_sha256,0
             FROM receipts r JOIN deliveries l USING(operation)
             JOIN documents d USING(document) JOIN versions v USING(document,version)
             WHERE r.state IN ('ready','published') AND d.external_id=? AND r.sha256=? AND r.received_at<=?
             ORDER BY r.received_at,r.operation",
        )?;
        let mut rows = query.query(params![
            captured.request.number(),
            captured.hash,
            timestamp(captured.received_at)?
        ])?;
        while let Some(row) = rows.next()? {
            let prior = Capture::member(row)?;
            if mode != Mode::Live || prior.operation == captured.handle {
                return Ok(Some(prior.operation));
            }
            let doc = prior.document.as_ref().ok_or(StoreError::Unavailable)?;
            let at = prior
                .received_at
                .parse()
                .map_err(|_| StoreError::Unavailable)?;
            let plausible = |t| {
                ReportClock::Public
                    .release(doc.token.as_deref(), doc.published_at, doc.edited_at, t)
                    .is_some()
            };
            if (plausible(at) || !plausible(captured.received_at))
                && public_capture(&self.db, &prior.operation, &prior.hash, at, doc)?.is_some()
            {
                return Ok(Some(prior.operation));
            }
        }
        Ok(None)
    }

    fn publish_capture(
        &mut self,
        state: &mut Journal,
        captured: &Captured,
        bytes: &[u8],
    ) -> Result<Outcome> {
        let job = &captured.request;
        let version = archive::check_document(job, bytes).map_err(|_| StoreError::Unavailable)?;
        // A verified repair can also complete an older capture with the
        // same digest. Keep that receipt's original operation and clock.
        if self
            .db
            .prepare(
                "SELECT 1 FROM receipts WHERE sha256=? AND state IN ('staging','captured','ready')",
            )?
            .exists([&captured.hash])?
        {
            self.recover_waiting(state, true)?;
        }
        let existing = self.existing_capture(state.run.mode, captured)?;
        if existing.is_none() {
            self.capture(
                &captured.handle,
                &Delivery {
                    request: Evidence::Circular(job.number().to_owned()),
                    received_at: captured.received_at,
                    bytes,
                },
                Retention::Local,
            )?;
        }
        let repeated = existing.as_ref().is_some_and(|id| id != &captured.handle);
        // Reuse a prior ID. Only a retained receipt for this new operation
        // needs a second copy of the attempt's handle.
        let receipt = match existing {
            Some(id) => Cow::Owned(id),
            None => Cow::Borrowed(captured.handle.as_str()),
        };
        if !self.recover_waiting(state, true)? {
            return Ok(Outcome::Pending {
                receipt: Some(receipt.into_owned()),
            });
        }
        match self.status(&receipt)? {
            Status::Published => {
                let conflict = self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM deliveries l JOIN versions v USING(version,document)
                     JOIN versions alt ON v.document=alt.document AND v.identity_kind=alt.identity_kind
                     AND v.identity=alt.identity AND v.payload_sha256<>alt.payload_sha256
                     JOIN deliveries other ON other.version=alt.version
                     JOIN receipts r ON r.operation=other.operation
                     WHERE l.operation=? AND r.state='published')", [receipt.as_ref()], |row|row.get(0),
                )?;
                state.advance(self, job, true)?;
                Ok(Outcome::Published {
                    receipt: receipt.into_owned(),
                    version,
                    repeated,
                    conflict,
                })
            }
            Status::Rejected(reason) => {
                state.advance(self, job, false)?;
                state.run.progress = Progress::Stopped;
                let failure = if reason == "EvaluationTooLarge" {
                    Failure::EvaluationTooLarge
                } else {
                    Failure::Format
                };
                Ok(Outcome::Failed(failure))
            }
            _ => Err(StoreError::Unavailable),
        }
    }

    // Missing unpublished bytes are again an intent. Never downgrade a
    // member of a published revision. Only the same digest can restore it.
    fn defer_missing(&self, id: &str) -> Result<()> {
        self.db.execute(
            "UPDATE receipts SET state='staging' WHERE operation=? AND state IN ('captured','ready')",
            [id],
        )?;
        Ok(())
    }

    pub(super) fn recover_waiting(&mut self, state: &mut Journal, publish: bool) -> Result<bool> {
        for (request, receipt) in std::mem::take(&mut state.waiting) {
            if self.status(&receipt)? == Status::Unavailable {
                self.defer_missing(&receipt)?;
            } else {
                state.waiting.push((request, receipt));
            }
        }
        if !publish && state.waiting.is_empty() {
            return Ok(true);
        }
        if let Some(revision) = self.latest()?
            && !self.intact(&revision)?
        {
            // Extract intact pending documents to preserve their identity
            // for deduplication and backfill while the base awaits repair.
            match self.extract_pending() {
                Ok(()) | Err(StoreError::Unavailable) => return Ok(false),
                Err(error) => return Err(error),
            }
        }
        match self.resume() {
            Ok(revision) => state.run.revision = revision,
            Err(StoreError::Unavailable) => return Ok(false),
            Err(error) => return Err(error),
        }
        for (request, receipt) in std::mem::take(&mut state.waiting) {
            if self.status(&receipt)? == Status::Published {
                state.advance(self, &request, true)?;
            }
        }
        Ok(true)
    }
}
