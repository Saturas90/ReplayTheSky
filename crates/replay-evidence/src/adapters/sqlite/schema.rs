use super::digest;
use crate::app::{Profile, Result, StoreError};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::path::Path;

pub(super) const MIGRATIONS: [&str; 4] = [
    include_str!("001-capture.sql"),
    include_str!("002-publication.sql"),
    include_str!("003-gcn.sql"),
    include_str!("004-visit.sql"),
];
pub(super) const CURRENT: usize = MIGRATIONS.len();

type Entry = (String, String, String, Option<String>);

fn catalog(db: &Connection) -> Result<Vec<Entry>> {
    let mut statement =
        db.prepare("SELECT type, name, tbl_name, sql FROM sqlite_schema ORDER BY type, name")?;
    Ok(statement
        .query_map([], |row| {
            let ddl = row
                .get::<_, Option<String>>(3)?
                .map(|sql| sql.replace("\r\n", "\n"));
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, ddl))
        })?
        .collect::<rusqlite::Result<_>>()?)
}

fn check(db: &Connection, migrations: &[&str], profile: &Profile) -> Result<()> {
    // A matching ledger alone cannot detect an altered index, column or trigger.
    let reference = Connection::open_in_memory()?;
    for migration in migrations {
        reference.execute_batch(migration)?;
    }
    if catalog(db)? != catalog(&reference)? {
        return Err(StoreError::SchemaDrift);
    }
    if migrations.is_empty() {
        return Ok(());
    }
    let mut ledger = db.prepare("SELECT version, sha256 FROM migrations ORDER BY version")?;
    let actual = ledger
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let expected = migrations
        .iter()
        .enumerate()
        .map(|(i, sql)| (i as i64 + 1, checksum(sql)));
    if !actual.into_iter().eq(expected) {
        return Err(StoreError::SchemaDrift);
    }
    let matches: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM profile WHERE singleton=1
           AND extractor=? AND rule=? AND parameters=? AND mode=?)",
        params![
            profile.extractor,
            profile.rule,
            profile.parameters,
            profile.mode
        ],
        |row| row.get(0),
    )?;
    if !matches {
        return Err(StoreError::DifferentProfile);
    }
    Ok(())
}

// The same numbered SQL file may have CRLF in a Windows checkout.
fn checksum(sql: &str) -> String {
    digest(sql.replace("\r\n", "\n").as_bytes())
}

pub(super) fn open(path: &Path, profile: &Profile, target: usize) -> Result<Connection> {
    open_with(path, profile, &MIGRATIONS[..target])
}

/// A saved lookup must never create, initialize or migrate a database.
pub(super) fn existing(path: &Path, profile: &Profile, migrations: &[&str]) -> Result<Connection> {
    if !path.is_file() {
        return Err(StoreError::UnknownRevision);
    }
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.execute_batch("PRAGMA trusted_schema=OFF;")?;
    if db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))?
        != migrations.len() as i64
    {
        return Err(StoreError::SchemaDrift);
    }
    check(&db, migrations, profile)?;
    integrity(&db)?;
    Ok(db)
}

fn integrity(db: &Connection) -> Result<()> {
    if db.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))? != "ok"
        || db.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err(StoreError::Database);
    }
    Ok(())
}

pub(super) fn open_with(path: &Path, profile: &Profile, migrations: &[&str]) -> Result<Connection> {
    let target = migrations.len();
    let mut db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
         PRAGMA trusted_schema=OFF;
         PRAGMA synchronous=FULL;",
    )?;
    if !db.query_row("PRAGMA foreign_keys", [], |row| row.get::<_, bool>(0))? {
        return Err(StoreError::Database);
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = tx.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))?;
    if !(0..=target as i64).contains(&version) {
        return Err(StoreError::SchemaDrift);
    }
    let version = version as usize;
    check(&tx, &migrations[..version], profile)?;
    for (index, sql) in migrations.iter().enumerate().skip(version) {
        tx.execute_batch(sql)?;
        #[cfg(test)]
        super::tests::checkpoint("mid-migration");
        if index == 0 {
            tx.execute(
                "INSERT INTO profile VALUES (1, ?, ?, ?, ?)",
                params![
                    profile.extractor,
                    profile.rule,
                    profile.parameters,
                    profile.mode
                ],
            )?;
        }
        tx.execute(
            "INSERT INTO migrations VALUES (?, ?)",
            params![index as i64 + 1, checksum(sql)],
        )?;
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
    }
    if version != target {
        check(&tx, migrations, profile)?;
    }
    integrity(&tx)?;
    tx.commit()?;
    Ok(db)
}
