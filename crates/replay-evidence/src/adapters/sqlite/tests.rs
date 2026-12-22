use super::*;
use crate::adapters::{case_a, snapshot};
use crate::core::correlation::evaluate;
use std::cell::Cell;
use std::process::Command;

#[path = "../../../tests/support/database.rs"]
mod database;
use database::{TestResult, with_scratch};

const CRASH: &str = "REPLAY_TEST_INTERRUPTION";

pub(super) fn checkpoint(stage: &str) {
    if std::env::var(CRASH).as_deref() == Ok(stage) {
        // This is the disposable child. Do not unwind transaction guards or
        // close the SQLite connection. The next opener must recover its journal.
        std::process::exit(67);
    }
}

fn scalar(db: &Connection, sql: &str) -> rusqlite::Result<i64> {
    db.query_row(sql, [], |row| row.get(0))
}

#[test]
fn db1_interrupted_recovery_never_exposes_unfinished_output() -> TestResult {
    if std::env::var(CRASH).as_deref() == Ok("before-recovery-publication") {
        let root = std::env::current_dir()?;
        assert_eq!(
            root.parent()
                .ok_or("missing scratch parent")?
                .canonicalize()?,
            std::env::temp_dir().canonicalize()?
        );
        assert!(
            root.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("replay-db-"))
        );
        let generation = root.join("generation");
        if generation.exists() {
            recovery::restore(&generation, &root.join("interrupted-restore"))?;
        } else {
            recovery::backup(&root.join("source"), &root.join("interrupted-backup"))?;
        }
        panic!("child missed the recovery checkpoint");
    }
    with_scratch(|dir| {
        let source = dir.join("source");
        let mut store = SqliteStore::open(&source, Circulars)?;
        let pin = store
            .import_circular(
                "2026-03-22T01:00:00Z".parse()?,
                br#"{"circularId":42}"#,
                None,
            )?
            .revision
            .ok_or("missing pin")?;
        drop(store);
        let interrupt = || -> TestResult {
            let child = Command::new(std::env::current_exe()?)
                .args(["--exact", "adapters::sqlite::tests::db1_interrupted_recovery_never_exposes_unfinished_output"])
                .current_dir(dir)
                .env(CRASH, "before-recovery-publication")
                .output()?;
            assert_eq!(child.status.code(), Some(67), "{child:?}");
            Ok(())
        };
        interrupt()?;
        let generation = dir.join("generation");
        assert!(recovery::restore(&dir.join("interrupted-backup"), &dir.join("unusable")).is_err());
        recovery::backup(&source, &generation)?;
        interrupt()?;
        assert!(!dir.join("interrupted-restore/workspace").exists());
        recovery::restore(&generation, &dir.join("retry"))?;
        let retry = SqliteStore::open(dir.join("retry/workspace"), Circulars)?;
        assert_eq!(retry.latest()?, Some(pin));
        Ok(())
    })
}

#[test]
fn db1_interrupted_import() -> TestResult {
    let schedule = case_a::pilot();
    if std::env::var_os(CRASH).is_some() {
        let root = std::env::current_dir()?;
        assert_eq!(
            root.parent()
                .ok_or("missing scratch parent")?
                .canonicalize()?,
            std::env::temp_dir().canonicalize()?
        );
        assert!(
            root.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("replay-db-"))
        );
        let mut store = SqliteStore::open(".", Frozen)?;
        store.capture("history", &schedule[3], Retention::Local)?;
        store.resume()?;
        panic!("child missed the requested checkpoint");
    }

    for stage in [
        "after-file",
        "after-capture",
        "during-extraction",
        "before-switch",
        "mid-migration",
    ] {
        with_scratch(|dir| {
            let db_path = dir.join("evidence.sqlite3");
            let upgrade = stage == "mid-migration";
            let mut store = if upgrade {
                // The first real schema can capture receipts but cannot publish.
                let blobs = dir.join("blobs");
                fs::create_dir(&blobs)?;
                SqliteStore {
                    db: schema::open(&db_path, &Frozen::PROFILE, 1)?,
                    dir: blobs,
                    pipeline: Frozen,
                }
            } else {
                SqliteStore::open(dir, Frozen)?
            };
            for (i, d) in schedule[..3].iter().enumerate() {
                store.capture(&i.to_string(), d, Retention::Local)?;
            }
            let old = if upgrade {
                store.capture("history", &schedule[3], Retention::Local)?;
                None
            } else {
                store.resume()?
            };
            drop(store);
            let child = Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    "adapters::sqlite::tests::db1_interrupted_import",
                    "--nocapture",
                ])
                .current_dir(dir)
                .env(CRASH, stage)
                .output()?;
            assert_eq!(
                child.status.code(),
                Some(67),
                "{stage}: {}",
                String::from_utf8_lossy(&child.stderr)
            );
            if upgrade {
                let db = Connection::open(&db_path)?;
                assert_eq!(scalar(&db, "PRAGMA user_version")?, 1);
                assert_eq!(scalar(&db, "SELECT count(*) FROM migrations")?, 1);
                assert_eq!(
                    scalar(
                        &db,
                        "SELECT count(*) FROM sqlite_schema WHERE name='revisions'"
                    )?,
                    0
                );
            }

            let mut store = SqliteStore::open(dir, Frozen)?;
            assert_eq!(store.latest()?, old, "{stage}");
            let at = schedule[3].received_at;
            let before = snapshot(&schedule[..3], at)?;
            if let Some(first) = old.as_ref() {
                assert_eq!(store.snapshot(first, at)?, before);
            }
            let published = store
                .resume()?
                .ok_or_else(|| format!("no revision after {stage}"))?;
            drop(store);
            let mut store = SqliteStore::open(dir, Frozen)?;
            assert_eq!(store.resume()?.as_ref(), Some(&published), "{stage}");
            let expected = snapshot(&schedule[..4], at)?;
            assert_eq!(store.snapshot(&published, at)?, expected);
            assert_eq!(
                store.published_run(&published)?,
                serde_json::json!(evaluate(&expected))
            );
            if let Some(first) = old.as_ref() {
                assert_eq!(store.snapshot(first, at)?, before);
            }

            let db = &store.db;
            assert_eq!(scalar(db, "PRAGMA foreign_keys")?, 1);
            assert_eq!(
                scalar(db, "SELECT count(*) FROM pragma_foreign_key_check")?,
                0
            );
            assert_eq!(
                scalar(db, "SELECT count(*) FROM revisions")?,
                if upgrade { 1 } else { 2 }
            );
            assert_eq!(
                scalar(db, "SELECT count(*) FROM receipts WHERE state='published'")?,
                4
            );
            assert_eq!(scalar(db, "SELECT count(*) FROM observations")?, 1);
            assert_eq!(scalar(db, "SELECT count(*) FROM candidates")?, 1);
            assert_eq!(
                scalar(
                    db,
                    "SELECT count(*) FROM evidence e JOIN observations o USING(operation,detection)
             WHERE e.role='Measurement' AND o.pointer='/rows/0'"
                )?,
                1
            );
            assert_eq!(
                scalar(
                    db,
                    "SELECT count(*) FROM evidence e JOIN deliveries d USING(operation)
             JOIN claims c ON c.version=d.version AND c.event=e.event
             WHERE e.role='Position' AND c.pointer='/positions/0'"
                )?,
                1
            );
            Ok(())
        })?;
    }
    Ok(())
}

struct Interleaved<'a> {
    path: &'a Path,
    action: Cell<Option<Interruption>>,
}

enum Interruption {
    ConcurrentPublication,
    OversizedCone,
    FileLoss,
}

impl Pipeline for Interleaved<'_> {
    const PROFILE: Profile = Frozen::PROFILE;

    fn extract(&self, delivery: &Delivery<'_>) -> std::result::Result<Extraction, Rejection> {
        Frozen.extract(delivery)
    }

    fn evaluate(&self, inputs: &[Input], cutoff: UtcTime) -> Result<Run> {
        match self.action.take() {
            Some(Interruption::ConcurrentPublication) => {
                let mut other = SqliteStore::open(self.path, Frozen)?;
                other.capture("interleaved", &case_a::pilot()[1], Retention::Local)?;
                other.resume()?;
            }
            Some(Interruption::OversizedCone) => {
                let mut other = SqliteStore::open(self.path, Frozen)?;
                let answer = case_a::pilot().remove(2);
                let mut expanded: Value = serde_json::from_slice(answer.bytes)?;
                expanded["objects"] =
                    Value::Array((0..256).map(|id| Value::String(id.to_string())).collect());
                let bytes = serde_json::to_vec(&expanded)?;
                other.capture(
                    "excess",
                    &Delivery {
                        bytes: &bytes,
                        ..answer
                    },
                    Retention::Local,
                )?;
                other.resume()?;
            }
            Some(Interruption::FileLoss) => {
                let newest = inputs.last().ok_or(StoreError::InvalidRecord)?;
                fs::remove_file(self.path.join("blobs").join(&newest.sha256))?;
            }
            None => {}
        }
        Frozen.evaluate(inputs, cutoff)
    }
}

#[test]
fn stale_evaluation_cannot_replace_the_newer_membership() -> TestResult {
    with_scratch(|dir| {
        let pipeline = Interleaved {
            path: dir,
            action: Cell::new(Some(Interruption::ConcurrentPublication)),
        };
        let mut store = SqliteStore::open(dir, pipeline)?;
        let schedule = case_a::pilot();
        store.capture("initial", &schedule[0], Retention::Local)?;
        let published = store
            .resume()?
            .ok_or("no revision after concurrent publication")?;
        let inputs = store.read(&published, schedule[1].received_at)?;
        assert_eq!(inputs.len(), 2);
        assert_eq!(inputs[1].operation, "interleaved");
        assert_eq!(scalar(&store.db, "SELECT count(*) FROM revisions")?, 1);
        Ok(())
    })
}

#[test]
fn losing_a_staged_input_during_evaluation_preserves_the_previous_revision() -> TestResult {
    with_scratch(|dir| {
        let pipeline = Interleaved {
            path: dir,
            action: Cell::new(None),
        };
        let mut store = SqliteStore::open(dir, pipeline)?;
        let schedule = case_a::pilot();
        store.capture("one", &schedule[0], Retention::Local)?;
        let old = store.resume()?;
        store.capture("two", &schedule[1], Retention::Local)?;
        store.pipeline.action.set(Some(Interruption::FileLoss));
        assert_eq!(store.resume(), Err(StoreError::Unavailable));
        assert_eq!(store.latest()?, old);
        assert_eq!(store.status("two")?, Status::Unavailable);
        store.capture("reacquired", &schedule[1], Retention::Local)?;
        let next = store.resume()?;
        assert_ne!(next, old);
        assert_eq!(store.resume()?, next);
        Ok(())
    })
}

struct Versioned;

impl Pipeline for Versioned {
    const PROFILE: Profile = Profile {
        extractor: "version-test-1",
        ..Frozen::PROFILE
    };

    fn extract(&self, delivery: &Delivery<'_>) -> std::result::Result<Extraction, Rejection> {
        let mut facts = Frozen.extract(delivery)?;
        let doc = facts.document.as_mut().ok_or(Rejection::InvalidEvidence)?;
        match doc.number.as_str() {
            "44068" => doc.version = Some("0009007199254740993".into()),
            "44075" => doc.edited_at = doc.published_at,
            _ => {}
        }
        Ok(facts)
    }

    fn evaluate(&self, inputs: &[Input], cutoff: UtcTime) -> Result<Run> {
        Frozen.evaluate(inputs, cutoff)
    }
}

#[test]
fn shared_versions_keep_receipts_and_expose_variants_only_when_eligible() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Versioned)?;
        let mut schedule = case_a::pilot().into_iter();
        let (Some(first), Some(second), Some(last)) =
            (schedule.next(), schedule.next(), schedule.nth(2))
        else {
            return Err("missing pilot reports".into());
        };
        let at = last.received_at;
        let mut reports = Vec::new();
        for (i, d) in [first, second, last].into_iter().enumerate() {
            store.capture(&format!("first{i}"), &d, Retention::Local)?;
            let other_wrapper = [b"\n".as_slice(), d.bytes].concat();
            let repeat = Delivery {
                bytes: &other_wrapper,
                ..d
            };
            store.capture(&format!("repeat{i}"), &repeat, Retention::Local)?;
            reports.push((repeat.request, d.bytes));
        }
        let old = store
            .resume()?
            .ok_or("no revision after initial publication")?;
        let first_run = store.published_run(&old)?;
        assert_eq!(first_run["cones"].as_array().map(Vec::len), Some(3));
        assert_eq!(first_run["mentions"].as_array().map(Vec::len), Some(1));
        let later = at + chrono::TimeDelta::nanoseconds(1);
        for (i, (request, bytes)) in reports.into_iter().enumerate() {
            let source = std::str::from_utf8(bytes)?;
            let changed = if i == 2 {
                // Both tokens have the same f64 projection. The publication changed.
                source.replace("\"mag\": 19.7", "\"mag\": 19.7000000000000001")
            } else {
                source.replace("\"paraphrase\": \"", "\"paraphrase\": \"Changed. ")
            };
            assert_ne!(changed.as_bytes(), bytes);
            store.capture(
                &format!("change{i}"),
                &Delivery {
                    received_at: later,
                    bytes: changed.as_bytes(),
                    request,
                },
                Retention::Local,
            )?;
        }
        let new = store.resume()?.ok_or("no revision after changed reports")?;
        assert_eq!(scalar(&store.db, "SELECT count(*) FROM deliveries")?, 9);
        assert_eq!(scalar(&store.db, "SELECT count(*) FROM versions")?, 6);
        for (revision, cutoff, ambiguous) in
            [(&old, later, false), (&new, at, false), (&new, later, true)]
        {
            let inputs = store.read(revision, cutoff)?;
            assert_eq!(inputs.len(), if ambiguous { 9 } else { 6 });
            for input in inputs {
                let version = input.document.ok_or("receipt without document version")?;
                assert_eq!(version.has_alternatives, ambiguous);
                match version.number.as_str() {
                    "44068" => assert_eq!(version.token.as_deref(), Some("0009007199254740993")),
                    "44075" => assert_eq!(version.edited_at, version.published_at),
                    "44084" => assert!(version.token.is_none() && version.edited_at.is_none()),
                    _ => panic!("unexpected report"),
                }
            }
        }
        drop(store);
        assert!(matches!(
            SqliteStore::open(dir, Frozen),
            Err(StoreError::DifferentProfile)
        ));
        Ok(())
    })
}

#[test]
fn shared_attribution_stays_bounded_for_many_localizations() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Frozen)?;
        let mut source = case_a::pilot().remove(1);
        let mut report: Value = serde_json::from_slice(source.bytes)?;
        let text = "a".repeat(64 * 1024);
        report["paraphrase"] = Value::String(text.clone());
        report["positions"] = Value::Array(vec![report["positions"][0].take(); 128]);
        let bytes = serde_json::to_vec(&report)?;
        source.bytes = &bytes;
        store.capture("many", &source, Retention::Local)?;
        let revision = store
            .resume()?
            .ok_or("no revision after many localizations")?;
        let retained = scalar(&store.db, "SELECT sum(length(detail)) FROM claims")?;
        assert!(
            retained < 2 * bytes.len() as i64,
            "{retained} characters for {} input bytes",
            bytes.len()
        );
        assert_eq!(
            store.published_run(&revision)?["cones"]
                .as_array()
                .map(Vec::len),
            Some(128)
        );
        // The displayed event key itself is repeated in every query and claim.
        report["event"] = Value::String(text);
        let large = serde_json::to_vec(&report)?;
        source.bytes = &large;
        store.capture("large", &source, Retention::Local)?;
        assert_eq!(store.resume()?, Some(revision));
        assert_eq!(store.status("large")?, Status::Rejected("TooLarge".into()));
        Ok(())
    })
}

#[test]
fn original_circular_pin_survives_upgrade_and_interrupted_remote_capture() -> TestResult {
    use crate::app::gcn;
    struct Provider {
        at: UtcTime,
        offline: bool,
    }
    impl gcn::Transport for Provider {
        fn now(&self) -> UtcTime {
            self.at
        }
        fn mode(&self) -> gcn::Mode {
            gcn::Mode::Live
        }
        fn fetch(&mut self, _: gcn::Fetch<'_>) -> gcn::Reply {
            if self.offline {
                return gcn::Reply::Failed {
                    reason: gcn::Failure::Pending,
                    retry_after: None,
                };
            }
            assert!(
                std::env::var_os(CRASH).is_some(),
                "reissued a captured request"
            );
            gcn::Reply::Data {
                bytes: if std::env::var(CRASH).as_deref() == Ok("gcn-after-published") {
                    br#"{"circularId":732}"#.to_vec()
                } else {
                    br#"{"circularId":732,"version":1}"#.to_vec()
                },
                validator: None,
            }
        }
    }
    let at = "2026-03-22T01:00:00Z".parse()?;
    let provider = |at| Provider { at, offline: false };
    if std::env::var_os(CRASH).is_some() {
        let root = std::env::current_dir()?;
        assert_eq!(
            root.parent()
                .ok_or("missing scratch parent")?
                .canonicalize()?,
            std::env::temp_dir().canonicalize()?
        );
        assert!(
            root.file_name()
                .is_some_and(|p| p.to_string_lossy().starts_with("replay-db-"))
        );
        let mut store = SqliteStore::open(".", Circulars)?;
        store.import_gcn(gcn::Action::Import(vec!["732".into()]), &mut provider(at))?;
        panic!("child missed the requested checkpoint");
    }
    for stage in [
        "gcn-first-file",
        "after-capture",
        "before-switch",
        "gcn-before-record",
        "gcn-after-published",
    ] {
        with_scratch(|dir| {
            let blobs = dir.join("blobs");
            fs::create_dir(&blobs)?;
            let mut old = SqliteStore {
                db: schema::open(&dir.join("evidence.sqlite3"), &Circulars::PROFILE, 2)?,
                dir: blobs,
                pipeline: Circulars,
            };
            let pin = old
                .import_circular(at, br#"{"circularId":42}"#, None)?
                .revision
                .ok_or("missing pin")?;
            let expected = old.published_run(&pin)?;
            drop(old);
            let child=Command::new(std::env::current_exe()?)
            .args(["--exact","adapters::sqlite::tests::original_circular_pin_survives_upgrade_and_interrupted_remote_capture","--nocapture"])
            .current_dir(dir).env(CRASH,stage).output()?;
            assert_eq!(
                child.status.code(),
                Some(67),
                "{}",
                String::from_utf8_lossy(&child.stderr)
            );
            let mut store = SqliteStore::open(dir, Circulars)?;
            if stage == "gcn-before-record" {
                let revision = store.latest()?.ok_or("lost publication")?;
                let read = |s: &SqliteStore<Circulars>| {
                    s.events_on(
                        &revision,
                        at,
                        crate::core::reports::ReportClock::Public,
                        None,
                        &Default::default(),
                    )
                };
                let initial = read(&store)?;
                assert_eq!(initial.assessed.view.cases.reports.len(), 1);
                let evidence = store.receipt_evidence(&revision, at, &[])?;
                let key = &initial.assessed.view.cases.reports[0].payload_sha256;
                let capture = evidence
                    .circulars()
                    .get(key)
                    .and_then(|e| e.public_capture.as_ref())
                    .ok_or("missing intent proof")?;
                assert_eq!(capture.received_at, at);
                with_scratch(|target| {
                    let generation = target.join("generation");
                    let copy = target.join("copy");
                    recovery::backup(dir, &generation)?;
                    recovery::restore(&generation, &copy)?;
                    let restored = SqliteStore::open(copy.join("workspace"), Circulars)?;
                    assert_eq!(
                        serde_json::to_value(read(&restored)?)?,
                        serde_json::to_value(&initial)?
                    );
                    Ok(())
                })?;
                let bytes = br#"{"circularId":732,"version":1}"#;
                let path = dir.join("blobs").join(digest(bytes));
                fs::remove_file(&path)?;
                store.import_gcn(gcn::Action::Resume, &mut Provider { at, offline: true })?;
                drop(store);
                let reopened = SqliteStore::open(dir, Circulars)?;
                assert!(matches!(read(&reopened), Err(StoreError::Unavailable)));
                fs::write(path, bytes)?;
                let restored = reopened.receipt_evidence(&revision, at, &[])?;
                assert_eq!(
                    restored
                        .circulars()
                        .get(key)
                        .and_then(|e| e.public_capture.as_ref())
                        .map(|r| &r.operation),
                    Some(&capture.operation)
                );
                assert_eq!(
                    serde_json::to_value(read(&reopened)?)?,
                    serde_json::to_value(initial)?
                );
                assert_eq!(reopened.published_run(&pin)?, expected);
                return Ok(());
            }
            if stage == "gcn-after-published" {
                let interrupted = store.gcn_progress()?.ok_or("lost attempt")?;
                assert_eq!(interrupted.pending_count, 0);
                assert_eq!(interrupted.run.progress, gcn::Progress::Pending);
                let hash = interrupted.run.attempts[0]
                    .sha256
                    .as_ref()
                    .ok_or("missing hash")?;
                fs::remove_file(dir.join("blobs").join(hash))?;
                let resumed = store.import_gcn(gcn::Action::Resume, &mut provider(at))?;
                assert_ne!(resumed.run.progress, gcn::Progress::Complete);
                assert!(resumed.last_success_at.is_none());
                assert!(resumed.pending_count > 0);
                assert_eq!(resumed.pending[0].version(), None);
                assert_eq!(store.published_run(&pin)?, expected);
                return Ok(());
            }
            assert_eq!(store.latest()?.as_ref(), Some(&pin));
            assert_eq!(
                store
                    .gcn_progress()?
                    .ok_or("missing pending request")?
                    .pending_count,
                1
            );
            if matches!(stage, "gcn-first-file" | "after-capture") {
                with_scratch(|target| {
                    let generation = target.join("generation");
                    let copy = target.join("restored");
                    recovery::backup(dir, &generation)?;
                    recovery::restore(&generation, &copy)?;
                    if stage == "after-capture" {
                        let workspace = copy.join("workspace");
                        let path = workspace.join("evidence.sqlite3");
                        let intact = fs::read(&path)?;
                        for (i, damage) in [
                            "UPDATE receipts SET received_at='2026-03-22T00:00:00.000000000Z' WHERE state='captured'",
                            r#"UPDATE receipts SET request='{"circular":"733"}' WHERE state='captured'"#,
                            "UPDATE receipts SET sha256=(SELECT sha256 FROM receipts WHERE state='published') WHERE state='captured'",
                        ].iter().enumerate() {
                            assert_eq!(Connection::open(&path)?.execute(damage, [])?, 1);
                            let bad = target.join(format!("conflict-{i}"));
                            assert!(recovery::backup(&workspace, &bad).is_err(), "{damage}");
                            assert!(!bad.join("snapshot").exists());
                            fs::write(&path, &intact)?;
                        }
                    }
                    let mut restored = SqliteStore::open(copy.join("workspace"), Circulars)?;
                    let resumed = restored.import_gcn(gcn::Action::Resume, &mut provider(at))?;
                    assert_eq!(resumed.run.progress, gcn::Progress::Complete);
                    assert_eq!(resumed.run.attempts[0].received_at, at);
                    assert_eq!(restored.published_run(&pin)?, expected);
                    // The same missing blob can predate the first receipt,
                    // or be lost after capture but before any extraction.
                    let lost = target.join("lost");
                    recovery::restore(&generation, &lost)?;
                    let workspace = lost.join("workspace");
                    let bytes = br#"{"circularId":732,"version":1}"#;
                    let file = workspace.join("blobs").join(digest(bytes));
                    fs::remove_file(&file)?;
                    if stage == "gcn-first-file" {
                        recovery::backup(&workspace, &target.join("intent"))?;
                    } else {
                        let mut missing = SqliteStore::open(&workspace, Circulars)?;
                        missing
                            .import_gcn(gcn::Action::Resume, &mut Provider { at, offline: true })?;
                        drop(missing);
                        assert!(recovery::backup(&workspace, &target.join("demoted")).is_err());
                        fs::write(file, bytes)?;
                        recovery::backup(&workspace, &target.join("repaired"))?;
                        let db = Connection::open(workspace.join("evidence.sqlite3"))?;
                        assert_eq!(db.execute("UPDATE receipts SET received_at='2026-03-22T00:00:00.000000000Z' WHERE state='staging'", [])?, 1);
                        assert!(recovery::backup(&workspace, &target.join("wrong-time")).is_err());
                    }
                    Ok(())
                })?;
            }
            if stage == "before-switch" {
                store.resume()?;
            }
            for _ in 0..2 {
                let view = store.import_gcn(
                    gcn::Action::Resume,
                    &mut provider(at + std::time::Duration::from_secs(30)),
                )?;
                let new_pin = store.latest()?.ok_or("unpublished capture")?;
                assert_eq!(view.run.progress, gcn::Progress::Complete);
                assert_eq!(view.run.revision.as_ref(), Some(&new_pin));
                assert_eq!(view.run.attempts.len(), 1);
                assert_eq!(view.run.attempts[0].received_at, at);
                assert_eq!(store.read(&new_pin, at)?.len(), 2);
                assert_eq!(store.published_run(&pin)?, expected);
            }
            Ok(())
        })?;
    }
    Ok(())
}

fn legacy_reports(dir: &Path) -> Result<SqliteStore<Circulars>> {
    let blobs = dir.join("blobs");
    fs::create_dir(&blobs)?;
    Ok(SqliteStore {
        db: schema::open(&dir.join("evidence.sqlite3"), &Circulars::PROFILE, 3)?,
        dir: blobs,
        pipeline: Circulars,
    })
}

#[test]
fn report_visit_upgrade_preserves_prior_publications_without_guessing_a_visit() -> TestResult {
    enum Membership {
        Intact,
        Missing,
        Extra,
        ExtraAcrossRetry,
    }
    use Membership::*;
    for membership in [Intact, Missing, Extra, ExtraAcrossRetry] {
        with_scratch(|dir| {
            let mut old = legacy_reports(dir)?;
            let at: UtcTime = "2026-03-22T01:00:00Z".parse()?;
            let later = at + std::time::Duration::from_nanos(1);
            let source = br#"{"circularId":1,"version":1,"createdOn":1774141200000,"format":"text/plain","subject":"EP260321a","body":"ZTFtest is a candidate."}"#;
            let earlier_pin = old
                .import_circular(later, source, None)?
                .revision
                .ok_or("missing earlier pin")?;
            let retry = if matches!(membership, ExtraAcrossRetry) {
                Some(
                    old.import_circular(later, source, None)?
                        .revision
                        .ok_or("lost retry")?,
                )
            } else {
                None
            };
            let backdated = old.import_circular(at, source, None)?;
            let pin = backdated.revision.ok_or("missing pin")?;
            let expected = old.published_run(&pin)?;
            match membership {
                Intact => {}
                Missing => assert_eq!(
                    old.db
                        .execute("DELETE FROM members WHERE revision=?", [&earlier_pin])?,
                    1
                ),
                Extra | ExtraAcrossRetry => assert_eq!(
                    old.db.execute(
                        "INSERT INTO members VALUES(?, ?)",
                        params![earlier_pin, backdated.receipt]
                    )?,
                    1
                ),
            }
            drop(old);
            let mut store = SqliteStore::open(dir, Circulars)?;
            let first = store
                .latest_events(&Default::default())?
                .ok_or("lost publication")?;
            assert_eq!(first.assessed.revision, pin);
            assert_eq!(first.event_index.visible, [0]);
            assert_eq!(first.assessed.assessment.events[0].opened_at, at);
            let read = |time| store.events_at(&earlier_pin, time, None, &Default::default());
            let before = if matches!(membership, Extra | ExtraAcrossRetry) {
                assert!(matches!(read(at), Err(StoreError::Unavailable)));
                read(at - std::time::Duration::from_nanos(1))?
            } else {
                read(at)?
            };
            assert!(before.event_index.rows.is_empty());
            use crate::core::reports::ReportClock::{Archive, Public};
            for clock in [Archive, Public] {
                let result = store.events_on(&earlier_pin, at, clock, None, &Default::default());
                if matches!(membership, Intact) {
                    assert_eq!(
                        result?.event_index.rows.len(),
                        usize::from(clock == Archive)
                    );
                } else {
                    assert!(matches!(result, Err(StoreError::Unavailable)));
                }
            }
            if matches!(membership, Intact) {
                assert_eq!(read(later)?.assessed.assessment.events[0].opened_at, later);
            } else {
                assert!(matches!(read(later), Err(StoreError::Unavailable)));
            }
            if let Some(retry) = retry {
                let intact = store.events_at(&retry, later, None, &Default::default())?;
                assert_eq!(intact.assessed.assessment.events[0].opened_at, later);
            }
            assert!(
                first
                    .visit
                    .ok_or("missing first visit")?
                    .previous_revision
                    .is_none()
            );
            store.acknowledge_events(&pin)?;
            assert_eq!(store.published_run(&pin)?, expected);
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn a_retry_after_the_published_cutoff_cannot_invalidate_an_intervening_pin() -> TestResult {
    with_scratch(|dir| {
        let mut old = legacy_reports(dir)?;
        let first: UtcTime = "2026-03-22T01:00:00Z".parse()?;
        let repeated = first + std::time::Duration::from_secs(1);
        let last = first + std::time::Duration::from_secs(2);
        let source = br#"{"circularId":1}"#;
        let original = old
            .import_circular(first, source, None)?
            .revision
            .ok_or("lost first pin")?;
        let intervening = old
            .import_circular(last, br#"{"circularId":2}"#, None)?
            .revision
            .ok_or("lost intervening pin")?;
        let retry = old.import_circular(repeated, source, None)?;
        old.db.execute(
            "INSERT INTO members VALUES(?, ?)",
            params![original, retry.receipt],
        )?;
        drop(old);

        let store = SqliteStore::open(dir, Circulars)?;
        let count = |revision: &str, time| {
            store
                .events_at(revision, time, None, &Default::default())
                .map(|view| view.assessed.view.cases.reports.len())
        };
        assert_eq!(count(&original, first), Ok(1));
        assert_eq!(count(&intervening, repeated), Ok(1));
        assert_eq!(count(&intervening, last), Ok(2));
        assert_eq!(count(&original, repeated), Err(StoreError::Unavailable));
        let latest = store
            .latest_events(&Default::default())?
            .ok_or("lost retry")?;
        assert_eq!(Some(latest.assessed.revision), retry.revision);
        Ok(())
    })
}

#[test]
fn upgrade_preserves_simultaneous_report_indices_across_retries_and_editions() -> TestResult {
    with_scratch(|dir| {
        let mut old = legacy_reports(dir)?;
        let at: UtcTime = "2026-03-22T01:00:00.123Z".parse()?;
        let one = br#"{"circularId":1,"version":1}"#.as_slice();
        let two = br#"{"circularId":2,"version":1}"#.as_slice();
        for (operation, request, bytes) in [
            ("local", circulars::LOCAL_FILE, one),
            ("first", "1", one),
            ("second", "2", two),
        ] {
            old.capture(
                operation,
                &Delivery {
                    received_at: at,
                    request: Request::Circular(request.into()),
                    bytes,
                },
                Retention::Local,
            )?;
        }
        let pin = old.resume()?.ok_or("missing simultaneous publication")?;
        let run = old.published_run(&pin)?;
        assert_eq!(run["reports"][0]["number"], "1");
        assert_eq!(run["reports"][1]["number"], "2");
        let next = old
            .import_circular(
                at + std::time::Duration::from_secs(1),
                br#"{"circularId":1,"version":2}"#,
                Some("1"),
            )?
            .revision
            .ok_or("missing next edition")?;
        // The local copy still has the same time and bytes, but now sorts after 2.
        assert_eq!(
            old.db.execute(
                "DELETE FROM members WHERE revision=? AND operation='first'",
                [&pin]
            )?,
            1
        );
        drop(old);
        let store = SqliteStore::open(dir, Circulars)?;
        let read = |time| store.events_at(&pin, time, None, &Default::default());
        assert!(
            read(at - std::time::Duration::from_nanos(1))?
                .assessed
                .view
                .cases
                .reports
                .is_empty()
        );
        assert!(matches!(read(at), Err(StoreError::Unavailable)));
        let latest = store
            .latest_events(&Default::default())?
            .ok_or("lost edition")?;
        assert_eq!(latest.assessed.revision, next);
        let reports = &latest.assessed.view.cases.reports;
        assert_eq!(reports.len(), 3);
        assert_eq!(reports[0].number, "1");
        assert_eq!(reports[1].number, "2");
        assert_eq!(reports[2].version.as_deref(), Some("2"));
        Ok(())
    })
}

#[test]
fn databases_cross_windows_and_unix_migration_line_endings() -> TestResult {
    for newline in ["\r\n", "\n"] {
        with_scratch(|dir| {
            let db = Connection::open(dir.join("evidence.sqlite3"))?;
            let profile = Frozen::PROFILE;
            for (i, source) in [
                include_str!("001-capture.sql"),
                include_str!("002-publication.sql"),
            ]
            .iter()
            .enumerate()
            {
                let lf = source.replace("\r\n", "\n");
                db.execute_batch(&lf.replace('\n', newline))?;
                db.execute(
                    "INSERT INTO migrations VALUES(?,?)",
                    params![i as i64 + 1, digest(lf.as_bytes())],
                )?;
            }
            db.execute(
                "INSERT INTO profile VALUES(1,?,?,?,?)",
                params![
                    profile.extractor,
                    profile.rule,
                    profile.parameters,
                    profile.mode
                ],
            )?;
            db.pragma_update(None, "user_version", 2)?;
            drop(db);
            assert!(SqliteStore::open(dir, Frozen).is_ok(), "{newline:?}");
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn indeterminate_polar_distance_keeps_both_search_origins() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Frozen)?;
        let mut schedule = case_a::pilot().into_iter().skip(1);
        for (id, from, to) in [
            ("position", "0.4177", "90"),
            ("cone", "0.4177", "90"),
            (
                "history",
                "0.4184451",
                "89.999999999999999999999999999999999",
            ),
        ] {
            let mut item = schedule.next().ok_or("missing polar search input")?;
            let bytes = std::str::from_utf8(item.bytes)?.replace(from, to);
            item.bytes = bytes.as_bytes();
            store.capture(id, &item, Retention::Local)?;
        }
        let handle = store.resume()?.ok_or("no revision after polar search")?;
        let run = store.published_run(&handle)?;
        assert!(
            run["candidates"][0]["limits"]
                .as_array()
                .ok_or("missing candidate limits")?
                .iter()
                .any(|limit| limit == "separation-unavailable")
        );
        assert_eq!(
            scalar(
                &store.db,
                "SELECT count(*) FROM evidence WHERE (operation='position' AND role='Position')
          OR (operation='cone' AND role='Cone') OR (operation='history' AND role='Measurement')"
            )?,
            3
        );
        Ok(())
    })
}

#[test]
fn matching_work_is_bounded_even_for_short_individual_keys() -> TestResult {
    with_scratch(|dir| {
        let pipeline = Interleaved {
            path: dir,
            action: Cell::new(None),
        };
        let mut store = SqliteStore::open(dir, pipeline)?;
        let mut inputs = case_a::pilot().into_iter().skip(1);
        let position = inputs.next().ok_or("missing position")?;
        let cone = inputs.next().ok_or("missing cone")?;
        let mut report: Value = serde_json::from_slice(position.bytes)?;
        report["positions"] = Value::Array(vec![report["positions"][0].take(); 256]);
        let bytes = serde_json::to_vec(&report)?;
        store.capture(
            "origin",
            &Delivery {
                bytes: &bytes,
                ..position
            },
            Retention::Local,
        )?;
        let old = store
            .resume()?
            .ok_or("no revision after initial publication")?;
        // Both ready replies are in the failed batch. An in-flight evaluation
        // of just the first one cannot make the rejected work visible again.
        store.capture("first", &cone, Retention::Local)?;
        store.pipeline.action.set(Some(Interruption::OversizedCone));
        assert_eq!(store.resume()?.as_ref(), Some(&old));
        assert_eq!(
            store.status("first")?,
            Status::Rejected("EvaluationTooLarge".into())
        );
        assert_eq!(
            store.status("excess")?,
            Status::Rejected("EvaluationTooLarge".into())
        );
        store.capture("small", &cone, Retention::Local)?;
        assert_ne!(store.resume()?, Some(old));
        Ok(())
    })
}

#[test]
fn repeated_event_and_request_bytes_are_bounded_before_publication() -> TestResult {
    // At 64 KiB x 256 paths the repeated field alone reaches the entire
    // 16 MiB budget. Keep this regression small even if the guard breaks.
    for repeated_event in [true, false] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Frozen)?;
            let mut schedule = case_a::pilot().into_iter().skip(1);
            let position = schedule.next().ok_or("missing position")?;
            let mut reply = schedule.next().ok_or("missing cone")?;
            let measurement = schedule.next().ok_or("missing history")?;
            let mut report: Value = serde_json::from_slice(position.bytes)?;
            let mut cone: Value = serde_json::from_slice(reply.bytes)?;
            let mut history: Value = serde_json::from_slice(measurement.bytes)?;
            let key = "x".repeat(64 * 1024);
            if repeated_event {
                report["event"] = Value::String(key);
                let mut rows = vec![history["rows"][0].take(); 256];
                for (i, row) in rows.iter_mut().enumerate() {
                    row["i:candid"] = Value::from(i as u64);
                }
                history["rows"] = Value::Array(rows);
            } else {
                let origin = format!("GCN/44075/{key}");
                report["positions"][0]["instrument"] = Value::String(key);
                cone["origin"] = Value::String(origin);
            }
            let bytes = serde_json::to_vec(&report)?;
            store.capture(
                "origin",
                &Delivery {
                    bytes: &bytes,
                    ..position
                },
                Retention::Local,
            )?;
            let small_reply = serde_json::to_vec(&cone)?;
            reply.bytes = &small_reply;
            if repeated_event {
                store.capture("cone", &reply, Retention::Local)?;
            }
            let old = store
                .resume()?
                .ok_or("no revision after initial publication")?;
            let mut delivery = if repeated_event {
                measurement
            } else {
                cone["objects"] =
                    Value::Array((0..256).map(|id| Value::String(id.to_string())).collect());
                reply
            };
            let large = serde_json::to_vec(if repeated_event { &history } else { &cone })?;
            if !repeated_event {
                let Value::String(origin) = cone["origin"].take() else {
                    return Err("missing cone origin".into());
                };
                delivery.request = Request::Cone(origin);
            }
            let small = delivery.bytes;
            delivery.bytes = &large;
            store.capture("excess", &delivery, Retention::Local)?;
            assert_eq!(store.resume()?.as_ref(), Some(&old));
            drop(store);
            let mut store = SqliteStore::open(dir, Frozen)?;
            assert_eq!(store.resume()?.as_ref(), Some(&old));
            assert_eq!(
                store.status("excess")?,
                Status::Rejected("EvaluationTooLarge".into())
            );
            let before = store.published_run(&old)?;
            assert_eq!(before["candidates"], serde_json::json!([]));
            delivery.bytes = small;
            store.capture("small", &delivery, Retention::Local)?;
            let next = store.resume()?.ok_or("no revision after smaller retry")?;
            assert_ne!(next, old);
            assert_eq!(store.published_run(&old)?, before);
            let field = if repeated_event {
                "candidates"
            } else {
                "histories"
            };
            assert_eq!(
                store.published_run(&next)?[field].as_array().map(Vec::len),
                Some(1)
            );
            Ok(())
        })?;
    }
    Ok(())
}
