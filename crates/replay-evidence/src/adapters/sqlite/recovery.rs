//! Offline workspace recovery. The caller must stop writers and eviction
//! for the entire operation and use private, local directories. The two
//! databases do not share a transaction. No recovery operation opens a
//! workspace for writing, migrates it, resumes an import or switches stores.
use super::{
    Circulars, SqliteStore, digest, events, facts, files, gcn, head, schema, sync, timestamp,
};
use crate::app::{Pipeline, Profile, Repository, Result, StoreError, gcn::Mode};
use crate::core::{Delivery, Request};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension,
    backup::{Backup, StepResult},
    params,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const REPORTS: &str = "evidence.sqlite3";
const LOOKUPS: &str = "fink.sqlite3";
const MANIFEST: &str = "manifest.json";

/// Publish a new generation under an exclusively created parent directory.
pub fn backup(workspace: &Path, generation: &Path) -> Result<()> {
    transfer(workspace, generation, Action::Backup)
}

/// Only the final workspace child is a completed restore. Preserve the
/// generation, any interrupted output and all existing workspaces.
pub fn restore(generation: &Path, destination: &Path) -> Result<()> {
    directory(generation)?;
    let snapshot = generation.join("snapshot");
    directory(&snapshot)?;
    file(&snapshot.join(MANIFEST))?;
    transfer(&snapshot, destination, Action::Restore)
}

#[derive(Clone, Copy)]
enum Action {
    Backup,
    Restore,
}

#[derive(Serialize)]
struct Database {
    schema: usize,
    sha256: String,
}

#[derive(Serialize)]
struct Manifest {
    format: u8,
    software: &'static str,
    source_sha256: &'static str,
    profile: &'static str,
    revision: Option<String>,
    evidence: Database,
    fink: Option<Database>,
    blobs: BTreeSet<String>,
}

fn directory(path: &Path) -> Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(StoreError::Filesystem);
    }
    Ok(())
}

fn present(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn file(path: &Path) -> Result<File> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(StoreError::Filesystem);
    }
    Ok(File::open(path)?)
}

// Use the existing, clean rollback-journal format. A hot journal needs
// normal workspace recovery first. Even a read-only WAL connection can
// create sidecars, and a raw restore must never apply an unlisted journal.
fn database(root: &Path, name: &str) -> Result<Option<PathBuf>> {
    for suffix in ["-journal", "-wal", "-shm"] {
        if present(&root.join(format!("{name}{suffix}")))? {
            return Err(StoreError::Database);
        }
    }
    let path = root.join(name);
    if !present(&path)? {
        return Ok(None);
    }
    let mut header = [0; 20];
    file(&path)?.read_exact(&mut header)?;
    if &header[..16] != b"SQLite format 3\0" || header[18..] != [1, 1] {
        return Err(StoreError::Database);
    }
    Ok(Some(path))
}

fn reports(path: &Path) -> Result<(Connection, Profile)> {
    let open = |profile| {
        let db = schema::existing(path, &profile, &schema::MIGRATIONS)?;
        Ok((db, profile))
    };
    match open(Circulars::PROFILE) {
        Err(StoreError::DifferentProfile) => open(gcn::receipt_profile(Mode::Synthetic)),
        result => result,
    }
}

fn lookups(path: &Path) -> Result<Connection> {
    schema::existing(path, &sync::PROFILE, &sync::MIGRATIONS)
}

// SQLite backup may update header counters. Hash the resulting database
// and restore those exact bytes, never the source file's previous identity.
fn copy_database(
    action: Action,
    source: &Path,
    target: &Path,
    schema: usize,
    open: impl FnOnce(&Path) -> Result<Connection>,
) -> Result<Database> {
    let mut output = File::create_new(target)?;
    match action {
        Action::Backup => {
            drop(output);
            let input = open(source)?;
            let mut db = Connection::open_with_flags(
                target,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
            )?;
            if Backup::new(&input, &mut db)?.step(-1)? != StepResult::Done {
                return Err(StoreError::Database);
            }
            db.close().map_err(|_| StoreError::Database)?;
        }
        Action::Restore => {
            io::copy(&mut file(source)?, &mut output)?;
            output.sync_all()?;
        }
    }
    let mut hash = Sha256::new();
    io::copy(&mut file(target)?, &mut hash)?;
    Ok(Database {
        schema,
        sha256: format!("{:x}", hash.finalize()),
    })
}

fn stage(target: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(target)?;
    let parent = absolute
        .parent()
        .ok_or(StoreError::Filesystem)?
        .canonicalize()?;
    // Check resolved ancestors, including a target reached via an alias.
    // Never allocate inside the original store or an earlier generation.
    for ancestor in parent.ancestors() {
        let snapshot = ancestor.join("snapshot");
        if present(&ancestor.join(REPORTS))?
            || (present(&snapshot)?
                && fs::symlink_metadata(&snapshot)?.is_dir()
                && present(&snapshot.join(REPORTS))?)
        {
            return Err(StoreError::InvalidOperation);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(target)?;
        File::open(&parent)?.sync_all()?;
    }
    #[cfg(not(unix))]
    fs::create_dir(target)?;
    let partial = target.join(".partial");
    fs::create_dir(&partial)?;
    fs::create_dir(partial.join("blobs"))?;
    Ok(partial)
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut output = File::create_new(path)?;
    output.write_all(bytes)?;
    output.sync_all()?;
    Ok(())
}

fn compare(path: &Path, expected: &[u8]) -> Result<()> {
    let mut actual = Vec::new();
    file(path)?
        .take(expected.len() as u64 + 1)
        .read_to_end(&mut actual)?;
    if actual != expected {
        return Err(StoreError::Unavailable);
    }
    Ok(())
}

fn transfer(source: &Path, target: &Path, action: Action) -> Result<()> {
    directory(source)?;
    let input = source.join("blobs");
    directory(&input)?;
    let main = database(source, REPORTS)?.ok_or(StoreError::Database)?;
    let journal = database(source, LOOKUPS)?;
    // The Fink writer only creates its lock after opening the journal.
    // An unused workspace has neither. Never recreate the missing history.
    if matches!(action, Action::Backup) && journal.is_none() && present(&source.join("fink.lock"))?
    {
        return Err(StoreError::Unavailable);
    }
    let temp = stage(target)?;
    let evidence = copy_database(
        action,
        &main,
        &temp.join(REPORTS),
        schema::CURRENT,
        |path| Ok(reports(path)?.0),
    )?;
    let fink = journal
        .map(|path| {
            copy_database(
                action,
                &path,
                &temp.join(LOOKUPS),
                sync::MIGRATIONS.len(),
                lookups,
            )
        })
        .transpose()?;
    let manifest = inventory(&temp, &input, evidence, fink)?;
    // Generate the only accepted bytes from the checked databases, never
    // parse a file name or an allocation size supplied by the manifest.
    let bytes = serde_json::to_vec_pretty(&manifest)?;
    let output = match action {
        Action::Backup => {
            write(&temp.join(MANIFEST), &bytes)?;
            compare(&temp.join(MANIFEST), &bytes)?;
            "snapshot"
        }
        Action::Restore => {
            compare(&source.join(MANIFEST), &bytes)?;
            if manifest.fink.is_some() {
                // Preserve the evidence that a journal existed, without
                // importing a lock file or its contents from another store.
                write(&temp.join("fink.lock"), &[])?;
            }
            "workspace"
        }
    };
    #[cfg(unix)]
    {
        File::open(temp.join("blobs"))?.sync_all()?;
        File::open(&temp)?.sync_all()?;
    }
    #[cfg(test)]
    super::tests::checkpoint("before-recovery-publication");
    fs::rename(&temp, target.join(output))?;
    #[cfg(unix)]
    File::open(target)?.sync_all()?;
    Ok(())
}

fn inventory(
    root: &Path,
    input: &Path,
    evidence: Database,
    fink: Option<Database>,
) -> Result<Manifest> {
    let (db, profile) = reports(&root.join(REPORTS))?;
    let store = SqliteStore {
        db,
        dir: root.join("blobs"),
        pipeline: Circulars,
    };
    let mut blobs = BTreeSet::new();
    let mut retain = |hash: String, intent: bool| -> Result<()> {
        if blobs.contains(&hash) {
            return Ok(());
        }
        // A crash before publication leaves a retryable intent, not a
        // missing receipt. A corrupt file is never equivalent to absence.
        if intent && !present(&files::path(input, &hash)?)? {
            return Ok(());
        }
        let bytes = files::read(input, &hash)?;
        write(&files::path(&store.dir, &hash)?, &bytes)?;
        files::read(&store.dir, &hash)?;
        blobs.insert(hash);
        Ok(())
    };
    if let Some((hash, unrecorded)) = gcn::recovery_intent(&store.db, &profile)? {
        retain(hash, unrecorded)?;
    }
    // A missing file can return previously captured work to staging.
    // Only a first intent without any such witness may lack its bytes.
    let mut statement = store.db.prepare(
        "SELECT r.sha256, min(r.state='staging' AND d.operation IS NULL
                              AND c.operation IS NULL AND a.receipt IS NULL)
         FROM receipts r LEFT JOIN deliveries d USING(operation)
         LEFT JOIN contexts c USING(operation) LEFT JOIN gcn_attempts a ON a.receipt=r.operation
         WHERE r.retention='local' GROUP BY r.sha256",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        retain(row.get(0)?, row.get(1)?)?;
    }
    verify_deliveries(&store)?;
    let revision = verify_reports(&store)?;
    if fink.is_some() {
        sync::recovery_blobs(&store, &lookups(&root.join(LOOKUPS))?, |hash| {
            retain(hash, false)
        })?;
    }
    Ok(Manifest {
        format: 1,
        software: concat!(env!("CARGO_PKG_NAME"), "-", env!("CARGO_PKG_VERSION")),
        source_sha256: env!("REPLAY_SOURCE_SHA256"),
        profile: profile.mode,
        revision,
        evidence,
        fink,
        blobs,
    })
}

// Recovery needs the request and clock even before extraction. Check each
// committed delivery against its own bytes before replay coalesces repeats.
fn verify_deliveries(store: &SqliteStore<Circulars>) -> Result<()> {
    let mut receipts = store.db.prepare(
        "SELECT r.operation,r.request,r.received_at,r.sha256,r.state,r.provider,d.received_at
         FROM receipts r LEFT JOIN deliveries d USING(operation)
         WHERE r.state IN ('staging','captured','ready','published') OR d.operation IS NOT NULL",
    )?;
    let mut identity = store.db.prepare(
        "SELECT 1 FROM deliveries l JOIN documents d USING(document)
         JOIN versions v USING(document,version)
         WHERE l.operation=? AND d.provider='GCN' AND d.namespace='Circular' AND d.external_id=?
           AND v.identity_kind=? AND v.identity=? AND v.payload_sha256=?
           AND v.published_at IS ? AND v.edited_at IS ?",
    )?;
    let mut rows = receipts.query([])?;
    while let Some(row) = rows.next()? {
        let capture = super::Capture::row(row)?;
        let request: Request = serde_json::from_str(&capture.request)?;
        let at = capture
            .received_at
            .parse()
            .map_err(|_| StoreError::InvalidRecord)?;
        if timestamp(at)? != capture.received_at
            || matches!(request, Request::Circular(_)) != (row.get::<_, String>(5)? == "GCN")
        {
            return Err(StoreError::Unavailable);
        }
        let Some(delivered) = row.get::<_, Option<String>>(6)? else {
            if matches!(capture.state.as_str(), "ready" | "published") {
                return Err(StoreError::Unavailable);
            }
            // An unprocessed input may still be rejected during normal resume.
            continue;
        };
        if delivered != capture.received_at {
            return Err(StoreError::Unavailable);
        }
        let bytes = files::read(&store.dir, &capture.hash)?;
        let document = Circulars
            .extract(&Delivery {
                request,
                received_at: at,
                bytes: &bytes,
            })
            .map_err(|_| StoreError::Unavailable)?
            .document
            .ok_or(StoreError::Unavailable)?;
        let edited = document.edited_at.map(timestamp).transpose()?;
        let (kind, key) = facts::edition(document.version.as_deref(), edited.as_deref());
        if !identity.exists(params![
            capture.operation,
            document.number,
            kind,
            key,
            digest(&document.payload),
            document.published_at.map(timestamp).transpose()?,
            edited,
        ])? {
            return Err(StoreError::Unavailable);
        }
    }
    Ok(())
}

// Verify saved raw publications with the original extractor even outside
// the supported strict-clock interval. Never promote them to strict views.
fn verify_reports(store: &SqliteStore<Circulars>) -> Result<Option<String>> {
    let db = &store.db;
    let latest = head(db)?;
    if db
        .prepare(
            "WITH RECURSIVE chain(handle) AS (
           SELECT revision FROM publication UNION
           SELECT base FROM revisions JOIN chain USING(handle) WHERE base IS NOT NULL
         )
         SELECT 1 FROM revisions WHERE handle NOT IN chain
            OR NOT EXISTS(SELECT 1 FROM revisions WHERE base IS NULL)
         UNION ALL SELECT 1 FROM receipts r WHERE (state='published') <> EXISTS(
           SELECT 1 FROM members WHERE revision=? AND operation=r.operation)
         UNION ALL SELECT 1 FROM members JOIN receipts USING(operation) WHERE state<>'published'",
        )?
        .exists([&latest])?
    {
        return Err(StoreError::Unavailable);
    }
    let visit: Option<(String, String)> = db
        .query_row(
            "SELECT revision,membership_sha256 FROM report_visit",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((pin, expected)) = visit
        && events::membership(db, &pin)? != expected
    {
        return Err(StoreError::Unavailable);
    }
    let mut statement = db.prepare("SELECT handle,evaluation FROM revisions")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let pin: String = row.get(0)?;
        let at = store.complete_cutoff(&pin)?;
        store.verify_prefix(&pin, at)?;
        let run = Circulars.evaluate(&store.read(&pin, at)?, at)?;
        if serde_json::to_string(&run.evaluation)? != row.get::<_, String>(1)? {
            return Err(StoreError::Unavailable);
        }
    }
    Ok(latest)
}
