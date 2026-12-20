//! A pinned read has no access to the visit. The separate latest-only
//! operation compares two complete, immutable report publications.
use super::{Assessed, Circulars, LookupPin, SqliteStore, digest, head, timestamp};
use crate::app::{Result, StoreError};
use crate::core::{
    UtcTime,
    events::{self, Change, EventFilter, EventIndex, Publication},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;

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
fn membership(db: &Connection, revision: &str) -> Result<String> {
    let operations: String = db.query_row(
        "SELECT json_group_array(operation ORDER BY operation) FROM members WHERE revision=?",
        [revision],
        |row| row.get(0),
    )?;
    Ok(digest(operations.as_bytes()))
}

impl SqliteStore<Circulars> {
    // Both sides use their own receipt clock. A damaged or missing later
    // delivery cannot affect this prefix, even when it repeated older bytes.
    fn verify_prefix(&self, revision: &str, cutoff: UtcTime) -> Result<()> {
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
        let (assessed, scopes) = self.assessed_with_scopes(revision, cutoff, pin)?;
        self.verify_prefix(revision, cutoff)?;
        if let Some(pin) = pin
            && pin.revision != revision
        {
            self.verify_prefix(pin.revision, cutoff)?;
        }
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

    /// Verify the entire pinned publication before using its receipt boundary.
    /// Explicit earlier cutoffs must instead call events_at directly.
    pub fn complete_events(&self, revision: &str, filter: &EventFilter) -> Result<EventView> {
        if !handle(revision, 32)
            || !self
                .db
                .prepare("SELECT 1 FROM revisions WHERE handle=?")?
                .exists([revision])?
        {
            return Err(StoreError::UnknownRevision);
        }
        let cutoff: String = self
            .db
            .query_row(
                "SELECT cutoff FROM revisions WHERE handle=? AND cutoff=(
               SELECT max(received_at) FROM members JOIN receipts USING(operation)
               WHERE revision=revisions.handle)",
                [revision],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StoreError::Unavailable)?;
        let view = self.events_at(
            revision,
            cutoff.parse().map_err(|_| StoreError::InvalidRecord)?,
            None,
            filter,
        )?;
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
