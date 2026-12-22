//! Offline evidence for the frozen comparison. Never consult a head, the
//! processing clock, or an observation timestamp to date an edition.
use super::{Capture, Circulars, LookupPin, SqliteStore, circulars, facts, gcn, select, timestamp};
use crate::app::{
    Input, Pipeline, Result, StoreError,
    gcn::CircularRequest,
    sync::{Attempt, Mode as Transport, Outcome, Progress, Run, usable_response},
};
use crate::core::{
    Mode, Request, UtcTime,
    lead::{Dates, Exclusion, Lead, Mention, Pair, Proposal, Sample, Trial},
    lookup::{Lookup as Query, Plan},
    reports::{Basis, ReportClock},
    time::{self, Format, Rounding, Tai, Time},
};
use chrono::SecondsFormat;
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, BTreeSet};

/// The first two sources establish local receipt only. A selected import
/// records the document number but does not authenticate a public fetch.
pub enum Origin {
    File,
    Selected,
    Gcn {
        request: CircularRequest,
        requested_at: UtcTime,
    },
}

pub struct Receipt {
    pub operation: String,
    pub origin: Origin,
    pub received_at: UtcTime,
    pub sha256: String,
}

/// GCN supplies exact Unix milliseconds. Keep all three fractional digits
/// when representing the same instant as UTC for the comparison.
pub struct Release {
    pub basis: Basis,
    pub utc: String,
}

pub struct Circular {
    pub number: String,
    pub version: Option<String>,
    pub release: Option<Release>,
    earlier_receipt: Option<Receipt>,
    /// First plausible public response, which may follow a file upload.
    pub public_capture: Option<Receipt>,
}

impl Circular {
    /// One operation can witness both clocks. A later authenticated
    /// request cannot replace a prior local receipt.
    pub fn received(&self) -> Option<&Receipt> {
        self.earlier_receipt
            .as_ref()
            .or(self.public_capture.as_ref())
    }

    fn record(
        entries: &mut BTreeMap<String, Self>,
        input: Input,
        origin: Origin,
        cutoff: UtcTime,
    ) -> Result<()> {
        circulars::verify_edition(&input)?;
        let doc = input.document.ok_or(StoreError::Unavailable)?;
        let report = entries.entry(doc.payload_sha256).or_insert_with(|| Self {
            number: doc.number,
            version: doc.token,
            release: None,
            earlier_receipt: None,
            public_capture: None,
        });
        if report.public_capture.is_some() {
            return Ok(());
        }
        let receipt = Receipt {
            operation: input.operation,
            origin,
            received_at: input.received_at,
            sha256: input.sha256,
        };
        if matches!(receipt.origin, Origin::Gcn { .. })
            && let Some((date, basis)) = ReportClock::Public.release(
                report.version.as_deref(),
                doc.published_at,
                doc.edited_at,
                input.received_at,
            )
        {
            if basis != Basis::PublicCapture {
                report.release = Some(Release {
                    basis,
                    utc: date.to_rfc3339_opts(SecondsFormat::Millis, true),
                });
            }
            // A release can precede retrieval. In that prefix the operation,
            // wrapper digest and local clock must remain absent.
            if input.received_at <= cutoff {
                report.public_capture = Some(receipt);
            }
        } else if input.received_at <= cutoff && report.earlier_receipt.is_none() {
            report.earlier_receipt = Some(receipt);
        }
        Ok(())
    }
}

pub struct Lookup<'a> {
    pub pin: LookupPin<'a>,
    pub refresh: String,
    pub started_at: UtcTime,
    /// Request progress at the selected handle, never survey coverage.
    pub progress: Progress,
    pub retry_at: Option<UtcTime>,
    pub assessment_limited: bool,
    /// First outstanding page per query, including requests never attempted.
    pub missing_pages: Vec<(Query, u32)>,
    /// Failed attempts remain in the history even after a successful retry.
    /// Their end times do not establish availability.
    pub failures: Vec<Attempt>,
    /// Responses with rejected rows and no usable rows.
    pub quarantined: Vec<Attempt>,
    /// Empty continuing or truncated pages cannot establish an empty result.
    pub incomplete_empty: Vec<Attempt>,
    /// Each sealed attempt handle identifies one exact query, page and
    /// response in this refresh, including a revalidation at its own time.
    pub responses: Vec<Attempt>,
}

impl<'a> Lookup<'a> {
    fn from_run(pin: LookupPin<'a>, run: Run, plan: &Plan) -> Result<Self> {
        let evaluation = run.evaluate(plan)?;
        let progress = run.progress(&evaluation);
        let missing_pages = evaluation
            .requests
            .into_iter()
            .filter_map(|work| Some((work.query, work.next_page?)))
            .collect();
        let retry_at = run.retry_at();
        let mut responses = Vec::new();
        let mut failures = Vec::new();
        let mut quarantined = Vec::new();
        let mut incomplete_empty = Vec::new();
        // Restore appends a page only for non-failed attempts. A partial
        // page can still date its usable rows.
        let mut pages = run.pages.iter();
        for attempt in run.attempts {
            if matches!(attempt.outcome, Outcome::Failed(_)) {
                failures.push(attempt);
                continue;
            }
            let page = pages.next().ok_or(StoreError::Unavailable)?;
            if usable_response(page) {
                responses.push(attempt);
            } else if !page.quarantine.is_empty() {
                quarantined.push(attempt);
            } else {
                incomplete_empty.push(attempt);
            }
        }
        Ok(Self {
            pin,
            refresh: run.refresh,
            started_at: run.started_at,
            progress,
            retry_at,
            assessment_limited: run.assessment_limited,
            missing_pages,
            failures,
            quarantined,
            incomplete_empty,
            responses,
        })
    }
}

/// Private operational evidence, never a browser view. The conversion
/// version applies to all dates, including the inclusive cutoff.
pub struct ReceiptEvidence<'a> {
    revision: &'a str,
    through: Tai,
    circulars: BTreeMap<String, Circular>,
    lookups: Vec<Lookup<'a>>,
    // Adjudication only. Neither future timestamps nor future receipts
    // participate in the replay or the proposal input map.
    later_references: BTreeSet<String>,
}

impl ReceiptEvidence<'_> {
    pub const CONVERSION: &'static str = time::VERSION;

    pub fn revision(&self) -> &str {
        self.revision
    }

    pub fn through(&self) -> Tai {
        self.through
    }

    /// Keys are canonical publication SHA-256s. These bind the GCN number,
    /// version (including absence), source dates and text, excluding wrappers.
    pub fn circulars(&self) -> &BTreeMap<String, Circular> {
        &self.circulars
    }

    pub fn lookups(&self) -> &[Lookup<'_>] {
        &self.lookups
    }

    /// Supply every adjudicated mention, including missing editions. Use
    /// canonical publication digests and sealed response handles as input
    /// keys. No caller-supplied aliases or estimated dates enter this map.
    pub fn lead(
        &self,
        mode: Mode,
        pair: Pair<'_>,
        sample: Sample,
        proposals: &[Proposal<'_>],
        mentions: &[Mention<'_>],
    ) -> std::result::Result<Lead, Exclusion> {
        let releases: Vec<_> = self
            .circulars
            .iter()
            .map(|(key, report)| {
                let time = report
                    .release
                    .as_ref()
                    .and_then(|date| Time::parse(&date.utc, Format::Utc, Rounding::Exact));
                (key.as_str(), report, time)
            })
            .collect();
        let instant = |receipt: &Receipt| Tai::from_utc(receipt.received_at);
        let mut editions = BTreeMap::new();
        for (key, report, release) in &releases {
            editions.insert(
                *key,
                Dates {
                    release: release.as_ref(),
                    public_capture: report.public_capture.as_ref().and_then(instant),
                    received: report.received().and_then(instant),
                },
            );
        }
        for page in self.lookups.iter().flat_map(|lookup| &lookup.responses) {
            // This dates the response from the public endpoint. It says
            // nothing about publication of a detection at its exposure.
            let at = Tai::from_utc(page.received_at);
            editions.insert(
                page.handle.as_str(),
                Dates {
                    release: None,
                    public_capture: at,
                    received: at,
                },
            );
        }
        // Trial borrows a contiguous slice. Keep the original when no
        // independently verified reference lies outside the window.
        let in_window;
        let mentions = if self.later_references.is_empty() {
            mentions
        } else {
            in_window = mentions
                .iter()
                .filter(|m| !self.later_references.contains(m.edition))
                .map(|m| Mention {
                    pair: m.pair,
                    edition: m.edition,
                })
                .collect::<Vec<_>>();
            &in_window
        };
        Trial {
            mode,
            through: self.through,
            editions,
            proposals,
            mentions,
        }
        .lead(pair, sample)
    }
}

// Verify the delivery's independent clock and scope as well as its origin
// witness. A supplied version cannot be recovered from an unverified index.
fn check_member(db: &Connection, capture: &Capture) -> Result<UtcTime> {
    let doc = capture.document.as_ref().ok_or(StoreError::Unavailable)?;
    let edited = doc.edited_at.map(timestamp).transpose()?;
    let (kind, token) = facts::edition(doc.token.as_deref(), edited.as_deref());
    let at = capture
        .received_at
        .parse()
        .map_err(|_| StoreError::Unavailable)?;
    if capture.state != "published"
        || timestamp(at)? != capture.received_at
        || Tai::from_utc(at).is_none()
        || !db
            .prepare(
                "SELECT 1 FROM receipts r JOIN deliveries l USING(operation)
             JOIN versions v USING(document,version) JOIN documents d USING(document)
             WHERE operation=? AND r.provider='GCN' AND r.retention='local'
               AND d.provider='GCN' AND d.namespace='Circular'
               AND l.received_at=r.received_at AND v.identity_kind=? AND v.identity=?
               AND v.edited_at IS ? AND v.published_at IS ?",
            )?
            .exists(params![
                capture.operation,
                kind,
                token,
                edited,
                doc.published_at.map(timestamp).transpose()?
            ])?
    {
        return Err(StoreError::Unavailable);
    }
    Ok(at)
}

// An undated capture after the horizon cannot exclude an earlier claim.
// Check the public release against its own authenticated delivery.
fn later_release(db: &Connection, capture: &Capture, through: Tai) -> Result<bool> {
    let at = check_member(db, capture)?;
    let doc = capture.document.as_ref().ok_or(StoreError::Unavailable)?;
    let Some((date, basis)) =
        ReportClock::Public.release(doc.token.as_deref(), doc.published_at, doc.edited_at, at)
    else {
        return Ok(false);
    };
    Ok(basis != Basis::PublicCapture
        && Tai::from_utc(date).is_some_and(|t| t > through)
        && gcn::public_capture(db, &capture.operation, &capture.hash, at, doc)?.is_some())
}

impl SqliteStore<Circulars> {
    /// Pin only explicitly selected, already published lookup prefixes.
    /// A handle beyond the cutoff is unavailable, even if it has an older
    /// parent. Select that parent's handle to reproduce the earlier prefix.
    pub fn receipt_evidence<'a>(
        &self,
        revision: &'a str,
        cutoff: UtcTime,
        pins: &[LookupPin<'a>],
    ) -> Result<ReceiptEvidence<'a>> {
        let through = Tai::from_utc(cutoff).ok_or(StoreError::InvalidRecord)?;
        let tx = self.db.unchecked_transaction()?;
        if pins.iter().any(|pin| pin.mode != Transport::Live)
            || !tx
                .prepare("SELECT 1 FROM profile WHERE singleton=1 AND mode=?")?
                .exists([Circulars::PROFILE.mode])?
        {
            return Err(StoreError::DifferentProfile);
        }
        self.verify_prefix(revision, cutoff)?;
        let mut members = select(&tx, Some(revision), Some(timestamp(cutoff)?), false)?;
        // Add only the independently dated editions whose authenticating
        // delivery lies outside the received prefix. Keep one byte budget.
        let bound = timestamp(cutoff)?;
        let mut later = Vec::new();
        members.extend(
            Self::select_releases(
                &tx,
                revision,
                ReportClock::Public,
                through,
                Some(&mut later),
            )?
            .into_iter()
            .filter(|row| row.received_at > bound),
        );
        later.retain(|row| matches!(later_release(&tx, row, through), Ok(true)));
        let mut origins = vec![];
        for member in &members {
            let at = check_member(&tx, member)?;
            let doc = member.document.as_ref().ok_or(StoreError::Unavailable)?;
            let origin = match serde_json::from_str::<Request>(&member.request)? {
                Request::Circular(id) if id == circulars::LOCAL_FILE => Origin::File,
                Request::Circular(id) if id == doc.number => {
                    match gcn::public_capture(&tx, &member.operation, &member.hash, at, doc)? {
                        Some((request, requested_at)) => Origin::Gcn {
                            request,
                            requested_at,
                        },
                        None => Origin::Selected,
                    }
                }
                _ => return Err(StoreError::Unavailable),
            };
            origins.push(origin);
        }
        tx.commit()?;

        let mut later_references = BTreeSet::new();
        for row in later {
            if let Ok(input) = row.load(&self.dir)
                && circulars::verify_edition(&input).is_ok()
                && let Some(doc) = input.document
            {
                later_references.insert(doc.payload_sha256);
            }
        }
        let mut circulars = BTreeMap::new();
        for (input, origin) in self.load_inputs(members)?.into_iter().zip(origins) {
            Circular::record(&mut circulars, input, origin, cutoff)?;
        }
        let mut lookups = vec![];
        for &pin in pins {
            let (run, plan) = self.lookup_run(revision, through, pin)?;
            lookups.push(Lookup::from_run(pin, run, &plan)?);
        }
        Ok(ReceiptEvidence {
            revision,
            through,
            circulars,
            lookups,
            later_references,
        })
    }
}
