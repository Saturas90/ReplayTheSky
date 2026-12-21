use replay_evidence::adapters::{
    circulars::Circulars,
    sqlite::{
        SqliteStore,
        recovery::{backup, restore},
    },
};
use replay_evidence::app::{Repository, Retention, Status};
use replay_evidence::core::{Delivery, Request};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::fs;

#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};

const BODY: &[u8] = br#"{"circularId":42,"version":1}"#;

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn restores_local_work_at_each_file_boundary_without_collecting_other_bytes() -> TestResult {
    with_scratch(|dir| {
        let source = dir.join("source");
        let files = source.join("blobs");
        let mut store = SqliteStore::open_synthetic(&source)?;
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut delivery = Delivery {
            request: Request::Circular("local-file".into()),
            received_at: at,
            bytes: BODY,
        };
        let rejected = b"invalid JSON";
        let staged = br#"{"circularId":43}"#;
        let absent = br#"{"circularId":44}"#;
        let restricted = br#"{"circularId":45}"#;
        delivery.bytes = rejected;
        store.capture("rejected", &delivery, Retention::Local)?;
        store.resume()?;
        delivery.bytes = restricted;
        store.capture("restricted", &delivery, Retention::ReferenceOnly)?;
        for (name, data) in [("captured", BODY), ("staged", staged), ("intent", absent)] {
            delivery.bytes = data;
            store.capture(name, &delivery, Retention::Local)?;
        }
        drop(store);
        let db = Connection::open(source.join("evidence.sqlite3"))?;
        db.execute(
            "UPDATE receipts SET state='staging' WHERE operation IN ('staged','intent')",
            [],
        )?;
        drop(db);
        fs::remove_file(files.join(hash(absent)))?;
        fs::write(files.join(hash(restricted)), restricted)?;
        fs::write(files.join(hash(b"orphan")), b"orphan")?;
        fs::write(source.join("secret"), b"secret")?;
        let generation = dir.join("generation");
        let copy = dir.join("copy");
        backup(&source, &generation)?;
        restore(&generation, &copy)?;
        let workspace = copy.join("workspace");
        for root in [&generation.join("snapshot"), &workspace] {
            assert_eq!(fs::read_dir(root.join("blobs"))?.count(), 3);
            for bytes in [BODY, staged, rejected] {
                assert_eq!(fs::read(root.join("blobs").join(hash(bytes)))?, bytes);
            }
            assert!(!root.join("secret").exists());
        }
        assert!(SqliteStore::open(&workspace, Circulars).is_err());
        let mut reopened = SqliteStore::open_synthetic(&workspace)?;
        assert_eq!(reopened.latest()?, None);
        assert_eq!(reopened.status("captured")?, Status::Pending);
        assert_eq!(reopened.status("restricted")?, Status::Restricted);
        let pin = reopened.resume()?.ok_or("lost pending reports")?;
        assert_eq!(reopened.read(&pin, at)?.len(), 2);
        assert_eq!(reopened.resume()?, Some(pin));
        assert_eq!(reopened.status("intent")?, Status::Unavailable);
        let db_path = source.join("evidence.sqlite3");
        let original = fs::read(&db_path)?;
        for (i, damage) in [
            "UPDATE receipts SET request='not-json' WHERE operation='captured'",
            "UPDATE receipts SET received_at='invalid' WHERE operation='staged'",
            "UPDATE receipts SET state='ready' WHERE operation='captured'",
        ]
        .iter()
        .enumerate()
        {
            Connection::open(&db_path)?.execute_batch(damage)?;
            let damaged = dir.join(format!("bad-pending-{i}"));
            assert!(backup(&source, &damaged).is_err(), "{damage}");
            assert!(!damaged.join("snapshot").exists());
            fs::write(&db_path, &original)?;
        }
        fs::remove_file(files.join(hash(BODY)))?;
        let incomplete = dir.join("damaged");
        assert!(backup(&source, &incomplete).is_err());
        assert!(!incomplete.join("snapshot").exists());
        assert!(restore(&incomplete, &dir.join("retry")).is_err());
        Ok(())
    })
}

#[test]
fn a_damaged_generation_cannot_publish_a_workspace_or_replace_an_earlier_copy() -> TestResult {
    with_scratch(|dir| {
        let source = dir.join("source");
        let backup_dir = dir.join("backup");
        let restored = dir.join("restored");
        let mut store = SqliteStore::open(&source, Circulars)?;
        store.import_circular("2026-03-22T01:00:00Z".parse()?, BODY, None)?;
        drop(store);
        backup(&source, &backup_dir)?;
        std::thread::scope(|scope| -> TestResult {
            let other = scope.spawn(|| restore(&backup_dir, &restored));
            let result = restore(&backup_dir, &restored);
            let concurrent = other.join().map_err(|_| "concurrent restore panicked")?;
            assert_ne!(concurrent.is_ok(), result.is_ok());
            Ok(())
        })?;
        for destination in [
            &source,
            &restored,
            &backup_dir,
            &backup_dir.join("nested"),
            &source.join("blobs/nested"),
        ] {
            assert!(restore(&backup_dir, destination).is_err());
            assert!(backup(&source, destination).is_err());
        }
        let snapshot = backup_dir.join("snapshot");
        let manifest = snapshot.join("manifest.json");
        let json = fs::read(&manifest)?;
        let mut inventory: serde_json::Value = serde_json::from_slice(&json)?;
        assert_eq!(
            inventory["evidence"]["sha256"],
            hash(&fs::read(snapshot.join("evidence.sqlite3"))?)
        );
        assert_eq!(inventory["blobs"], serde_json::json!([hash(BODY)]));
        let fingerprint = env!("REPLAY_SOURCE_SHA256");
        assert_eq!(inventory["source_sha256"], fingerprint);
        assert_eq!(fingerprint.len(), 64);
        for sidecar in ["evidence.sqlite3-journal", "fink.sqlite3-wal"] {
            let path = snapshot.join(sidecar);
            fs::write(&path, b"incomplete")?;
            assert!(restore(&backup_dir, &dir.join(sidecar)).is_err());
            assert_eq!(fs::read(&path)?, b"incomplete");
            fs::remove_file(path)?;
        }
        for (i, path) in [
            manifest,
            snapshot.join("blobs").join(hash(BODY)),
            snapshot.join("evidence.sqlite3"),
        ]
        .iter()
        .enumerate()
        {
            let bytes = fs::read(path)?;
            fs::remove_file(path)?;
            let target = dir.join(format!("missing-{i}"));
            assert!(restore(&backup_dir, &target).is_err());
            assert!(!target.join("workspace").exists());
            if i == 0 {
                let mismatch =
                    std::str::from_utf8(&bytes)?.replace(fingerprint, &hash(b"another build"));
                fs::write(path, mismatch)?;
                assert!(restore(&backup_dir, &dir.join("incompatible")).is_err());
                inventory["blobs"] = serde_json::json!(["../../secret"]);
                fs::write(path, serde_json::to_vec_pretty(&inventory)?)?;
            } else if i == 1 {
                fs::write(path, b"wrong bytes")?;
            } else {
                // A valid SQLite file and matching evidence can still belong to a different snapshot.
                fs::write(path, &bytes)?;
                Connection::open(path)?.execute("UPDATE revisions SET processed_at='later'", [])?;
            }
            let target = dir.join(format!("altered-{i}"));
            assert!(restore(&backup_dir, &target).is_err());
            assert!(!target.join("workspace").exists());
            fs::write(path, bytes)?;
        }
        assert_eq!(
            fs::read(restored.join("workspace/blobs").join(hash(BODY)))?,
            BODY
        );
        Ok(())
    })
}

#[test]
fn backup_refuses_database_drift_and_broken_historical_pins() -> TestResult {
    for damage in [
        "PRAGMA user_version=9",
        "UPDATE migrations SET sha256='wrong' WHERE version=1",
        "DROP INDEX work_queue",
        "UPDATE profile SET extractor='other'",
        "PRAGMA foreign_keys=OFF; INSERT INTO contexts VALUES('missing','{}')",
        "DELETE FROM members WHERE revision=(SELECT handle FROM revisions WHERE base IS NULL)",
        "UPDATE revisions SET evaluation='{}' WHERE base IS NULL",
        "UPDATE documents SET external_id='43'",
        "UPDATE documents SET namespace='other'",
        "UPDATE versions SET identity='2'",
        "UPDATE versions SET published_at='2026-03-22T00:00:00.000000000Z'",
        "UPDATE deliveries SET received_at='2026-03-22T00:00:00.000000000Z' WHERE rowid=2",
    ] {
        with_scratch(|dir| {
            let source = dir.join("source");
            let mut store = SqliteStore::open(&source, Circulars)?;
            let at = "2026-03-22T01:00:00Z".parse()?;
            for _ in 0..2 {
                store.import_circular(at, BODY, None)?;
            }
            drop(store);
            let path = source.join("evidence.sqlite3");
            Connection::open(&path)?.execute_batch(damage)?;
            let before = fs::read(&path)?;
            let target = dir.join("generation");
            assert!(backup(&source, &target).is_err(), "{damage}");
            assert!(!target.join("snapshot").exists());
            assert_eq!(fs::read(path)?, before);
            Ok(())
        })?;
    }
    Ok(())
}
