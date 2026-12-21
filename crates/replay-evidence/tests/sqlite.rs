use replay_evidence::adapters::{case_a, snapshot, sqlite::SqliteStore};
use replay_evidence::app::{Frozen, Repository, Retention, Status, StoreError};
use replay_evidence::core::correlation::evaluate;
use rusqlite::Connection;
use std::fs;
#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};

#[test]
fn pending_capture_never_changes_a_pinned_revision_even_with_an_earlier_clock() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Frozen)?;
        let schedule = case_a::pilot();
        let at = schedule[1].received_at;
        store.capture("refinement", &schedule[1], Retention::Local)?;
        assert_eq!(store.latest()?, None);
        let first = store.resume()?.ok_or("no revision after refinement")?;
        store.capture("late-arrival", &schedule[0], Retention::Local)?;
        drop(store);
        let mut store = SqliteStore::open(dir, Frozen)?;
        assert_eq!(store.latest()?.as_ref(), Some(&first));
        let second = store.resume()?.ok_or("no revision after late arrival")?;
        assert_ne!(first, second);
        assert_eq!(store.resume()?.as_ref(), Some(&second));
        assert_eq!(store.snapshot(&first, at)?, snapshot(&schedule[1..2], at)?);
        assert_eq!(store.snapshot(&second, at)?, snapshot(&schedule[..2], at)?);
        assert!(
            store
                .snapshot(&first, schedule[0].received_at)?
                .entries
                .is_empty()
        );
        assert!(store.snapshot("unknown", at).is_err());
        Ok(())
    })
}

#[test]
fn id1_crosses_the_sql_text_key_and_joins_without_rounding() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Frozen)?;
        let schedule = case_a::pilot();
        let expected = ["3367316265315015017", "3367316265315015018"];
        for (n, item) in schedule.iter().enumerate() {
            store.capture(&n.to_string(), item, Retention::Local)?;
        }
        let next = schedule.len().to_string();
        let mut other = schedule.into_iter().nth(3).ok_or("missing history")?;
        let adjacent = std::str::from_utf8(other.bytes)?.replace(expected[0], expected[1]);
        other.bytes = adjacent.as_bytes();
        store.capture(&next, &other, Retention::Local)?;
        let handle = store.resume()?.ok_or("no revision after adjacent IDs")?;
        let run = store.published_run(&handle)?;
        let db = Connection::open(dir.join("evidence.sqlite3"))?;
        let ids = db
            .prepare(
                "SELECT d.candid FROM candidates c JOIN detections d USING(detection)
         WHERE c.revision=? AND typeof(d.candid)='text' ORDER BY d.candid",
            )?
            .query_map([&handle], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(ids, expected);
        for (n, id) in ids.iter().enumerate() {
            assert_eq!(
                run["detections"][n]["key"]["candid"].as_str(),
                Some(id.as_str())
            );
        }
        assert_eq!(run["mentions"][0]["state"], "ambiguous");
        Ok(())
    })
}

#[test]
fn complete_replay_survives_reordering_retries_and_every_receipt_boundary() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Frozen)?;
        let schedule = case_a::two_epochs();
        for (i, d) in schedule.iter().enumerate().rev() {
            store.capture(&i.to_string(), d, Retention::Local)?;
        }
        let pinned = store.resume()?.ok_or("no revision after initial replay")?;
        store.capture("0", &schedule[0], Retention::Local)?;
        assert_eq!(store.resume()?.as_ref(), Some(&pinned));
        assert_eq!(
            store.capture("0", &schedule[1], Retention::Local),
            Err(StoreError::InvalidOperation)
        );
        store.capture("repeat", &schedule[0], Retention::Local)?;
        let next = store.resume()?.ok_or("no revision after repeat")?;
        drop(store);
        let store = SqliteStore::open(dir, Frozen)?;
        for item in &schedule {
            for at in [
                item.received_at - chrono::TimeDelta::nanoseconds(1),
                item.received_at,
            ] {
                let expected = snapshot(&schedule, at)?;
                let actual = store.snapshot(&next, at)?;
                assert_eq!(actual, expected);
                assert_eq!(evaluate(&actual), evaluate(&expected));
            }
        }
        let last = schedule
            .last()
            .ok_or("empty two-epoch schedule")?
            .received_at;
        assert_eq!(store.read(&pinned, last)?.len(), schedule.len());
        assert_eq!(store.read(&next, last)?.len(), schedule.len() + 1);
        let expected = snapshot(&schedule, last)?;
        assert_eq!(
            store.published_run(&next)?,
            serde_json::json!(evaluate(&expected))
        );
        assert_eq!(store.published_run(&pinned)?, store.published_run(&next)?);
        Ok(())
    })
}

#[test]
fn a_missing_or_corrupt_file_never_leaks_into_a_view_or_blocks_an_earlier_prefix() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Frozen)?;
        let schedule = case_a::pilot();
        store.capture("first", &schedule[0], Retention::Local)?;
        let old = store.resume()?.ok_or("no revision after first capture")?;
        store.capture("later", &schedule[1], Retention::Local)?;
        let new = store.resume()?.ok_or("no revision after later capture")?;
        let at = schedule[1].received_at;
        let inputs = store.read(&new, at)?;
        let file = dir.join("blobs").join(&inputs[1].sha256);
        drop(store);
        fs::remove_file(&file)?;
        for missing in [true, false] {
            if !missing {
                fs::write(&file, schedule[0].bytes)?;
            }
            let mut store = SqliteStore::open(dir, Frozen)?;
            assert_eq!(store.status("later")?, Status::Unavailable);
            assert_eq!(store.resume(), Err(StoreError::Unavailable));
            assert_eq!(store.published_run(&new), Err(StoreError::Unavailable));
            assert_eq!(store.snapshot(&new, at), Err(StoreError::Unavailable));
            assert_eq!(
                store.snapshot(&new, schedule[0].received_at)?,
                snapshot(&schedule[..1], schedule[0].received_at)?
            );
            assert_eq!(store.snapshot(&old, at)?.entries.len(), 1);
        }
        let mut store = SqliteStore::open(dir, Frozen)?;
        store.capture("reacquired", &schedule[1], Retention::Local)?;
        let restored = store.resume()?.ok_or("no revision after reacquired file")?;
        assert_eq!(store.read(&restored, at)?.len(), 3);
        assert_eq!(store.snapshot(&new, at)?, snapshot(&schedule[..2], at)?);
        Ok(())
    })
}

#[test]
fn forbidden_oversized_and_quarantined_input_is_never_published() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Frozen)?;
        let mut delivery = case_a::pilot().remove(0);
        let original = delivery.bytes;
        store.capture("private", &delivery, Retention::ReferenceOnly)?;
        let oversized = vec![b'x'; 5 * 1024 * 1024 + 1];
        for (id, bytes) in [("empty", b"".as_slice()), ("large", oversized.as_slice())] {
            delivery.bytes = bytes;
            store.capture(id, &delivery, Retention::Local)?;
        }
        assert_eq!(store.status("private")?, Status::Restricted);
        assert_eq!(store.status("empty")?, Status::Rejected("Empty".into()));
        assert_eq!(store.status("large")?, Status::Rejected("TooLarge".into()));
        assert_eq!(fs::read_dir(dir.join("blobs"))?.count(), 0);
        delivery.bytes = br#"{"secret":"never-in-diagnostics"}"#;
        store.capture("bad", &delivery, Retention::Local)?;
        assert_eq!(store.resume()?, None);
        assert_eq!(
            store.status("bad")?,
            Status::Rejected("InvalidEvidence".into())
        );
        let mut pilot = case_a::pilot().into_iter();
        let report = pilot.nth(1).ok_or("missing refined report")?;
        let history = pilot.nth(1).ok_or("missing history")?;
        for (id, mut item, instant) in [
            ("bad-report", report, "2026-03-22T04:32:32.742Z"),
            ("bad-row", history, "2026-03-22T07:35:25.002222720Z"),
        ] {
            let bytes = std::str::from_utf8(item.bytes)?.replace(instant, "-0001-01-01T00:00:00Z");
            item.bytes = bytes.as_bytes();
            store.capture(id, &item, Retention::Local)?;
        }
        delivery.bytes = original;
        store.capture("good", &delivery, Retention::Local)?;
        let revision = store.resume()?.ok_or("no revision after valid control")?;
        assert_eq!(store.resume()?.as_ref(), Some(&revision));
        for id in ["bad-report", "bad-row"] {
            assert_eq!(
                store.status(id)?,
                Status::Rejected("InvalidEvidence".into())
            );
        }
        let db = Connection::open(dir.join("evidence.sqlite3"))?;
        let remaining: i64 = db.query_row(
        "SELECT (SELECT count(*) FROM documents)+(SELECT count(*) FROM contexts)+(SELECT count(*) FROM objects)",
        [],|row| row.get(0)
    )?;
        assert_eq!(remaining, 1);
        assert_eq!(store.read(&revision, delivery.received_at)?.len(), 1);
        assert_eq!(store.status("good")?, Status::Published);
        Ok(())
    })
}

#[test]
fn opening_fails_closed_on_ledger_or_catalog_drift_and_newer_schemas() -> TestResult {
    for change in [
        "UPDATE migrations SET sha256='wrong' WHERE version=1",
        "DELETE FROM migrations WHERE version=2",
        "DROP INDEX availability",
        "ALTER TABLE receipts ADD COLUMN altered TEXT",
        "PRAGMA user_version=5",
        "PRAGMA user_version=0",
    ] {
        with_scratch(|dir| {
            drop(SqliteStore::open(dir, Frozen)?);
            let db = Connection::open(dir.join("evidence.sqlite3"))?;
            db.execute_batch(change)?;
            drop(db);
            assert!(
                matches!(SqliteStore::open(dir, Frozen), Err(StoreError::SchemaDrift)),
                "{change}"
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn cleanup_failure_does_not_replace_a_returned_error() {
    let result: TestResult = with_scratch(|dir| {
        // Removing the empty test directory now forces cleanup to fail later.
        fs::remove_dir(dir)?;
        Err("original test error".into())
    });
    assert_eq!(
        result.map_err(|error| error.to_string()),
        Err("original test error".into())
    );
}
