use super::event::{Capture, Representation, Stored};
use super::*;
use crate::app::MAX_DATA_BYTES;

impl Fink {
    // Revalidation uses a complete one-page representation from this exact
    // scope. A different page or representation always needs fresh bytes.
    fn cached(&self, query: &Lookup, page: u32, at: UtcTime) -> Result<Option<Capture>> {
        if page != 1 {
            return Ok(None);
        }
        let handle: Option<String> = self
            .db
            .query_row(
                "SELECT handle FROM events JOIN publications USING(handle)
             WHERE revision=? AND report=? AND synthetic=? AND query=? AND received_at<=?
             ORDER BY position DESC LIMIT 1",
                params![
                    self.revision,
                    self.plan.scope.report_sha256,
                    self.mode == Mode::Synthetic,
                    serde_json::to_string(query)?,
                    timestamp(at)?
                ],
                |row| row.get(0),
            )
            .optional()?;
        let Some(handle) = handle else {
            return Ok(None);
        };
        let event = self.load(&handle)?;
        event.require_query(query)?;
        if !matches!(event.outcome()?, Some(Outcome::Accepted | Outcome::Empty)) {
            return Ok(None);
        }
        let mut data = event.data()?;
        if data.page == page
            && let Ok(body) = &mut data.reply
            && body.state == PageState::Last
            && body.validator.as_ref().is_some_and(Validator::valid)
            && let Some(hash) = &data.sha256
            && files::read(&self.dir, hash).is_ok()
        {
            body.revalidated_from = Some(handle);
            return Ok(Some(data));
        }
        Ok(None)
    }

    pub(super) fn fetch(
        &self,
        run: &Run,
        query: &Lookup,
        page: u32,
        requested_at: UtcTime,
        source: &mut impl Transport,
    ) -> Result<Stored> {
        if requested_at < run.cutoff() {
            return Err(StoreError::InvalidRecord);
        }
        let cached = self.cached(query, page, requested_at)?;
        let validator = cached
            .as_ref()
            .and_then(|c| c.reply.as_ref().ok()?.validator.as_ref());
        let reply = source.fetch(Request {
            query,
            page,
            timeout: Duration::from_secs(10),
            validator,
        });
        let at = source.now();
        if at < requested_at {
            return Err(StoreError::InvalidRecord);
        }
        let mut retry_at = None;
        let mut sha256 = None;
        let result = match reply {
            Reply::Page {
                bytes,
                state,
                synthetic,
                validator,
            } => {
                if bytes.len() > MAX_DATA_BYTES {
                    Err(Failure::Oversize)
                } else if (self.mode == Mode::Live && synthetic.is_some())
                    || synthetic.as_ref().is_some_and(|s| {
                        s.start_utc_by_candid.len() > 4096
                            || s.start_utc_by_candid
                                .keys()
                                .any(|key| key.len() > 128 || !crate::adapters::digits(key))
                    })
                {
                    Err(Failure::Format)
                } else {
                    let hash = digest(&bytes);
                    files::publish(&self.dir, &hash, &nonce(&self.db)?, &bytes)?;
                    sha256 = Some(hash);
                    Ok(Representation {
                        state,
                        synthetic: match self.mode {
                            Mode::Synthetic => Some(synthetic.unwrap_or_default()),
                            Mode::Live => None,
                        },
                        validator: validator.filter(Validator::valid),
                        revalidated_from: None,
                    })
                }
            }
            Reply::NotModified => match cached {
                Some(cached) => {
                    sha256 = cached.sha256;
                    cached.reply
                }
                None => Err(Failure::Format),
            },
            Reply::ReferenceOnly(bytes) => {
                if bytes.len() > MAX_DATA_BYTES {
                    Err(Failure::Oversize)
                } else {
                    sha256 = Some(digest(&bytes));
                    Err(Failure::Restricted)
                }
            }
            Reply::Failed {
                reason,
                retry_after,
            } => {
                if reason.transient() {
                    let jitter = self
                        .db
                        .query_row("SELECT random() & 255", [], |row| row.get(0))?;
                    retry_at = Some(run.backoff(at, retry_after, jitter)?);
                }
                Err(reason)
            }
        };
        self.capture(
            run,
            query,
            at,
            retry_at,
            Capture {
                requested_at,
                page,
                sha256,
                reply: result,
            },
        )
    }

    pub(super) fn decode(
        &self,
        query: &Lookup,
        data: &Capture,
        at: UtcTime,
    ) -> Result<std::result::Result<Page, Failure>> {
        let body = match &data.reply {
            Ok(body) => body,
            Err(reason) => return Ok(Err(*reason)),
        };
        let hash = data.sha256.as_deref().ok_or(StoreError::InvalidRecord)?;
        let bytes = files::read(&self.dir, hash)?;
        if body.synthetic.is_some() != (self.mode == Mode::Synthetic) {
            return Err(StoreError::InvalidRecord);
        }
        Ok(fink::decode(
            query,
            &bytes,
            at,
            data.page,
            body.state,
            body.synthetic.as_ref(),
        )
        .map_err(|_| Failure::Format))
    }

    /// The caller can replay the same sealed event after interruption.
    /// No network calls, implicit retries or wall-clock reads occur here.
    pub(super) fn apply(
        &self,
        run: &mut Run,
        event: &Stored,
        query: Lookup,
        page: u32,
    ) -> Result<()> {
        event.require_query(&query)?;
        let data = event.data()?;
        let at = event.at()?;
        if event.parent.as_deref() != Some(run.handle())
            || event.refresh != run.refresh
            || data.page != page
            || data.requested_at < run.cutoff()
            || data.requested_at > at
            || run
                .retry_at()
                .is_some_and(|until| data.requested_at < until)
        {
            return Err(StoreError::Unavailable);
        }
        let outcome = match self.decode(&query, &data, at)? {
            Err(reason) => Outcome::Failed(reason),
            Ok(decoded) => {
                let status = if decoded.state == PageState::Truncated {
                    Outcome::Truncated
                } else if decoded.state == PageState::More || !decoded.quarantine.is_empty() {
                    Outcome::Partial
                } else if decoded.objects.is_empty() && decoded.detections.is_empty() {
                    Outcome::Empty
                } else {
                    Outcome::Accepted
                };
                run.pages.push(decoded);
                status
            }
        };
        run.attempts.push(Attempt {
            handle: event.handle.clone(),
            query,
            page,
            requested_at: data.requested_at,
            received_at: at,
            sha256: data.sha256,
            revalidated_from: data.reply.ok().and_then(|r| r.revalidated_from),
            outcome,
            retry_at: event.retry()?,
        });
        let accepted = !matches!(outcome, Outcome::Failed(_));
        let bytes = if accepted {
            let last = run.pages.last().ok_or(StoreError::InvalidRecord)?;
            files::size(&self.dir, &last.sha256)?
        } else {
            0
        };
        // A replay uses the sealed outcome and membership. It never consults
        // the current scientific index to reinterpret an old budget decision.
        if event.published() {
            run.previous_variants = event.witnesses()?;
            run.assessment_limited = event.assessment_limited();
            if accepted && event.outcome()? == Some(Outcome::Failed(Failure::EvaluationTooLarge)) {
                Self::reject_page(run)?;
            } else {
                run.raw_bytes += bytes;
            }
            return Ok(());
        }

        // Only the input limits can exclude a decoded page from the
        // publication and its detection index. Removing it to make the
        // assessment fit could hide a conflict with an earlier page.
        if accepted && (run.raw_bytes + bytes > 32 * 1024 * 1024 || !run.within_budget()) {
            Self::reject_page(run)?;
        } else {
            run.raw_bytes += bytes;
        }
        run.assessment_limited = !self.assess(run, event)?;
        Ok(())
    }

    fn reject_page(run: &mut Run) -> Result<()> {
        run.pages.pop().ok_or(StoreError::InvalidRecord)?;
        run.attempts
            .last_mut()
            .ok_or(StoreError::InvalidRecord)?
            .outcome = Outcome::Failed(Failure::EvaluationTooLarge);
        Ok(())
    }

    fn assess(&self, run: &mut Run, event: &Stored) -> Result<bool> {
        run.previous_variants = self.select_witnesses(run, event)?;
        match self.verify_witnesses(run, event) {
            Ok(()) => {}
            Err(StoreError::EvaluationTooLarge) => {
                // Never publish unverified links or infer unique support.
                run.previous_variants.clear();
                return Ok(false);
            }
            Err(err) => return Err(err),
        }
        match run.evaluate(&self.plan) {
            Ok(_) => Ok(true),
            Err(StoreError::EvaluationTooLarge) => Ok(false),
            Err(err) => Err(err),
        }
    }
}
