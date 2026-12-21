use super::{digest, timestamp};
use crate::app::{CandidateEdge, Document, Extraction, Input, Result, StoreError};
use rusqlite::{Connection, OptionalExtension, params};

pub(super) fn edition<'a>(
    token: Option<&'a str>,
    edited: Option<&'a str>,
) -> (&'static str, &'a str) {
    match (token, edited) {
        (Some(token), _) => ("token", token),
        (None, Some(edit)) => ("edit", edit),
        (None, None) => ("unordered", ""),
    }
}

fn document(db: &Connection, input: &Input, report: Document) -> Result<()> {
    if report.number.is_empty()
        || !report.number.bytes().all(|b| b.is_ascii_digit())
        || report.version.as_deref() == Some("")
        || report.payload.is_empty()
        || report
            .published_at
            .zip(report.edited_at)
            .is_some_and(|(published, edited)| published > edited)
    {
        return Err(StoreError::InvalidRecord);
    }
    db.execute(
        "INSERT INTO documents(provider,namespace,external_id) VALUES('GCN','Circular',?)
         ON CONFLICT DO NOTHING",
        [&report.number],
    )?;
    let doc: i64 = db.query_row(
        "SELECT document FROM documents WHERE provider='GCN' AND namespace='Circular' AND external_id=?",
        [&report.number], |r| r.get(0),
    )?;
    let published = report.published_at.map(timestamp).transpose()?;
    let edited = report.edited_at.map(timestamp).transpose()?;
    let (kind, identity) = edition(report.version.as_deref(), edited.as_deref());
    let hash = digest(&report.payload);
    let inserted = db.execute(
        "INSERT INTO versions(document,identity_kind,identity,payload_sha256,published_at,edited_at)
         VALUES(?,?,?,?,?,?) ON CONFLICT DO NOTHING",
        params![doc, kind, identity, hash, published, edited],
    )?;
    let version: i64 = db.query_row(
        "SELECT version FROM versions WHERE document=? AND identity_kind=? AND identity=?
         AND payload_sha256=? AND published_at IS ? AND edited_at IS ?",
        params![doc, kind, identity, hash, published, edited],
        |r| r.get(0),
    )?;
    db.execute(
        "INSERT INTO deliveries VALUES(?,?,?,?)",
        params![input.operation, doc, version, timestamp(input.received_at)?],
    )?;
    if inserted == 0 {
        return Ok(());
    }
    for claim in report.claims {
        if let Some(key) = &claim.event {
            db.execute(
                "INSERT INTO events(discussion_key) VALUES(?) ON CONFLICT DO NOTHING",
                [key],
            )?;
        }
        db.execute(
            "INSERT INTO claims SELECT ?, ?, ?, (SELECT event FROM events WHERE discussion_key=?), ?",
            params![version,claim.pointer,claim.interpretation,claim.event,claim.detail.to_string()],
        )?;
    }
    Ok(())
}

pub(super) fn save(db: &Connection, input: &Input, facts: Extraction) -> Result<()> {
    if let Some(report) = facts.document {
        document(db, input, report)?;
    }
    if let Some(context) = facts.context {
        db.execute(
            "INSERT INTO contexts VALUES(?,?)",
            params![input.operation, context.to_string()],
        )?;
    }
    for row in facts.observations {
        if row.object_id.is_empty()
            || row.candid.is_empty()
            || !row.candid.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(StoreError::InvalidRecord);
        }
        db.execute(
            "INSERT INTO objects(provider,external_id) VALUES('ZTF',?) ON CONFLICT DO NOTHING",
            [&row.object_id],
        )?;
        let object: i64 = db.query_row(
            "SELECT object FROM objects WHERE provider='ZTF' AND external_id=?",
            [&row.object_id],
            |r| r.get(0),
        )?;
        db.execute(
            "INSERT INTO detections(object,candid) VALUES(?,?) ON CONFLICT DO NOTHING",
            params![object, row.candid],
        )?;
        db.execute(
            "INSERT INTO observations SELECT ?, ?,
              (SELECT detection FROM detections WHERE object=? AND candid=?), ?, ?",
            params![
                input.operation,
                row.pointer,
                object,
                row.candid,
                timestamp(row.observed_at)?,
                row.detail.to_string()
            ],
        )?;
    }
    Ok(())
}

pub(super) fn edges(db: &Connection, handle: &str, edges: &[CandidateEdge]) -> Result<()> {
    db.execute(
        "INSERT INTO run_events SELECT DISTINCT ?, c.event FROM members m
         JOIN deliveries d USING(operation) JOIN claims c USING(version)
         WHERE m.revision=? AND c.event IS NOT NULL",
        [handle, handle],
    )?;
    db.execute(
        "INSERT INTO run_detections SELECT DISTINCT ?, o.detection FROM members m
         JOIN observations o USING(operation) WHERE m.revision=?",
        [handle, handle],
    )?;
    for edge in edges {
        let (event, detection): (i64,i64) = db.query_row(
            "SELECT e.event, d.detection FROM events e, detections d JOIN objects o USING(object)
             WHERE e.discussion_key=? AND o.provider='ZTF' AND o.external_id=? AND d.candid=?",
            params![edge.event, edge.object_id, edge.candid], |row| Ok((row.get(0)?,row.get(1)?)),
        ).optional()?.ok_or(StoreError::InvalidRecord)?;
        if edge.evidence.is_empty() {
            return Err(StoreError::InvalidRecord);
        }
        db.execute(
            "INSERT INTO candidates VALUES(?,?,?,?,?)",
            params![
                handle,
                detection,
                event,
                edge.assessment,
                edge.detail.to_string()
            ],
        )?;
        for (operation, role) in &edge.evidence {
            db.execute(
                "INSERT INTO evidence VALUES(?,?,?,?,?)",
                params![handle, detection, event, operation, format!("{role:?}")],
            )?;
        }
    }
    Ok(())
}
