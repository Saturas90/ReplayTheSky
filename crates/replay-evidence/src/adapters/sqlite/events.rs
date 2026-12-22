//! A pinned read has no access to the visit. The separate latest-only
//! operation compares two complete, immutable report publications.
use super::{Assessed, Capture, Circulars, LookupPin, SqliteStore, digest, gcn, head, timestamp};
use crate::adapters::circulars::LOCAL_FILE;
use crate::app::{Input, Result, StoreError};
use crate::core::{
    Request, UtcTime,
    events::{self, Change, EventFilter, EventIndex, Publication},
    reports::ReportClock,
    time::Tai,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, types::ValueRef};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// The pinned publication independently witnessed the edition fields.
// Ignore all derived claims, wrapper hints and availability in that run.
#[derive(Deserialize)]
struct PinnedReports {
    reports: Vec<Edition>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Edition {
    payload_sha256: String,
    number: String,
    version: Option<String>,
    created_on: Option<String>,
    edited_on: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Visit {
    pub previous_revision: Option<String>,
    pub changes: Vec<Change>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventView {
    #[serde(flatten)]
    pub assessed: Assessed,
    pub event_index: EventIndex,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visit: Option<Visit>,
}

impl EventView {
    fn publication(&self) -> Publication<'_> {
        Publication {
            reports: &self.assessed.view.cases.reports,
            assessment: &self.assessed.assessment,
            index: &self.event_index,
        }
    }
}

fn handle(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|b| b.is_ascii_hexdigit())
}

// The published report view coalesces repeated deliveries. Bind the visit
// to every receipt as well, including repetitions with the same payload.
pub(super) fn membership(db: &Connection, revision: &str) -> Result<String> {
    let operations: String = db.query_row(
        "SELECT json_group_array(operation ORDER BY operation) FROM members WHERE revision=?",
        [revision],
        |row| row.get(0),
    )?;
    Ok(digest(operations.as_bytes()))
}

impl SqliteStore<Circulars> {
    // A public release can precede its local receipt. Select on version
    // metadata in one read snapshot, then verify the exact bytes outside
    // the transaction. Neither the saved run nor the head is a time index.
    pub(super) fn releases(
        &self,
        revision: &str,
        clock: ReportClock,
        cutoff: Tai,
    ) -> Result<Vec<Input>> {
        let tx = self.db.unchecked_transaction()?;
        let selected = Self::select_releases(&tx, revision, clock, cutoff, None)?;
        tx.commit()?;
        self.load_inputs(selected)
    }

    pub(super) fn select_releases(
        tx: &Connection,
        revision: &str,
        clock: ReportClock,
        cutoff: Tai,
        mut later: Option<&mut Vec<Capture>>,
    ) -> Result<Vec<Capture>> {
        // A pre-upgrade gap has only a receipt bound. A lost edition may
        // have been released arbitrarily earlier than that receipt.
        if tx
            .prepare("SELECT 1 FROM report_gaps WHERE revision=?")?
            .exists([revision])?
        {
            return Err(StoreError::Unavailable);
        }
        let run = tx
            .query_row(
                "SELECT evaluation FROM revisions WHERE handle=?",
                [revision],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .ok_or(StoreError::UnknownRevision)?;
        let saved: PinnedReports =
            serde_json::from_str(&run).map_err(|_| StoreError::Unavailable)?;
        let editions: BTreeMap<_, _> = saved
            .reports
            .iter()
            .map(|report| (report.payload_sha256.as_str(), report))
            .collect();
        let eligible = |token: Option<&str>, created, edited, at| {
            clock
                .release(token, created, edited, at)
                .and_then(|(at, _)| Tai::from_utc(at))
                .filter(|at| *at <= cutoff)
        };
        let parse_time = |raw: &str| raw.parse::<UtcTime>().map_err(|_| StoreError::Unavailable);
        let outside = |date: &str| -> Result<bool> {
            Ok(Tai::from_utc(parse_time(date)?).is_none_or(|at| at > cutoff))
        };
        let mut selected = vec![];
        let mut seen = BTreeSet::new();
        {
            let mut statement = tx.prepare(
                "WITH RECURSIVE ancestry(handle) AS (
                    SELECT ?1 UNION SELECT base FROM revisions JOIN ancestry USING(handle)
                    WHERE base IS NOT NULL
                 ), expected AS (
                    SELECT o.* FROM report_origins o JOIN ancestry ON o.origin=handle
                 ), pinned AS (
                    SELECT operation FROM expected UNION SELECT operation FROM members WHERE revision=?1
                 )
                 SELECT r.operation,r.request,r.received_at,r.sha256,r.state,d.external_id,
                        CASE WHEN v.identity_kind='token' THEN v.identity END,
                        v.edited_at,v.published_at,v.payload_sha256,0,
                        m.operation IS NOT NULL AND o.operation IS NOT NULL
                        AND r.state='published' AND r.received_at=o.received_at
                        AND r.request=o.request
                        AND v.payload_sha256 IS o.payload_sha256 AND l.received_at IS o.received_at,
                        o.received_at,o.request,o.payload_sha256,l.received_at,r.sha256 IS o.sha256
                 FROM pinned JOIN receipts r USING(operation)
                 LEFT JOIN members m ON m.operation=r.operation AND m.revision=?1
                 LEFT JOIN expected o ON o.operation=r.operation
                 LEFT JOIN deliveries l ON l.operation=r.operation
                 LEFT JOIN versions v ON v.version=l.version AND v.document=l.document
                 LEFT JOIN documents d ON d.document=v.document
                 ORDER BY r.received_at,r.request,r.sha256,r.operation",
            )?;
            let mut rows = statement.query([revision])?;
            while let Some(row) = rows.next()? {
                let text = |index: usize| {
                    row.get_ref(index)?
                        .as_str_or_null()
                        .map_err(|_| StoreError::Unavailable)
                };
                // Only an upload can be ruled out by request scope alone.
                // A changed document number must not disqualify both requests.
                if clock == ReportClock::Public {
                    let upload = |raw: &str| {
                        matches!(serde_json::from_str::<Request>(raw),
                            Ok(Request::Circular(number)) if number == LOCAL_FILE)
                    };
                    if text(1)?.is_some_and(upload) && text(13)?.is_none_or(upload) {
                        continue;
                    }
                }
                // Resolve the original witness against the pinned edition and
                // the delivery against its own version, even if they disagree.
                let saved = text(14)?
                    .map(|hash| editions.get(hash).copied().ok_or(StoreError::Unavailable))
                    .transpose()?;
                // Check only the bounds that could admit each side before
                // decoding other timestamps. An undated edition needs a
                // public receipt and can never enter reconstruction.
                let excluded = |date: Option<&str>, receipts: &[usize]| -> Result<bool> {
                    if let Some(date) = date {
                        return outside(date);
                    }
                    if clock == ReportClock::Public {
                        for &column in receipts {
                            if let Some(at) = text(column)?
                                && !outside(at)?
                            {
                                return Ok(false);
                            }
                        }
                    }
                    Ok(true)
                };
                let origin_date = match saved {
                    Some(edition) => ReportClock::edition_date(
                        edition.version.as_deref(),
                        edition.created_on.as_deref(),
                        edition.edited_on.as_deref(),
                    )
                    .map(|(date, _)| date),
                    None if text(5)?.is_none() => return Err(StoreError::Unavailable),
                    None => None,
                };
                if excluded(origin_date, &[12])? {
                    // SQLite TEXT can contain invalid UTF-8. Choose the
                    // controlling column before decoding its contents.
                    let present = |column: usize| -> Result<_> {
                        Ok((row.get_ref(column)? != ValueRef::Null).then_some(column))
                    };
                    let date = match ReportClock::edition_date(text(6)?, present(8)?, present(7)?) {
                        Some((column, _)) => text(column)?,
                        None => None,
                    };
                    if excluded(date, &[2, 15])? {
                        // Only the independent comparison needs candidates
                        // beyond its horizon. A damaged reference stays
                        // unknown and must not invalidate an earlier view.
                        if let Some(later) = later.as_deref_mut()
                            && let Some(saved) = saved
                            && origin_date.is_some()
                            && row.get::<_, bool>(11)?
                            && row.get::<_, bool>(16)?
                            && let Ok(capture) = Capture::member(row)
                            && let Some(doc) = &capture.document
                            && saved.number == doc.number
                            && saved.version == doc.token
                            && saved.created_on.as_deref().map(parse_time).transpose()
                                == Ok(doc.published_at)
                            && saved.edited_on.as_deref().map(parse_time).transpose()
                                == Ok(doc.edited_at)
                        {
                            later.push(capture);
                        }
                        continue;
                    }
                }
                let capture = Capture::member(row).map_err(|_| StoreError::Unavailable)?;
                let doc = capture.document.as_ref();
                let received_at = parse_time(&capture.received_at)?;
                let created = saved
                    .and_then(|e| e.created_on.as_deref())
                    .map(parse_time)
                    .transpose()?;
                let edited = saved
                    .and_then(|e| e.edited_on.as_deref())
                    .map(parse_time)
                    .transpose()?;
                let origin_at = text(12)?.map(parse_time).transpose()?;
                let instant = saved.zip(origin_at).and_then(|(edition, at)| {
                    eligible(edition.version.as_deref(), created, edited, at)
                });
                let delivered_at = text(15)?.map(parse_time).transpose()?;
                let delivered = doc.is_some_and(|doc| {
                    let visible = |at| {
                        eligible(doc.token.as_deref(), doc.published_at, doc.edited_at, at)
                            .is_some()
                    };
                    visible(received_at) || delivered_at.is_some_and(visible)
                });
                if instant.is_none() && !delivered {
                    continue;
                }
                let (saved, doc) = saved.zip(doc).ok_or(StoreError::Unavailable)?;
                if !row.get::<_, bool>(11)?
                    || saved.number != doc.number
                    || saved.version != doc.token
                    || created != doc.published_at
                    || edited != doc.edited_at
                {
                    return Err(StoreError::Unavailable);
                }
                let instant = instant.ok_or(StoreError::Unavailable)?;
                // Once the exact edition is proven, a subsequent wrapper
                // outside this receipt prefix cannot improve its first proof.
                // Check its wrapper digest only after the independent
                // identities and receipt clocks agree on that exclusion.
                if clock == ReportClock::Public
                    && seen.contains(saved.payload_sha256.as_str())
                    && Tai::from_utc(received_at).is_some_and(|at| at > cutoff)
                {
                    continue;
                }
                if !row.get::<_, bool>(16)? {
                    return Err(StoreError::Unavailable);
                }
                if clock == ReportClock::Public
                    && gcn::public_capture(tx, &capture.operation, &capture.hash, received_at, doc)?
                        .is_none()
                {
                    continue;
                }
                // Every relevant binding must agree before a repeated wrapper
                // can be discarded. Only the first proven one needs its bytes.
                if seen.insert(saved.payload_sha256.as_str()) {
                    selected.push((instant, capture));
                }
            }
        }
        // A later wrapper hash, receipt sequence or database row id must
        // never decide a tie between simultaneously released editions.
        selected.sort_unstable_by(|(a, x), (b, y)| {
            a.cmp(b).then_with(|| {
                x.document
                    .as_ref()
                    .map(|d| &d.payload_sha256)
                    .cmp(&y.document.as_ref().map(|d| &d.payload_sha256))
            })
        });
        Ok(selected.into_iter().map(|(_, c)| c).collect())
    }

    // Both sides use their own receipt clock. A damaged or missing later
    // delivery cannot affect this prefix, even when it repeated older bytes.
    pub(super) fn verify_prefix(&self, revision: &str, cutoff: UtcTime) -> Result<()> {
        let changed = self
            .db
            .prepare(
                "WITH RECURSIVE ancestry(handle) AS (
                SELECT ?1 UNION SELECT base FROM revisions JOIN ancestry USING(handle)
                WHERE base IS NOT NULL
             ), expected AS (
                SELECT operation, received_at, request, sha256, payload_sha256
                FROM report_origins JOIN ancestry ON origin=handle WHERE received_at<=?2
             ), actual AS (
                SELECT m.operation, r.received_at, r.request, r.sha256, v.payload_sha256
                FROM members m JOIN receipts r USING(operation)
                LEFT JOIN deliveries d USING(operation) LEFT JOIN versions v USING(version)
                WHERE m.revision=?1 AND r.received_at<=?2
             )
             SELECT 1 WHERE EXISTS(SELECT 1 FROM report_gaps WHERE revision=?1 AND unavailable_from<=?2)
                         OR EXISTS(SELECT * FROM expected EXCEPT SELECT * FROM actual)
                         OR EXISTS(SELECT * FROM actual EXCEPT SELECT * FROM expected)",
            )?
            .exists(params![revision, timestamp(cutoff)?])?;
        if changed {
            return Err(StoreError::Unavailable);
        }
        Ok(())
    }

    /// A historical selection, including an explicit pin of the current
    /// revision, never reads a head pointer or exposes acknowledgement state.
    pub fn events_at(
        &self,
        revision: &str,
        cutoff: UtcTime,
        pin: Option<LookupPin<'_>>,
        filter: &EventFilter,
    ) -> Result<EventView> {
        self.events_on(revision, cutoff, ReportClock::Received, pin, filter)
    }

    pub fn events_on(
        &self,
        revision: &str,
        cutoff: UtcTime,
        clock: ReportClock,
        pin: Option<LookupPin<'_>>,
        filter: &EventFilter,
    ) -> Result<EventView> {
        if !filter.valid() {
            return Err(StoreError::InvalidRecord);
        }
        if !handle(revision, 32)
            || pin.is_some_and(|p| {
                !handle(p.revision, 32) || !handle(p.handle, 32) || !handle(p.report_sha256, 64)
            })
        {
            return Err(StoreError::UnknownRevision);
        }
        if clock == ReportClock::Received {
            self.verify_prefix(revision, cutoff)?;
            if let Some(pin) = pin
                && pin.revision != revision
            {
                self.verify_prefix(pin.revision, cutoff)?;
            }
        }
        let (assessed, scopes) = self.assessed_with_scopes(revision, cutoff, clock, pin)?;
        let event_index = events::index(
            &assessed.view.cases.reports,
            &scopes,
            &assessed.assessment,
            filter,
        );
        Ok(EventView {
            assessed,
            event_index,
            visit: None,
        })
    }

    /// The head and bookmark come from the same SQLite snapshot. A concurrent
    /// publication cannot insert its bookmark into this older response.
    pub fn latest_events(&self, filter: &EventFilter) -> Result<Option<EventView>> {
        self.review_events(filter, None)
    }

    /// Restore the report publication the user actually saw. A visit belongs
    /// to this view only while it is still the current publication.
    pub fn resume_event_review(&self, revision: &str, filter: &EventFilter) -> Result<EventView> {
        match self.review_events(filter, Some(revision))? {
            Some(view) => Ok(view),
            None => self.complete_events(revision, filter),
        }
    }

    pub(super) fn complete_cutoff(&self, revision: &str) -> Result<UtcTime> {
        if !handle(revision, 32)
            || !self
                .db
                .prepare("SELECT 1 FROM revisions WHERE handle=?")?
                .exists([revision])?
        {
            return Err(StoreError::UnknownRevision);
        }
        // A complete pin cannot end before any independent origin, even
        // if its member list and saved evaluation lost the same suffix.
        let cutoff: String = self
            .db
            .query_row(
                "WITH RECURSIVE ancestry(handle) AS (
                   SELECT ?1 UNION SELECT base FROM revisions JOIN ancestry USING(handle)
                   WHERE base IS NOT NULL
                 )
                 SELECT cutoff FROM revisions WHERE handle=?1 AND cutoff=(
               SELECT max(received_at) FROM members JOIN receipts USING(operation)
               WHERE revision=revisions.handle)
                 AND NOT EXISTS (SELECT 1 FROM report_gaps WHERE revision=?1)
                 AND NOT EXISTS (SELECT 1 FROM report_origins JOIN ancestry ON origin=handle
                                 WHERE received_at>revisions.cutoff)",
                [revision],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StoreError::Unavailable)?;
        cutoff.parse().map_err(|_| StoreError::InvalidRecord)
    }

    /// Verify the entire pinned publication before using its receipt boundary.
    /// Explicit earlier cutoffs must instead call events_at directly.
    pub fn complete_events(&self, revision: &str, filter: &EventFilter) -> Result<EventView> {
        let view = self.events_at(revision, self.complete_cutoff(revision)?, None, filter)?;
        // Recreate the complete report-only run with its pinned decoder and
        // compare it to the evaluation saved atomically with the membership.
        let evaluation = serde_json::to_value(&view.assessed.view.cases)?.to_string();
        if !self
            .db
            .prepare("SELECT 1 FROM revisions WHERE handle=? AND evaluation=?")?
            .exists(params![revision, evaluation])?
        {
            return Err(StoreError::Unavailable);
        }
        Ok(view)
    }

    fn review_events(
        &self,
        filter: &EventFilter,
        expected: Option<&str>,
    ) -> Result<Option<EventView>> {
        if !filter.valid() {
            return Err(StoreError::InvalidRecord);
        }
        let tx = self.db.unchecked_transaction()?;
        let pair: Option<(String, Option<String>, Option<String>)> = tx
            .query_row(
                "SELECT p.revision, v.revision, v.membership_sha256 FROM publication p
             LEFT JOIN report_visit v USING(singleton)
             WHERE p.singleton=1 AND (?1 IS NULL OR p.revision=?1)",
                [expected],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((revision, bookmark, expected_members)) = pair else {
            return Ok(None);
        };
        // Check the published receipt set in the same read snapshot as its
        // pointer. A concurrent import may legitimately enlarge both later.
        if tx
            .prepare(
                "SELECT 1 FROM receipts r WHERE r.state='published' AND NOT EXISTS (
               SELECT 1 FROM members m WHERE m.revision=?1 AND m.operation=r.operation)
             UNION ALL
             SELECT 1 FROM members m LEFT JOIN receipts r USING(operation)
             WHERE m.revision=?1 AND r.state IS NOT 'published'",
            )?
            .exists([&revision])?
            || bookmark
                .as_deref()
                .map(|id| membership(&tx, id))
                .transpose()?
                != expected_members
        {
            return Err(StoreError::Unavailable);
        }
        tx.commit()?;
        let mut current = self.complete_events(&revision, filter)?;
        if current.event_index.limited {
            return Ok(Some(current));
        }
        let changes = match bookmark.as_deref() {
            Some(id) if id == revision => vec![],
            Some(id) => {
                if self.db.prepare(
                    "SELECT 1 FROM members prior WHERE prior.revision=?1 AND NOT EXISTS (
                     SELECT 1 FROM members here WHERE here.revision=?2 AND here.operation=prior.operation)"
                )?.exists(params![id, revision])? {
                    return Err(StoreError::Unavailable);
                }
                let previous = self.complete_events(id, &EventFilter::default())?;
                if previous.event_index.limited {
                    return Ok(Some(current));
                }
                events::changes(current.publication(), Some(previous.publication()))
            }
            None => events::changes(current.publication(), None),
        };
        current.visit = Some(Visit {
            previous_revision: bookmark,
            changes,
        });
        Ok(Some(current))
    }

    /// Explicit action on a complete report-only review. Reverify outside the
    /// writer lock, then compare and set in one short immediate transaction.
    pub fn acknowledge_events(&mut self, revision: &str) -> Result<()> {
        if !handle(revision, 32) {
            return Err(StoreError::UnknownRevision);
        }
        let review = self
            .review_events(&EventFilter::default(), Some(revision))?
            .ok_or(StoreError::UnknownRevision)?;
        if review.visit.is_none() {
            return Err(StoreError::EvaluationTooLarge);
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if head(&tx)?.as_deref() != Some(revision) {
            return Err(StoreError::UnknownRevision);
        }
        tx.execute(
            "INSERT INTO report_visit VALUES(1, ?, ?)
             ON CONFLICT(singleton) DO UPDATE SET revision=excluded.revision,
               membership_sha256=excluded.membership_sha256
             WHERE revision<>excluded.revision",
            params![revision, membership(&tx, revision)?],
        )?;
        tx.commit()?;
        Ok(())
    }
}
