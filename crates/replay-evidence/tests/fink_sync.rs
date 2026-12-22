use replay_evidence::adapters::{
    circulars::Circulars,
    sqlite::{LookupPin, SqliteStore},
};
use replay_evidence::app::{
    MAX_DATA_BYTES, StoreError,
    sync::{Failure, Mode, Outcome, Progress, Reply, Request, Transport, Validator},
};
use replay_evidence::core::assessment::{ConflictPassage, State::*};
use replay_evidence::core::{
    UtcTime,
    events::EventFilter,
    lookup::{Lookup, PageState, Synthetic},
    reports::Availability,
};
use rusqlite::Connection;
use serde_json::json;
use std::collections::VecDeque;
#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};

const POSITION: &str = "EP260321a: FXT located the source at RA 149.9287 deg, Dec +0.4177 deg (J2000), radius about 10 arcsec at 90% confidence.";
const FIRST: &str = "3367316265315015017";
const SECOND: &str = "3367316265315015018";
const NAMED: &str =
    "ZTFtest is a candidate. On 2026-03-22 at 07:35:25 UTC it measured g = 19.7 ± 0.2 mag.";
const CONE: &str = r#"[{"i:objectId":"ZTFtest","i:candid":111}]"#;

fn at(time: &str) -> TestResult<UtcTime> {
    format!("2026-03-22T{time}Z")
        .parse()
        .map_err(|error| format!("invalid Fink fixture time {time:?}: {error}").into())
}

fn row(id: &str) -> String {
    format!(
        r#"[{{"i:objectId":"ZTFtest","i:candid":{id},"i:jd":2461121.8162615998,"i:fid":1,"i:ra":149.9287041,"i:dec":0.4184451,"i:magpsf":19.699455}}]"#
    )
}

fn selected(store: &mut SqliteStore<Circulars>, body: &str) -> TestResult<(String, String)> {
    let report = json!({"circularId":44075,"format":"text/plain","version":1,"body":body});
    let revision = store
        .import_circular(at("04:35:00")?, report.to_string().as_bytes(), None)?
        .revision
        .ok_or("missing fixture revision")?;
    let view = store.reconciled_cases(&revision, at("04:35:00")?)?;
    let receipt = view
        .cases
        .reports
        .into_iter()
        .next()
        .and_then(|r| match r.availability {
            Availability::Received(receipt) => Some(receipt),
            Availability::Release { .. } => None,
        })
        .ok_or("missing fixture receipt")?;
    Ok((revision, receipt.sha256))
}

struct Script {
    clock: UtcTime,
    response_time: Option<UtcTime>,
    replies: VecDeque<Reply>,
    calls: Vec<(String, u32)>,
    validators: Vec<Option<String>>,
}

impl Script {
    fn new<const N: usize>(time: &str, replies: [Reply; N]) -> TestResult<Self> {
        Ok(Self {
            clock: at(time)?,
            response_time: None,
            replies: replies.into(),
            calls: vec![],
            validators: vec![],
        })
    }
}

impl Transport for Script {
    fn now(&self) -> UtcTime {
        self.clock
    }
    fn fetch(&mut self, request: Request<'_>) -> Reply {
        assert_eq!(request.timeout.as_secs(), 10);
        if let Some(at) = self.response_time {
            self.clock = at;
        }
        let query = match request.query {
            Lookup::Cone(_) => "cone",
            Lookup::History(object) => object.as_str(),
        };
        self.calls.push((query.to_owned(), request.page));
        self.validators.push(request.validator.map(|v| match v {
            Validator::ETag(tag) | Validator::LastModified(tag) => tag.to_owned(),
        }));
        self.replies.pop_front().expect("unexpected fetch")
    }
}

fn page(text: impl Into<Vec<u8>>) -> Reply {
    Reply::Page {
        bytes: text.into(),
        state: PageState::Last,
        synthetic: None,
        validator: None,
    }
}

#[test]
fn db1_restore_replays_report_pins_and_saved_lookups_before_reimport() -> TestResult {
    use replay_evidence::app::Repository;
    use sha2::{Digest, Sha256};
    use std::{fs, path::Path, process::Command};

    with_scratch(|dir| {
        let source = dir.join("private-source");
        let generation = dir.join("private-backup");
        let destination = dir.join("private-restore");
        let mut store = SqliteStore::open(&source, Circulars)?;
        let (first, report) = selected(&mut store, NAMED)?;
        let early = at("04:35:00")?;
        let later = at("09:00:00")?;
        let original = store.cases(&first, early)?;
        assert!(original.reports[0].claims.iter().any(|c| {
            let p = &c.passage;
            p.field == "body" && p.text.contains("ZTFtest") && NAMED[p.start..p.end] == p.text
        }));
        store.acknowledge_events(&first)?;
        let mut sync = store.fink(&first, &report, Mode::Synthetic)?;
        let saved = sync.refresh(&mut Script::new(
            "08:00:00",
            [controlled(FIRST, PageState::Last)?],
        )?)?;
        assert_eq!(saved.evaluation["attachments"][0]["state"], "attached");
        let private = b"reference only";
        let gap = sync.refresh(&mut Script::new(
            "08:10:00",
            [Reply::ReferenceOnly(private.to_vec())],
        )?)?;
        drop(sync);
        let second = br#"{"circularId":44076,"version":1,"body":"An independent report."}"#;
        let head = store
            .import_circular(later, second, None)?
            .revision
            .ok_or("missing head")?;
        let current = store.cases(&head, later)?;
        let view = serde_json::to_value(store.latest_events(&Default::default())?)?;
        let run = store.published_run(&head)?;
        drop(store);

        let run_cli = |action: &str, from: &Path, to: &Path, success: bool| -> TestResult {
            let output = Command::new(env!("CARGO_BIN_EXE_recovery"))
                .arg(action)
                .arg(from)
                .arg(to)
                .output()?;
            assert_eq!(output.status.success(), success, "{output:?}");
            for bytes in [&output.stdout, &output.stderr] {
                let message = String::from_utf8_lossy(bytes);
                assert!(!message.contains("private-") && !message.contains(NAMED));
            }
            Ok(())
        };
        let digest = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
        fs::write(source.join("blobs").join(digest(private)), private)?;
        let page_hash = digest(row(FIRST).as_bytes());
        let before = fs::read(source.join("evidence.sqlite3"))?;
        fs::write(source.join("fink.lock"), b"private lock contents")?;
        run_cli("backup", &source, &generation, true)?;
        let snapshot = generation.join("snapshot");
        let manifest = fs::read(snapshot.join("manifest.json"))?;
        let inventory: serde_json::Value = serde_json::from_slice(&manifest)?;
        assert_eq!(inventory["revision"], head);
        assert_eq!(
            inventory["fink"]["sha256"],
            digest(&fs::read(snapshot.join("fink.sqlite3"))?)
        );
        assert!(!snapshot.join("blobs").join(digest(private)).exists());
        run_cli("backup", &source, &generation, false)?;
        run_cli("restore", &generation, &destination, true)?;
        let workspace = destination.join("workspace");
        let mut restored = SqliteStore::open(&workspace, Circulars)?;
        assert_eq!(restored.resume()?.as_ref(), Some(&head));
        assert_eq!(restored.cases(&first, early)?, original);
        assert_eq!(restored.cases(&first, later)?.reports, original.reports);
        assert_eq!(restored.cases(&head, early)?, original);
        assert_eq!(restored.cases(&head, later)?, current);
        assert_eq!(restored.published_run(&head)?, run);
        assert_eq!(
            serde_json::to_value(restored.latest_events(&Default::default())?)?,
            view
        );
        for expected in [saved, gap] {
            let actual =
                restored.saved_fink(&first, &report, Mode::Synthetic, Some(&expected.handle))?;
            assert_eq!(
                serde_json::to_value(actual)?,
                serde_json::to_value(expected)?
            );
        }
        let next = restored
            .import_circular(later, second, None)?
            .revision
            .ok_or("repeat failed")?;
        assert_ne!(next, head);
        assert_eq!(restored.cases(&next, later)?, current);
        assert_eq!(restored.published_run(&next)?, run);
        assert_eq!(fs::read(source.join("evidence.sqlite3"))?, before);
        assert_eq!(fs::read(snapshot.join("manifest.json"))?, manifest);
        assert_eq!(
            fs::read(workspace.join("blobs").join(&page_hash))?,
            row(FIRST).as_bytes()
        );
        drop(restored);
        fs::remove_file(workspace.join("fink.sqlite3"))?;
        let lost = dir.join("lost-after-restore");
        run_cli("backup", &workspace, &lost, false)?;
        assert!(!lost.join("snapshot").exists());
        assert!(fs::read(workspace.join("fink.lock"))?.is_empty());
        assert!(!snapshot.join("fink.lock").exists());
        let journal = source.join("fink.sqlite3");
        let original_db = fs::read(&journal)?;
        for (i, damage) in [
            "UPDATE profile SET mode='other'",
            "DELETE FROM heads",
            "UPDATE events SET capture='{}' WHERE capture IS NOT NULL",
        ]
        .iter()
        .enumerate()
        {
            Connection::open(&journal)?.execute_batch(damage)?;
            let target = dir.join(format!("conflict-{i}"));
            run_cli("backup", &source, &target, false)?;
            assert!(!target.join("snapshot").exists());
            fs::write(&journal, &original_db)?;
        }
        fs::remove_file(&journal)?;
        let missing = dir.join("missing-journal");
        run_cli("backup", &source, &missing, false)?;
        assert!(!missing.join("snapshot").exists());
        fs::write(&journal, original_db)?;
        // The latest lookup has no local page. Its predecessor still needs one.
        fs::remove_file(source.join("blobs").join(&page_hash))?;
        run_cli("backup", &source, &dir.join("incomplete"), false)?;
        fs::remove_file(snapshot.join("fink.sqlite3"))?;
        run_cli(
            "restore",
            &generation,
            &dir.join("incomplete-restore"),
            false,
        )?;
        Ok(())
    })
}

#[test]
fn a_reply_crossing_table_expiry_is_retained_without_a_strict_publication() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut source = Script::new("08:00:00", [page("[]")])?;
        source.clock = "2027-06-27T23:59:59.999999999Z".parse()?;
        source.response_time = Some("2027-06-28T00:00:00Z".parse()?);
        assert!(sync.refresh(&mut source).is_err());
        assert_eq!(source.calls.len(), 1);
        let before = sync.latest()?.ok_or("lost refresh")?;
        assert!(before.attempts.is_empty());
        use sha2::{Digest, Sha256};
        assert_eq!(
            std::fs::read(
                dir.join("blobs")
                    .join(format!("{:x}", Sha256::digest(b"[]")))
            )?,
            b"[]"
        );
        Ok(())
    })
}

#[test]
fn fresh_cone_after_empty_without_a_named_report_keeps_both_views() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let empty = sync.refresh(&mut Script::new("04:35:00", [page("[]")])?)?;
        assert_eq!(empty.progress, Progress::Complete);
        assert_eq!(
            empty.evaluation["requests"][0]["pages"][0]["objects"],
            json!([])
        );
        let mut script = Script::new("08:00:00", [page(CONE), page(row(FIRST))])?;
        let found = sync.refresh(&mut script)?;
        assert_eq!(script.calls, [("cone".into(), 1), ("ZTFtest".into(), 1)]);
        assert_ne!(found.refresh, empty.refresh);
        assert_eq!(found.evaluation["spatial"][0]["candid"], FIRST);
        assert_eq!(found.evaluation["spatial"][0]["candidate"], true);
        assert_eq!(found.counts.accepted, 1);
        assert_eq!(found.revision, revision);
        assert_eq!(found.evaluation["scope"]["reportSha256"], report);
        let mut expired = Script::new("08:00:00", [page("[]")])?;
        expired.clock = "2027-06-28T00:00:00Z".parse()?;
        assert!(sync.refresh(&mut expired).is_err());
        assert!(sync.retry(&found.handle, &mut expired).is_err());
        assert!(expired.calls.is_empty());
        drop(sync);
        let mut view = store.reconciled_cases(&revision, at("04:35:00")?)?;
        view.cases.cutoff = expired.clock;
        assert!(replay_evidence::adapters::fink::plan(&view, &report).is_err());
        drop(store);
        let store = SqliteStore::open(dir, Circulars)?;
        let sync = store.fink(&revision, &report, Mode::Synthetic)?;
        assert_eq!(sync.read(&empty.handle)?.evaluation, empty.evaluation);
        assert_eq!(
            sync.latest()?
                .ok_or("missing latest Fink snapshot")?
                .evaluation,
            found.evaluation
        );
        Ok(())
    })
}

fn controlled(id: &str, state: PageState) -> TestResult<Reply> {
    let time = at("07:35:25")?;
    Ok(Reply::Page {
        bytes: row(id).into_bytes(),
        state,
        validator: None,
        synthetic: Some(Synthetic {
            start_utc_by_candid: [(id.to_owned(), time)].into(),
            complete_bin_utc: Some(time),
        }),
    })
}

fn failed(reason: Failure) -> Reply {
    Reply::Failed {
        reason,
        retry_after: None,
    }
}

#[test]
fn missing_page_resumes_after_restart_and_keeps_adjacent_ids_and_the_pinned_report() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut script = Script::new(
            "08:00:00",
            [
                controlled(FIRST, PageState::More)?,
                failed(Failure::Timeout),
            ],
        )?;
        let partial = sync.refresh(&mut script)?;
        assert_eq!(partial.progress, Progress::Deferred);
        assert_eq!(
            partial.evaluation["attachments"][0]["state"],
            "incompleteCoverage"
        );
        assert_eq!(partial.evaluation["requests"][0]["nextPage"], 2);
        assert_eq!(
            partial.attempts[1].outcome,
            Outcome::Failed(Failure::Timeout)
        );
        assert_eq!(partial.last_success_at, None);
        drop(sync);
        let revision2 = store
            .import_circular(
                at("08:00:01")?,
                br#"{"circularId":1,"body":"ZTFother is a candidate.","format":"text/plain"}"#,
                None,
            )?
            .revision
            .ok_or("missing fixture revision")?;
        assert!(matches!(
            store
                .fink(&revision2, &report, Mode::Synthetic)?
                .read(&partial.handle),
            Err(StoreError::UnknownRevision)
        ));
        assert!(matches!(
            store
                .fink(&revision, &report, Mode::Live)?
                .read(&partial.handle),
            Err(StoreError::UnknownRevision)
        ));
        drop(store);
        let store = SqliteStore::open(dir, Circulars)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut script = Script::new("08:00:05", [controlled(SECOND, PageState::Last)?])?;
        let full = sync.retry(&partial.handle, &mut script)?;
        assert_eq!(full.progress, Progress::Complete);
        assert_eq!(full.refresh, partial.refresh);
        assert_eq!(full.revision, revision);
        assert_ne!(full.handle, partial.handle);
        assert_eq!(script.calls, [("ZTFtest".into(), 2)]);
        assert_eq!(full.evaluation["attachments"][0]["state"], "ambiguous");
        assert_eq!(
            full.evaluation["attachments"][0]["possible"],
            json!([FIRST, SECOND])
        );
        let replay = sync.retry(&partial.handle, &mut script)?;
        assert_eq!(replay.handle, full.handle);
        assert!(
            sync.retry(&partial.handle, &mut Script::new("08:00:03", [])?)
                .is_err()
        );
        assert_eq!(sync.read(&partial.handle)?.evaluation, partial.evaluation);
        let response = serde_json::to_value(sync.read(&full.handle)?)?;
        let rows = &response["evaluation"]["requests"][0]["pages"];
        assert_eq!(rows[0]["detections"][0]["candid"], FIRST);
        assert_eq!(rows[1]["detections"][0]["candid"], SECOND);
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        let ids = db
            .prepare("SELECT candid FROM detections ORDER BY candid")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(ids, [FIRST, SECOND]);
        Ok(())
    })
}

#[test]
fn retry_after_exponential_delay_and_retry_limit_survive_a_restart() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let until = at("08:03:00")?;
        let later = Reply::Failed {
            reason: Failure::RateLimited,
            retry_after: Some(until),
        };
        let mut script = Script::new(
            "08:00:00",
            [
                later,
                failed(Failure::Server(503)),
                failed(Failure::Timeout),
            ],
        )?;
        let deferred = sync.refresh(&mut script)?;
        assert_eq!(deferred.retry_at, Some(until));
        let earlier = sync.refresh(&mut Script::new("04:35:00", [page("[]")])?)?;
        assert_eq!(earlier.progress, Progress::Complete);
        assert_eq!(earlier.retry_at, None);
        drop(sync);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        assert_eq!(
            sync.retry(&deferred.handle, &mut script)?.handle,
            deferred.handle
        );
        let blocked = sync.refresh(&mut script)?;
        assert_eq!(blocked.progress, Progress::Deferred);
        assert_eq!(blocked.retry_at, Some(until));
        assert_eq!(script.calls.len(), 1);
        script.clock = until;
        let second = sync.retry(&deferred.handle, &mut script)?;
        let delay =
            (second.retry_at.ok_or("missing second retry deadline")? - until).num_milliseconds();
        assert!((2000..3000).contains(&delay));
        script.clock = at("08:04:00")?;
        let exhausted = sync.retry(&second.handle, &mut script)?;
        assert_eq!(exhausted.progress, Progress::Stopped);
        script.clock = at("08:05:00")?;
        let expired = sync.retry(&deferred.handle, &mut script)?;
        assert_eq!(expired.handle, exhausted.handle);
        assert_eq!(expired.retry_at, None);
        assert_eq!(sync.read(&expired.handle)?.retry_at, exhausted.retry_at);
        assert_eq!(script.calls.len(), 3);
        Ok(())
    })
}

#[test]
fn interrupted_lookup_keeps_its_missing_page_and_failed_retry_after_restart() -> TestResult {
    use replay_evidence::core::{
        Mode::{StrictPublic, StrictReceived},
        lead::{Exclusion, Pair, Proposal, Sample},
        time::Tai,
    };
    const CHILD: &str = "REPLAY_TEST_FINK_INTERRUPTION";
    struct Interrupt {
        clock: UtcTime,
        page: u32,
    }
    impl Transport for Interrupt {
        fn now(&self) -> UtcTime {
            self.clock
        }
        fn fetch(&mut self, request: Request<'_>) -> Reply {
            if request.page == self.page {
                std::process::exit(67)
            }
            assert_eq!(request.page, 1);
            Reply::Page {
                bytes: row(FIRST).into_bytes(),
                state: PageState::More,
                synthetic: None,
                validator: None,
            }
        }
    }
    let start = at("08:00:00")?;
    if let Ok(stage) = std::env::var(CHILD) {
        let path = std::env::current_dir()?;
        assert_eq!(
            path.parent().ok_or("temporary directory")?.canonicalize()?,
            std::env::temp_dir().canonicalize()?
        );
        assert!(
            path.file_name()
                .is_some_and(|p| p.to_string_lossy().starts_with("replay-db-"))
        );
        let store = SqliteStore::open(".", Circulars)?;
        let mut sync = store.fink(
            &std::env::var("REPLAY_TEST_REVISION")?,
            &std::env::var("REPLAY_TEST_REPORT")?,
            Mode::Live,
        )?;
        sync.refresh(&mut Interrupt {
            clock: start,
            page: stage.parse()?,
        })?;
        panic!("child missed interruption");
    }
    for (missing, reason) in [(1, Failure::RateLimited), (2, Failure::Timeout)] {
        with_scratch(|dir| {
            let (revision, report) = selected(&mut SqliteStore::open(dir, Circulars)?, NAMED)?;
            let child = std::process::Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    "interrupted_lookup_keeps_its_missing_page_and_failed_retry_after_restart",
                ])
                .current_dir(dir)
                .env(CHILD, missing.to_string())
                .env("REPLAY_TEST_REVISION", &revision)
                .env("REPLAY_TEST_REPORT", &report)
                .output()?;
            assert_eq!(child.status.code(), Some(67), "{child:?}");
            let store = SqliteStore::open(dir, Circulars)?;
            let saved = store.saved_fink(&revision, &report, Mode::Live, None)?;
            assert_eq!(saved.progress, Progress::Pending);
            assert_eq!(saved.received_at, (missing == 2).then_some(start));
            let mut sync = store.fink(&revision, &report, Mode::Live)?;
            let mut retry = Script::new("08:01:00", [failed(reason)])?;
            let blocked = sync.retry(&saved.handle, &mut retry)?;
            assert_eq!(blocked.received_at, saved.received_at);
            let mut finish = Script::new("08:02:00", [page(row(SECOND))])?;
            let done = sync.retry(&saved.handle, &mut finish)?;
            assert_eq!(finish.calls, [("ZTFtest".into(), missing)]);
            let pin = LookupPin {
                revision: &revision,
                report_sha256: &report,
                mode: Mode::Live,
                handle: &saved.handle,
            };
            let deferred = LookupPin {
                handle: &blocked.handle,
                ..pin
            };
            assert!(matches!(
                store.receipt_evidence(&revision, start, &[deferred]),
                Err(StoreError::UnknownRevision)
            ));
            let final_pin = LookupPin {
                handle: &done.handle,
                ..pin
            };
            let evidence =
                store.receipt_evidence(&revision, finish.clock, &[pin, deferred, final_pin])?;
            let [old, waiting, complete] = evidence.lookups() else {
                return Err("missing lookup prefix".into());
            };
            assert_eq!(old.started_at, start);
            assert_eq!(old.progress, Progress::Pending);
            assert!(old.failures.is_empty() && old.retry_at.is_none());
            assert_eq!(waiting.progress, Progress::Deferred);
            assert_eq!(waiting.retry_at, blocked.retry_at);
            let [failure] = waiting.failures.as_slice() else {
                return Err("missing failure".into());
            };
            assert_eq!(failure.outcome, Outcome::Failed(reason));
            assert_eq!(failure.handle, blocked.handle);
            assert_eq!(failure.received_at, retry.clock);
            assert_eq!(failure.page, missing);
            for lookup in [old, waiting] {
                assert_eq!(lookup.responses.len(), usize::from(missing == 2));
                let [(query, number)] = lookup.missing_pages.as_slice() else {
                    return Err("missing page scope".into());
                };
                assert!(matches!(query, Lookup::History(id) if id.as_str() == "ZTFtest"));
                assert_eq!(query, &failure.query);
                assert_eq!(*number, missing);
            }
            assert_eq!(complete.progress, Progress::Complete);
            assert!(complete.missing_pages.is_empty());
            assert_eq!(complete.responses.len(), missing as usize);
            assert_eq!(complete.failures.len(), 1);
            let pair = Pair {
                episode: "episode",
                candidate: "candidate",
            };
            let proposal = Proposal {
                pair,
                at: Tai::from_utc(finish.clock).ok_or("unsupported time")?,
                inputs: &[&failure.handle],
            };
            for mode in [StrictReceived, StrictPublic] {
                assert_eq!(
                    evidence.lead(
                        mode,
                        pair,
                        Sample::CoveredMatch,
                        std::slice::from_ref(&proposal),
                        &[]
                    ),
                    Err(Exclusion::UnavailableInputs)
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn pending_capture_survives_publication_failure_without_another_request() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        db.execute_batch(
            "CREATE TRIGGER stop BEFORE INSERT ON detections
            BEGIN SELECT RAISE(ABORT,'interruption'); END;",
        )?;
        let mut script = Script::new("08:00:00", [controlled(FIRST, PageState::Last)?])?;
        assert!(sync.refresh(&mut script).is_err());
        let initial = sync.latest()?.ok_or("missing latest Fink snapshot")?;
        assert_eq!(initial.progress, Progress::Pending);
        assert!(initial.attempts.is_empty());
        assert_eq!(initial.received_at, None);
        db.execute_batch("DROP TRIGGER stop")?;
        drop(db);
        drop(sync);
        with_scratch(|target| {
            use replay_evidence::adapters::sqlite::recovery::{backup, restore};
            let generation = target.join("generation");
            let copy = target.join("restored");
            backup(dir, &generation)?;
            restore(&generation, &copy)?;
            let restored = SqliteStore::open(copy.join("workspace"), Circulars)?;
            let mut pending = restored.fink(&revision, &report, Mode::Synthetic)?;
            let result = pending.retry(&initial.handle, &mut Script::new("08:00:00", [])?)?;
            assert_eq!(result.evaluation["attachments"][0]["state"], "attached");
            Ok(())
        })?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let interim = sync.refresh(&mut Script::new("09:00:00", [page(row(FIRST))])?)?;
        let done = sync.retry(&initial.handle, &mut script)?;
        assert_eq!(done.evaluation["attachments"][0]["state"], "attached");
        assert_eq!(done.attempts.len(), 1);
        assert_eq!(sync.read(&initial.handle)?.progress, Progress::Pending);
        assert_eq!(sync.read(&interim.handle)?.evaluation, interim.evaluation);
        let latest = sync.latest()?.ok_or("missing latest Fink snapshot")?;
        assert_eq!(latest.handle, interim.handle);
        assert_eq!(latest.last_success_at, Some(at("09:00:00")?));
        Ok(())
    })
}

#[test]
fn later_conflicting_science_suppresses_support_without_rewriting_the_first_refresh() -> TestResult
{
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let original = row(FIRST);
        let equivalent = original.replace("19.699455", "19.6994550");
        let changed = original.replace("19.699455", "19.69945500000000001");
        let refresh = |sync: &mut replay_evidence::adapters::sqlite::Fink,
                       time,
                       text: String|
         -> TestResult<_> {
            Ok(sync.refresh(&mut Script::new(time, [page(CONE), page(text)])?)?)
        };
        let first = refresh(&mut sync, "08:00:00", original)?;
        let same = refresh(&mut sync, "09:00:00", equivalent)?;
        assert!(same.previous_variants.is_empty());
        let change = refresh(&mut sync, "10:00:00", changed)?;
        assert_eq!(change.evaluation["conflictingCandids"], json!([FIRST]));
        assert_eq!(change.evaluation["spatial"][0]["candidate"], false);
        assert_eq!(change.counts.conflicted, 1);
        assert_eq!(change.previous_variants[0].handle, first.handle);
        assert_eq!(sync.read(&first.handle)?.evaluation, first.evaluation);
        assert_eq!(sync.read(&change.handle)?.evaluation, change.evaluation);
        let cutoff = at("10:00:00")?;
        let reassess = |handle| {
            store.assessed_cases(
                &revision,
                cutoff,
                Some(LookupPin {
                    revision: &revision,
                    report_sha256: &report,
                    mode: Mode::Synthetic,
                    handle,
                }),
            )
        };
        let original = reassess(&first.handle)?;
        assert_eq!(original.assessment.decisions[0].state, Unresolved);
        let revised = reassess(&change.handle)?;
        assert_eq!(revised.assessment.decisions[0].state, Disputed);
        assert!(revised.assessment.decisions[0].observations[0].conflict);
        assert_eq!(
            revised
                .lookup
                .ok_or("missing pinned lookup")?
                .previous_variants[0]
                .handle,
            first.handle
        );
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        db.execute(
            "UPDATE publications SET serial=serial+100 WHERE handle=?",
            [&first.handle],
        )?;
        assert!(matches!(
            sync.read(&change.handle),
            Err(StoreError::Unavailable)
        ));
        assert!(matches!(
            reassess(&change.handle),
            Err(StoreError::Unavailable)
        ));
        db.execute(
            "UPDATE publications SET serial=serial-100 WHERE handle=?",
            [&first.handle],
        )?;
        db.execute(
            "UPDATE detections SET candid=? WHERE handle<>?",
            [SECOND, &change.handle],
        )?;
        assert!(matches!(
            sync.read(&change.handle),
            Err(StoreError::Unavailable)
        ));
        Ok(())
    })
}

#[test]
fn revalidation_is_scoped_and_never_completes_an_unverified_live_time() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED)?;
        let mut live = store.fink(&revision, &report, Mode::Live)?;
        let one = Reply::Page {
            bytes: row(FIRST).into_bytes(),
            validator: Some(Validator::ETag(r#"W/"private-validator""#.into())),
            state: PageState::Last,
            synthetic: None,
        };
        let mut script = Script::new(
            "08:00:00",
            [one, Reply::NotModified, controlled(FIRST, PageState::Last)?],
        )?;
        let original = live.refresh(&mut script)?;
        assert_eq!(original.evaluation["attachments"][0]["state"], "unresolved");
        script.clock = at("08:10:00")?;
        let validated = live.refresh(&mut script)?;
        assert_eq!(
            script.validators,
            [None, Some(r#"W/"private-validator""#.to_owned())]
        );
        assert_eq!(
            validated.attempts[0].revalidated_from.as_ref(),
            Some(&original.handle)
        );
        assert_eq!(validated.attempts[0].sha256, original.attempts[0].sha256);
        assert_eq!(validated.last_success_at, Some(script.clock));
        assert!(!serde_json::to_string(&validated)?.contains("private-validator"));
        let wrong_mode = live.refresh(&mut script)?;
        assert_eq!(
            wrong_mode.attempts[0].outcome,
            Outcome::Failed(Failure::Format)
        );
        assert_eq!(wrong_mode.last_success_at, Some(script.clock));
        let pin = LookupPin {
            revision: &revision,
            report_sha256: &report,
            mode: Mode::Live,
            handle: &validated.handle,
        };
        let pins = [
            pin,
            LookupPin {
                handle: &wrong_mode.handle,
                ..pin
            },
        ];
        let evidence = store.receipt_evidence(&revision, script.clock, &pins)?;
        let [checked, rejected] = evidence.lookups() else {
            return Err("missing lookup scope".into());
        };
        assert!(rejected.responses.is_empty());
        assert!(matches!(rejected.failures.as_slice(), [failure]
            if failure.outcome == Outcome::Failed(Failure::Format)));
        let [reply] = checked.responses.as_slice() else {
            return Err("expected one revalidated response".into());
        };
        assert_eq!(reply.received_at, script.clock);
        assert_eq!(reply.revalidated_from.as_ref(), Some(&original.handle));
        let mut other = store.fink(&revision, &report, Mode::Synthetic)?;
        let result = other.refresh(&mut Script::new("08:15:00", [Reply::NotModified])?)?;
        assert_eq!(result.attempts[0].outcome, Outcome::Failed(Failure::Format));
        let synthetic = LookupPin {
            mode: Mode::Synthetic,
            handle: &result.handle,
            ..pin
        };
        assert!(matches!(
            store.receipt_evidence(&revision, at("08:15:00")?, &[synthetic]),
            Err(StoreError::DifferentProfile)
        ));
        Ok(())
    })
}

#[test]
fn frozen_inputs_bind_equal_response_bytes_to_the_exact_search_and_arrival() -> TestResult {
    use replay_evidence::core::{
        Mode::{StrictPublic, StrictReceived},
        lead::{Exclusion, Pair, Proposal, Sample},
        time::Tai,
    };
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, &format!("{POSITION} {NAMED}"))?;
        let mut sync = store.fink(&revision, &report, Mode::Live)?;
        let arrived = at("08:00:00.123456789")?;
        let mut script = Script::new("07:59:59", [page("[]"), page("[]")])?;
        script.response_time = Some(arrived);
        let saved = sync.refresh(&mut script)?;
        let [cone, history] = saved.attempts.as_slice() else {
            return Err("expected cone and named lookup".into());
        };
        assert_eq!(cone.sha256, history.sha256);
        drop(sync);
        drop(store);
        let store = SqliteStore::open(dir, Circulars)?;
        let pin = LookupPin {
            revision: &revision,
            report_sha256: &report,
            mode: Mode::Live,
            handle: &cone.handle,
        };
        let before = arrived - chrono::TimeDelta::nanoseconds(1);
        assert!(matches!(
            store.receipt_evidence(&revision, before, &[pin]),
            Err(StoreError::UnknownRevision)
        ));
        let other = "0".repeat(64);
        assert!(matches!(
            store.receipt_evidence(
                &revision,
                arrived,
                &[LookupPin {
                    report_sha256: &other,
                    ..pin
                }]
            ),
            Err(StoreError::UnknownRevision)
        ));
        let evidence = store.receipt_evidence(&revision, arrived, &[pin])?;
        let [lookup] = evidence.lookups() else {
            return Err("unexpected lookup count".into());
        };
        let [response] = lookup.responses.as_slice() else {
            return Err("unselected response".into());
        };
        assert_eq!(lookup.refresh, saved.refresh);
        assert_eq!(response.query, cone.query);
        assert_ne!(response.query, history.query);
        assert_eq!(response.page, 1);
        assert_eq!(response.sha256, cone.sha256);
        assert_eq!(response.requested_at, at("07:59:59")?);
        assert_eq!(response.received_at, arrived);
        assert_eq!(response.outcome, Outcome::Empty);
        let pair = Pair {
            episode: "episode",
            candidate: "candidate",
        };
        for mode in [StrictReceived, StrictPublic] {
            for (key, utc, exclusion) in [
                (&history.handle, arrived, Exclusion::UnavailableInputs),
                (&cone.handle, before, Exclusion::UnavailableInputs),
                (&cone.handle, arrived, Exclusion::NoMention),
            ] {
                let proposal = Proposal {
                    pair,
                    at: Tai::from_utc(utc).ok_or("unsupported time")?,
                    inputs: &[key],
                };
                assert_eq!(
                    evidence.lead(mode, pair, Sample::CoveredMatch, &[proposal], &[]),
                    Err(exclusion)
                );
            }
        }
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        db.execute(
            "UPDATE events SET query='{}' WHERE handle=?",
            [&cone.handle],
        )?;
        assert!(matches!(
            store.receipt_evidence(&revision, arrived, &[pin]),
            Err(StoreError::Unavailable)
        ));
        Ok(())
    })
}

#[test]
fn damaged_evidence_and_schema_drift_are_unavailable_while_circulars_stay_readable() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let first = sync.refresh(&mut Script::new("08:00:00", [page("[]")])?)?;
        let next = sync.refresh(&mut Script::new("08:10:00", [page(row(FIRST))])?)?;
        with_scratch(|target| {
            use replay_evidence::adapters::sqlite::recovery::{backup, restore};
            let generation = target.join("good");
            backup(dir, &generation)?;
            for (i, damage) in [
                "DELETE FROM variants",
                "DELETE FROM variants; DELETE FROM variant_sets",
                "INSERT INTO variants SELECT 0,candid,science,received_at,handle,row_number FROM variants",
                "INSERT INTO variant_sets VALUES(0,'999',printf('%064d',0))",
            ].iter().enumerate() {
                let fresh = target.join(format!("copy-{i}"));
                restore(&generation, &fresh)?;
                let copy = fresh.join("workspace");
                Connection::open(copy.join("fink.sqlite3"))?.execute_batch(damage)?;
                let bad = target.join(format!("invalid-{i}"));
                assert!(backup(&copy, &bad).is_err(), "{damage}");
                assert!(!bad.join("snapshot").exists());
            }
            Ok(())
        })?;
        let path = dir.join("blobs").join(
            next.attempts[0]
                .sha256
                .as_ref()
                .ok_or("missing page digest")?,
        );
        std::fs::write(&path, b"[]")?;
        assert!(matches!(
            sync.read(&next.handle),
            Err(StoreError::Unavailable)
        ));
        assert_eq!(sync.read(&first.handle)?.evaluation, first.evaluation);
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        db.execute(
            "UPDATE events SET received_at='2026-03-21T00:00:00Z' WHERE handle=?",
            [&first.handle],
        )?;
        assert!(matches!(
            sync.read(&first.handle),
            Err(StoreError::Unavailable)
        ));
        drop(sync);
        for change in [
            "PRAGMA user_version=9",
            "PRAGMA user_version=1; UPDATE migrations SET sha256='wrong'",
        ] {
            db.execute_batch(change)?;
            assert!(matches!(
                store.fink(&revision, &report, Mode::Synthetic),
                Err(StoreError::SchemaDrift)
            ));
        }
        assert_eq!(
            store.cases(&revision, at("04:35:00")?)?.reports[0]
                .receipt()
                .ok_or("missing receipt")?
                .sha256,
            report
        );
        Ok(())
    })
}

#[test]
fn each_batch_caps_pages_and_objects_and_keeps_remaining_work() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let objects = (0..11)
            .map(|id| json!({"i:objectId":format!("ZTFz{id:02}")}))
            .collect::<Vec<_>>();
        let more = || Reply::Page {
            bytes: b"[]".to_vec(),
            state: PageState::More,
            validator: None,
            synthetic: None,
        };
        let mut script = Script::new(
            "08:00:00",
            [page(serde_json::to_vec(&objects)?), more(), more()],
        )?;
        let first = sync.refresh(&mut script)?;
        assert_eq!(first.progress, Progress::Pending);
        assert_eq!(first.evaluation["requests"][1]["nextPage"], 3);
        script.replies.extend((0..11).map(|_| page("[]")));
        let next = sync.retry(&first.handle, &mut script)?;
        assert_eq!(script.calls[3], ("ZTFz00".into(), 3));
        assert_eq!(script.calls.len(), 13);
        assert_eq!(next.progress, Progress::Pending);
        let final_view = sync.retry(&next.handle, &mut script)?;
        assert_eq!(script.calls.last(), Some(&("ZTFz10".into(), 1)));
        assert_eq!(final_view.progress, Progress::Complete);
        Ok(())
    })
}

#[test]
fn stopped_partial_and_empty_outcomes_remain_distinct_without_raw_diagnostics() -> TestResult {
    use replay_evidence::core::{
        Mode::{StrictPublic, StrictReceived},
        lead::{Exclusion, Pair, Proposal, Sample},
    };
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        // The input budget still rejects more than 100,000 unknown fields.
        let fields = (0..200)
            .map(|i| format!(r#""extra{i}":0,"#))
            .collect::<String>();
        let wide = row(FIRST).replace('{', &format!("{{{fields}"));
        let excess = vec![wide.trim_matches(['[', ']']); 501].join(",");
        for (reply, expected) in [
            (failed(Failure::Denied), Failure::Denied),
            (failed(Failure::Uncovered), Failure::Uncovered),
            (failed(Failure::Pending), Failure::Pending),
            (failed(Failure::Redirect), Failure::Redirect),
            (page("secret"), Failure::Format),
            (
                Reply::ReferenceOnly(b"restricted-secret".to_vec()),
                Failure::Restricted,
            ),
            (page(" ".repeat(MAX_DATA_BYTES + 1)), Failure::Oversize),
            (page(format!("[{excess}]")), Failure::EvaluationTooLarge),
        ] {
            let mut script = Script::new("08:00:00", [reply])?;
            let result = sync.refresh(&mut script)?;
            assert_eq!(result.progress, Progress::Stopped);
            assert!(!result.assessment_limited);
            assert_eq!(result.attempts[0].outcome, Outcome::Failed(expected));
            if expected == Failure::Restricted {
                let sha = result.attempts[0]
                    .sha256
                    .as_ref()
                    .ok_or("missing restricted reply digest")?;
                assert!(!dir.join("blobs").join(sha).exists());
            }
            assert_eq!(
                sync.retry(&result.handle, &mut script)?.handle,
                result.handle
            );
            assert!(!serde_json::to_string(&result)?.contains("secret"));
        }
        let truncated = sync.refresh(&mut Script::new(
            "08:01:00",
            [controlled(FIRST, PageState::Truncated)?],
        )?)?;
        assert_eq!(truncated.progress, Progress::Partial);
        assert_eq!(truncated.attempts[0].outcome, Outcome::Truncated);
        assert_eq!(
            truncated.evaluation["attachments"][0]["state"],
            "incompleteCoverage"
        );
        let empty = sync.refresh(&mut Script::new("08:02:00", [page("[]")])?)?;
        assert_eq!(empty.attempts[0].outcome, Outcome::Empty);
        // Partial responses can date the exact rows actually captured.
        // Only a completed page can supply an empty result.
        let mut live = store.fink(&revision, &report, Mode::Live)?;
        for (text, state, expected) in [
            (row(FIRST), PageState::Truncated, Some(Outcome::Truncated)),
            (
                row(FIRST).replace('[', "[{},"),
                PageState::Last,
                Some(Outcome::Partial),
            ),
            ("[{}]".into(), PageState::Last, None),
            ("[]".into(), PageState::Last, Some(Outcome::Empty)),
            ("[]".into(), PageState::Truncated, None),
            ("[]".into(), PageState::More, None),
        ] {
            let reply = Reply::Page {
                bytes: text.into_bytes(),
                state,
                synthetic: None,
                validator: None,
            };
            let mut script = Script::new("08:03:00", [reply])?;
            if state == PageState::More {
                script.replies.push_back(page(row(FIRST)));
            }
            let mut saved = live.refresh(&mut script)?;
            if state == PageState::More {
                let [first, second] = saved.attempts.as_slice() else {
                    return Err("empty page prevented continuation".into());
                };
                assert_eq!(second.page, 2);
                assert_eq!(saved.progress, Progress::Complete);
                saved = live.read(&first.handle)?;
            }
            let pin = LookupPin {
                revision: &revision,
                report_sha256: &report,
                mode: Mode::Live,
                handle: &saved.handle,
            };
            let evidence = store.receipt_evidence(&revision, saved.cutoff, &[pin])?;
            let [lookup] = evidence.lookups() else {
                return Err("missing pinned lookup".into());
            };
            let pair = Pair {
                episode: "episode",
                candidate: "candidate",
            };
            let proposals = [Proposal {
                pair,
                at: evidence.through(),
                inputs: &[pin.handle],
            }];
            for mode in [StrictReceived, StrictPublic] {
                let exclusion = if expected.is_some() {
                    Exclusion::NoMention
                } else {
                    Exclusion::UnavailableInputs
                };
                assert_eq!(
                    evidence.lead(mode, pair, Sample::CoveredMatch, &proposals, &[]),
                    Err(exclusion),
                    "{state:?} page, expected usable response {expected:?}"
                );
            }
            assert_eq!(saved.received_at, expected.map(|_| saved.cutoff));
            assert_eq!(lookup.progress, saved.progress);
            assert_eq!(
                lookup.quarantined.len(),
                usize::from(expected.is_none() && state == PageState::Last)
            );
            if expected.is_none() && state != PageState::Last {
                assert!(
                    matches!(lookup.incomplete_empty.as_slice(), [a] if a.handle == pin.handle)
                );
                assert_eq!(
                    lookup.progress,
                    if state == PageState::More {
                        Progress::Pending
                    } else {
                        Progress::Partial
                    }
                );
            }
            assert!(
                evidence
                    .lookups()
                    .iter()
                    .flat_map(|l| &l.responses)
                    .map(|a| a.outcome)
                    .eq(expected)
            );
        }
        Ok(())
    })
}

#[test]
fn one_provider_writer_releases_sqlite_and_stops_on_a_page_of_unknown_rows() -> TestResult {
    struct DuringFetch {
        db: Connection,
        other: replay_evidence::adapters::sqlite::Fink,
        probe: Script,
    }
    impl Transport for DuringFetch {
        fn now(&self) -> UtcTime {
            self.probe.now()
        }
        fn fetch(&mut self, request: Request<'_>) -> Reply {
            assert!(matches!(request.query, Lookup::Cone(_)));
            let lock = self.db.execute_batch("BEGIN EXCLUSIVE; ROLLBACK;");
            assert!(lock.is_ok(), "database locked during fetch: {lock:?}");
            let blocked = self.other.refresh(&mut self.probe);
            assert!(matches!(blocked, Err(StoreError::InvalidOperation)));
            let latest = self.other.latest();
            assert!(
                matches!(&latest, Ok(Some(run)) if run.attempts.is_empty()),
                "expected a pending snapshot without attempts during fetch: {latest:?}"
            );
            page(r#"[{"secret":"not a data row"}]"#)
        }
    }
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, &format!("{POSITION} {NAMED}"))?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut transport = DuringFetch {
            db: Connection::open(dir.join("fink.sqlite3"))?,
            other: store.fink(&revision, &report, Mode::Synthetic)?,
            probe: Script::new("08:00:00", [])?,
        };
        let stopped = sync.refresh(&mut transport)?;
        assert_eq!(stopped.progress, Progress::Stopped);
        assert_eq!(stopped.counts.rejected_rows, 1);
        assert!(!serde_json::to_string(&stopped)?.contains("secret"));
        assert_eq!(stopped.evaluation["requests"][1]["nextPage"], 1);
        Ok(())
    })
}

#[test]
fn same_detection_across_report_and_revision_can_only_oppose_the_current_measurement() -> TestResult
{
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let first = sync.refresh(&mut Script::new(
            "08:00:00",
            [page(CONE), page(row(FIRST))],
        )?)?;
        let source = json!({"circularId":22,"format":"text/plain","body":NAMED});
        let next = store
            .import_circular(at("04:36:00")?, source.to_string().as_bytes(), None)?
            .revision
            .ok_or("missing fixture revision")?;
        let cases = store.cases(&next, at("04:36:00")?)?;
        let other = cases
            .reports
            .last()
            .and_then(|r| r.receipt())
            .ok_or("missing receipt")?;
        let mut named = store.fink(&next, &other.sha256, Mode::Synthetic)?;
        let changed = row(FIRST).replace("19.699455", "19.7");
        let before = named.refresh(&mut Script::new("07:00:00", [page(changed.as_str())])?)?;
        assert!(before.previous_variants.is_empty());
        let later = named.refresh(&mut Script::new("09:00:00", [page(changed.as_str())])?)?;
        assert_eq!(
            later.evaluation["attachments"][0]["state"],
            "conflictingDetection"
        );
        assert_eq!(later.previous_variants[0].handle, first.handle);
        assert_eq!(later.evaluation["spatial"], json!([]));
        assert_eq!(named.read(&before.handle)?.evaluation, before.evaluation);
        assert!(named.read(&first.handle).is_err());
        let live = store
            .fink(&next, &other.sha256, Mode::Live)?
            .refresh(&mut Script::new("10:00:00", [page(changed.as_str())])?)?;
        assert!(live.previous_variants.is_empty());
        let new_revision = store
            .fink(&next, &report, Mode::Synthetic)?
            .refresh(&mut Script::new("11:00:00", [page(CONE), page(changed)])?)?;
        assert_eq!(new_revision.evaluation["spatial"][0]["candidate"], false);
        Ok(())
    })
}

#[test]
fn local_gaps_leave_independent_queries_and_their_retry_budget_available() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(
            &mut store,
            &format!("{POSITION} {NAMED} ZTFaaa is a candidate."),
        )?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut script = Script::new(
            "08:00:00",
            [
                failed(Failure::Pending),
                failed(Failure::Uncovered),
                failed(Failure::Timeout),
            ],
        )?;
        let blocked = sync.refresh(&mut script)?;
        assert_eq!(
            script.calls,
            [
                ("cone".into(), 1),
                ("ZTFaaa".into(), 1),
                ("ZTFtest".into(), 1)
            ]
        );
        assert_eq!(blocked.progress, Progress::Deferred);
        let later = sync.retry(
            &blocked.handle,
            &mut Script::new("08:05:00", [failed(Failure::Timeout)])?,
        )?;
        assert_eq!(later.progress, Progress::Deferred);
        let mut final_call = Script::new("08:06:00", [controlled(FIRST, PageState::Last)?])?;
        let resolved = sync.retry(&blocked.handle, &mut final_call)?;
        assert_eq!(resolved.progress, Progress::Partial);
        assert_eq!(resolved.evaluation["attachments"][0]["state"], "attached");
        assert_eq!(
            sync.retry(&blocked.handle, &mut final_call)?.handle,
            resolved.handle
        );
        let denied = sync.refresh(&mut Script::new("09:00:00", [failed(Failure::Denied)])?)?;
        assert_eq!(denied.progress, Progress::Stopped);
        Ok(())
    })
}

#[test]
fn only_a_single_entity_tag_or_http_date_can_revalidate_bytes() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED)?;
        let mut sync = store.fink(&revision, &report, Mode::Live)?;
        for (validator, valid) in [
            (Validator::ETag("*".into()), false),
            (Validator::ETag("unquoted".into()), false),
            (Validator::ETag(r#""one", "two""#.into()), false),
            (Validator::ETag(r#""space inside""#.into()), false),
            (Validator::LastModified("yesterday".into()), false),
            (
                Validator::LastModified("Sun, 31 Feb 2020 08:00:00 GMT".into()),
                false,
            ),
            (
                Validator::LastModified("Sun, 22 Mar 2026 08:00:00 GMT".into()),
                true,
            ),
            (Validator::ETag(r#""strong""#.into()), true),
        ] {
            let one = Reply::Page {
                bytes: row(FIRST).into_bytes(),
                validator: Some(validator),
                state: PageState::Last,
                synthetic: None,
            };
            let mut script = Script::new("08:00:00", [one, Reply::NotModified])?;
            sync.refresh(&mut script)?;
            let refreshed = sync.refresh(&mut script)?;
            assert_eq!(script.validators[1].is_some(), valid);
            assert_eq!(refreshed.progress == Progress::Complete, valid);
        }
        Ok(())
    })
}

#[test]
fn a_repeat_is_not_a_new_dependency_of_every_later_snapshot() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED)?;
        let mut sync = store.fink(&revision, &report, Mode::Live)?;
        let first = Reply::Page {
            bytes: row(FIRST).into_bytes(),
            validator: Some(Validator::ETag(r#""repeat""#.into())),
            state: PageState::Last,
            synthetic: None,
        };
        let mut script = Script::new(
            "08:00:00",
            [
                first,
                Reply::NotModified,
                Reply::NotModified,
                Reply::NotModified,
            ],
        )?;
        sync.refresh(&mut script)?;
        let duplicate = sync.refresh(&mut script)?;
        sync.refresh(&mut script)?;
        let last = sync.refresh(&mut script)?;
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        db.execute(
            "UPDATE detections SET candid=? WHERE handle=?",
            [SECOND, &duplicate.handle],
        )?;
        assert_eq!(sync.read(&last.handle)?.evaluation, last.evaluation);
        assert!(sync.read(&duplicate.handle).is_err());
        Ok(())
    })
}

#[test]
fn prior_conflicts_participate_in_the_same_budget_before_and_after_publication() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let body = (0..25)
            .map(|i| POSITION.replace("149.9287", &format!("149.9287{i:02}")))
            .collect::<Vec<_>>()
            .join(" ");
        let (revision, report) = selected(&mut store, &body)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut run = |time, reply| -> TestResult<_> {
            let mut script = Script::new(time, [])?;
            script.replies.extend((0..25).map(|_| page(CONE)));
            script.replies.push_back(reply);
            let mut result = sync.refresh(&mut script)?;
            while result.progress == Progress::Pending {
                result = sync.retry(&result.handle, &mut script)?;
            }
            assert_eq!(script.calls.len(), 26);
            Ok(result)
        };
        let original = run("08:00:00", page(row(FIRST)))?;
        let changed = row(FIRST).replace("19.699455", "19.7");
        let repeated = vec![&changed[1..changed.len() - 1]; 4001].join(",");
        let stopped = run("09:00:00", page(format!("[{repeated}]")))?;
        assert_eq!(stopped.progress, Progress::Stopped);
        assert!(stopped.assessment_limited);
        assert_eq!(
            stopped.attempts.last().map(|a| a.outcome),
            Some(Outcome::Accepted)
        );
        assert_eq!(stopped.previous_variants[0].handle, original.handle);
        assert_eq!(stopped.evaluation["conflictingCandids"], json!([FIRST]));
        assert_eq!(stopped.evaluation["spatial"], json!([]));
        let view = store.assessed_cases(
            &revision,
            at("09:00:00")?,
            Some(LookupPin {
                revision: &revision,
                report_sha256: &report,
                mode: Mode::Synthetic,
                handle: &stopped.handle,
            }),
        )?;
        assert!(view.assessment.limited && view.assessment.decisions.is_empty());
        assert!(
            view.lookup
                .ok_or("missing pinned lookup")?
                .assessment_limited
        );
        assert_eq!(
            stopped.evaluation["requests"][25]["pages"][0]["detections"]
                .as_array()
                .map(Vec::len),
            Some(4001)
        );
        assert_eq!(stopped.last_success_at, Some(original.cutoff));
        assert_eq!(
            sync.latest()?.ok_or("missing latest Fink snapshot")?.handle,
            stopped.handle
        );
        assert_eq!(sync.read(&stopped.handle)?.progress, Progress::Stopped);
        Ok(())
    })
}

#[test]
fn retry_before_a_pending_receipt_cannot_publish_or_refetch_it() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let deferred = sync.refresh(&mut Script::new("08:00:00", [failed(Failure::Timeout)])?)?;
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        db.execute_batch(
            "CREATE TRIGGER stop BEFORE INSERT ON detections
            BEGIN SELECT RAISE(ABORT,'interruption'); END;",
        )?;
        assert!(
            sync.retry(
                &deferred.handle,
                &mut Script::new("09:00:00", [page(row(FIRST))])?
            )
            .is_err()
        );
        db.execute_batch("DROP TRIGGER stop")?;
        let early = sync.retry(&deferred.handle, &mut Script::new("08:30:00", [])?);
        assert_eq!(
            sync.latest()?.ok_or("missing latest Fink snapshot")?.handle,
            deferred.handle
        );
        assert!(early.is_err());
        let done = sync.retry(&deferred.handle, &mut Script::new("09:00:00", [])?)?;
        assert_eq!(done.progress, Progress::Complete);
        Ok(())
    })
}

#[test]
fn effective_provider_wait_is_reported_without_rewriting_the_saved_deadline() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let wait = |time| Reply::Failed {
            reason: Failure::RateLimited,
            retry_after: Some(time),
        };
        let early = sync.refresh(&mut Script::new("08:00:00", [wait(at("08:03:00")?)])?)?;
        sync.refresh(&mut Script::new("08:03:00", [wait(at("08:10:00")?)])?)?;
        let held = sync.retry(&early.handle, &mut Script::new("08:05:00", [])?)?;
        assert_eq!(held.progress, Progress::Deferred);
        assert_eq!(held.retry_at, Some(at("08:10:00")?));
        assert_eq!(sync.read(&early.handle)?.retry_at, Some(at("08:03:00")?));
        let complete = sync.retry(&early.handle, &mut Script::new("08:10:00", [page("[]")])?)?;
        assert_eq!(complete.retry_at, None);
        assert_eq!(complete.progress, Progress::Complete);
        Ok(())
    })
}

#[test]
fn an_untrustworthy_variant_index_cannot_make_a_changed_measurement_unique() -> TestResult {
    for damage in [
        "UPDATE variants SET received_at='2099-01-01T00:00:00Z'",
        "UPDATE variants SET candid='77'",
        "UPDATE variants SET synthetic=0",
        "DELETE FROM variants",
        "DELETE FROM variants; DELETE FROM variant_sets",
    ] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let (revision, report) = selected(&mut store, NAMED)?;
            let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
            let original = sync.refresh(&mut Script::new("08:00:00", [page(row(FIRST))])?)?;
            let db = Connection::open(dir.join("fink.sqlite3"))?;
            db.execute_batch(damage)?;
            let result = sync.refresh(&mut Script::new(
                "09:00:00",
                [controlled(FIRST, PageState::Last)?],
            )?);
            assert!(matches!(result, Err(StoreError::Unavailable)), "{damage}");
            assert_eq!(sync.read(&original.handle)?.evaluation, original.evaluation);
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn conflicts_arriving_between_history_pages_cannot_strand_success_or_failure() -> TestResult {
    let changed = row(FIRST).replace("19.699455", "19.7");
    for (last, expected) in [
        (page("[]"), Outcome::Empty),
        (failed(Failure::Timeout), Outcome::Failed(Failure::Timeout)),
        (page(changed.as_str()), Outcome::Accepted),
    ] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let body = (0..25)
                .map(|i| POSITION.replace("149.9287", &format!("149.9287{i:02}")))
                .collect::<Vec<_>>()
                .join(" ");
            let (revision, report) = selected(&mut store, &body)?;
            let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
            let one = row(FIRST);
            let repeated = vec![&one[1..one.len() - 1]; 4001].join(",");
            let mut script = Script::new("08:00:00", [])?;
            script.replies.extend((0..25).map(|_| page(CONE)));
            script.replies.push_back(Reply::Page {
                bytes: format!("[{repeated}]").into_bytes(),
                state: PageState::More,
                synthetic: None,
                validator: None,
            });
            script.replies.push_back(failed(Failure::Timeout));
            let mut before = sync.refresh(&mut script)?;
            while before.progress == Progress::Pending {
                before = sync.retry(&before.handle, &mut script)?;
            }
            assert_eq!(before.progress, Progress::Deferred);
            let source = json!({"circularId":22,"format":"text/plain","body":NAMED});
            let other = store
                .import_circular(at("08:30:00")?, source.to_string().as_bytes(), None)?
                .revision
                .ok_or("missing fixture revision")?;
            let cases = store.cases(&other, at("08:30:00")?)?;
            let receipt = cases
                .reports
                .last()
                .and_then(|r| r.receipt())
                .ok_or("missing receipt")?;
            // Either a separate search or the last page itself supplies
            // the contradiction that puts the comparisons over budget.
            if expected != Outcome::Accepted {
                store
                    .fink(&other, &receipt.sha256, Mode::Synthetic)?
                    .refresh(&mut Script::new("09:00:00", [page(changed.as_str())])?)?;
            }
            let stopped = sync.retry(&before.handle, &mut Script::new("10:00:00", [last])?)?;
            assert!(stopped.assessment_limited);
            assert_eq!(stopped.attempts.last().map(|a| a.outcome), Some(expected));
            assert_eq!(stopped.progress, Progress::Stopped);
            assert_eq!(stopped.evaluation["conflictingCandids"], json!([FIRST]));
            assert_eq!(stopped.evaluation["spatial"], json!([]));
            assert_eq!(stopped.counts.conflicted, 1);
            assert_eq!(stopped.counts.accepted, 0);
            assert_eq!(stopped.last_success_at, None);
            drop(sync);
            let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
            assert_eq!(
                sync.latest()?.ok_or("missing latest Fink snapshot")?.handle,
                stopped.handle
            );
            assert_eq!(
                sync.retry(&before.handle, &mut Script::new("11:00:00", [])?)?
                    .handle,
                stopped.handle
            );
            assert_eq!(sync.read(&before.handle)?.evaluation, before.evaluation);
            if expected == Outcome::Accepted {
                let pinned = sync.read(&stopped.handle)?;
                let history = &pinned.evaluation["requests"][25];
                assert_eq!(history["pages"][1]["detections"][0]["mag"], "19.7");
                assert_eq!(history["nextPage"], json!(null));
                let later = store
                    .fink(&other, &receipt.sha256, Mode::Synthetic)?
                    .refresh(&mut Script::new("11:00:00", [page(one)])?)?;
                assert_eq!(later.previous_variants[0].handle, stopped.handle);
                assert_eq!(later.evaluation["conflictingCandids"], json!([FIRST]));
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn unchecked_witnesses_cannot_turn_into_accepted_detections_on_resume() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let ids = ["1", "2", "3", "4", "5", "6", "7"];
        let rows = ids.map(|id| row(id).trim_matches(['[', ']']).to_owned());
        let first = Reply::Page {
            bytes: format!("[{},{}]", rows.join(","), rows[0]).into_bytes(),
            state: PageState::More,
            synthetic: None,
            validator: None,
        };
        let before = sync.refresh(&mut Script::new(
            "08:00:00",
            [first, failed(Failure::Timeout)],
        )?)?;
        assert_eq!(before.counts.accepted, ids.len());
        assert_eq!(before.counts.repeated, 1);
        // Each earlier witness is individually valid, but together they
        // exceed the 32 MiB verification budget for the final receipt.
        for id in ids {
            let mut bytes = row(id).replace("19.699455", "19.7").into_bytes();
            bytes.resize(48 * 1024 * 1024 / 10, b' ');
            let changed = Reply::Page {
                bytes,
                state: PageState::Last,
                synthetic: None,
                validator: None,
            };
            let other = sync.refresh(&mut Script::new("09:00:00", [changed])?)?;
            assert_eq!(other.counts.conflicted, 1);
        }
        let stopped = sync.retry(&before.handle, &mut Script::new("10:00:00", [page("[]")])?)?;
        assert!(stopped.assessment_limited);
        assert_eq!(stopped.counts.accepted, 0);
        assert_eq!(stopped.counts.repeated, 0);
        assert_eq!(
            stopped.attempts.last().map(|a| a.outcome),
            Some(Outcome::Empty)
        );
        assert_eq!(stopped.progress, Progress::Stopped);
        assert!(stopped.previous_variants.is_empty());
        assert_eq!(stopped.evaluation["attachments"], json!([]));
        drop(sync);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        assert_eq!(sync.read(&before.handle)?.counts.accepted, ids.len());
        let replay = sync.retry(&before.handle, &mut Script::new("11:00:00", [])?)?;
        assert_eq!(replay.handle, stopped.handle);
        assert_eq!(replay.counts.accepted, 0);
        assert_eq!(replay.evaluation, stopped.evaluation);
        Ok(())
    })
}

#[test]
fn unsupported_trigger_dates_cannot_establish_exposure_order() -> TestResult {
    for day in ["1971-12-31", "2027-06-28"] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let body = format!("{POSITION} EP260321a: WXT trigger 01:00:00 UTC on {day}.");
            let (revision, report) = selected(&mut store, &body)?;
            let saved =
                store
                    .fink(&revision, &report, Mode::Synthetic)?
                    .refresh(&mut Script::new(
                        "08:00:00",
                        [page(CONE), controlled(FIRST, PageState::Last)?],
                    )?)?;
            let pin = LookupPin {
                revision: &revision,
                report_sha256: &report,
                mode: Mode::Synthetic,
                handle: &saved.handle,
            };
            let view = store.assessed_cases(&revision, at("08:00:00")?, Some(pin))?;
            let decision = &view.assessment.decisions[0];
            assert_eq!(
                decision.observations[0].timing,
                replay_evidence::core::correlation::Timing::Unresolved
            );
            assert_eq!(decision.state, Unresolved);
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn pinned_rows_reassess_a_shifted_position_without_claiming_another_search() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let trigger = "EP260321a: WXT trigger 01:00:00 UTC on 2026-03-22.";
        let (revision, report) = selected(&mut store, &format!("{POSITION} {trigger}"))?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let saved = sync.refresh(&mut Script::new(
            "08:00:00",
            [page(CONE), controlled(FIRST, PageState::Last)?],
        )?)?;
        let pin = Some(LookupPin {
            revision: &revision,
            report_sha256: &report,
            mode: Mode::Synthetic,
            handle: &saved.handle,
        });
        assert!(matches!(
            store.assessed_cases(&revision, at("07:59:59")?, pin),
            Err(StoreError::UnknownRevision)
        ));
        let original = store
            .assessed_cases(&revision, at("08:00:00")?, pin)?
            .assessment;
        assert_eq!(original.decisions[0].state, Proposed);
        assert!(original.decisions[0].support.is_empty());
        assert_eq!(original.decisions[0].observations[0].candid, FIRST);
        let query: EventFilter = serde_json::from_value(json!({
            "name":"ZTFtest", "instrument":"ZTF", "status":"proposed"
        }))?;
        store.acknowledge_events(&revision)?;
        let selected = store.events_at(&revision, at("08:00:00")?, pin, &query)?;
        assert_eq!(selected.event_index.visible, [0]);
        assert_eq!(selected.event_index.mapped, 0);
        assert_eq!(selected.assessed.assessment, original);
        assert!(serde_json::to_value(selected)?.get("visit").is_none());
        let reports = store
            .latest_events(&query)?
            .ok_or("missing latest event view")?;
        assert!(reports.event_index.visible.is_empty());
        assert!(reports.visit.ok_or("missing visit")?.changes.is_empty());
        assert!(matches!(
            store.events_at(&revision, at("07:59:59")?, pin, &query),
            Err(StoreError::UnknownRevision)
        ));
        let mut last = String::new();
        for (t, version, ra) in [("09:00:00", 2, "155"), ("10:00:00", 3, "149.9287")] {
            let body = format!("{} {trigger}", POSITION.replace("149.9287", ra));
            let correction =
                json!({"circularId":44075,"version":version,"format":"text/plain","body":body});
            last = store
                .import_circular(at(t)?, correction.to_string().as_bytes(), None)?
                .revision
                .ok_or("missing fixture revision")?;
        }
        let view = store.assessed_cases(&last, at("10:00:00")?, pin)?;
        assert_eq!(view.view.reconciliation.work.len(), 3);
        let changes = &view.assessment.decisions;
        assert_eq!(changes.len(), 3);
        assert_eq!(changes[1].state, Withdrawn);
        assert_eq!(changes[1].at, at("09:00:00")?);
        assert!(!changes[1].observations[0].inside);
        assert_eq!(changes[1].observations[0].position.report, 1);
        assert_eq!(changes[1].observations[0].queried.report, 0);
        assert_eq!(changes[2].state, Proposed);
        assert_eq!(changes[2].at, at("10:00:00")?);
        assert_eq!(
            view.lookup.ok_or("missing pinned lookup")?.handle,
            saved.handle
        );
        assert!(
            store
                .assessed_cases(&last, at("10:00:00")?, None)?
                .assessment
                .decisions
                .is_empty()
        );
        sync.refresh(&mut Script::new("11:00:00", [page("[]")])?)?;
        assert_eq!(
            original,
            store
                .assessed_cases(&revision, at("08:00:00")?, pin)?
                .assessment
        );
        let db = Connection::open(dir.join("evidence.sqlite3"))?;
        db.execute(
            "UPDATE revisions SET cutoff=(SELECT cutoff FROM revisions WHERE handle=?) WHERE handle=?",
            [&revision, &last],
        )?;
        assert!(matches!(
            store.fink(&last, &report, Mode::Synthetic),
            Err(StoreError::Unavailable)
        ));
        assert!(matches!(
            store.saved_fink(&last, &report, Mode::Synthetic, None),
            Err(StoreError::Unavailable)
        ));
        assert_eq!(
            store
                .assessed_cases(&last, at("08:00:00")?, pin)?
                .assessment,
            original
        );
        // Even a matching truncated evaluation and member list must not
        // erase the later origins of this publication.
        db.execute(
            "DELETE FROM members WHERE revision=? AND operation NOT IN (SELECT operation FROM members WHERE revision=?)",
            [&last, &revision],
        )?;
        db.execute(
            "UPDATE revisions SET evaluation=(SELECT evaluation FROM revisions WHERE handle=?) WHERE handle=?",
            [&revision, &last],
        )?;
        assert!(matches!(
            store.fink(&last, &report, Mode::Synthetic),
            Err(StoreError::Unavailable)
        ));
        Ok(())
    })
}

#[test]
fn multiple_neighbours_retain_their_rows_and_only_distinct_follow_up_exposures_add_support()
-> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let body = format!("{POSITION} EP260321a: WXT trigger 01:00:00 UTC on 2026-03-22.");
        let (revision, report) = selected(&mut store, &body)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let cone = r#"[{"i:objectId":"ZTFtest"},{"i:objectId":"ZTFother"}]"#;
        let mut neighbour = controlled("42", PageState::Last)?;
        if let Reply::Page { ref mut bytes, .. } = neighbour {
            *bytes = row("42").replace("ZTFtest", "ZTFother").into_bytes();
        }
        let mut second = controlled(SECOND, PageState::Last)?;
        if let Reply::Page {
            synthetic: Some(ref mut timing),
            ..
        } = second
        {
            timing
                .start_utc_by_candid
                .insert(SECOND.into(), at("07:36:25")?);
        }
        let saved = sync.refresh(&mut Script::new(
            "08:00:00",
            [
                page(cone),
                neighbour,
                controlled(FIRST, PageState::More)?,
                second,
            ],
        )?)?;
        let pin = Some(LookupPin {
            revision: &revision,
            report_sha256: &report,
            mode: Mode::Synthetic,
            handle: &saved.handle,
        });
        let view = store.assessed_cases(&revision, at("08:00:00")?, pin)?;
        let ranked = view
            .assessment
            .current
            .iter()
            .map(|&i| &view.assessment.decisions[i])
            .collect::<Vec<_>>();
        assert_eq!(ranked.len(), 2);
        assert_eq!(
            (ranked[0].object.as_str(), ranked[0].state),
            ("ZTFtest", Supported)
        );
        assert_eq!(
            (ranked[1].object.as_str(), ranked[1].state),
            ("ZTFother", Proposed)
        );
        assert!(ranked[0].support.is_empty());
        let serialized = serde_json::to_value(ranked[0])?;
        assert_eq!(serialized["observations"][0]["candid"], FIRST);
        assert_eq!(serialized["observations"][1]["candid"], SECOND);
        let later = json!({"circularId":33,"format":"text/plain","body":"EP260321a: WXT trigger 08:00:00 UTC on 2026-03-22."});
        let revision2 = store
            .import_circular(at("09:00:00")?, later.to_string().as_bytes(), None)?
            .revision
            .ok_or("missing fixture revision")?;
        let revised = store
            .assessed_cases(&revision2, at("09:00:00")?, pin)?
            .assessment;
        for i in revised.current {
            assert_eq!(revised.decisions[i].state, Withdrawn);
            assert_eq!(revised.decisions[i].triggers.len(), 2);
        }
        Ok(())
    })
}

#[test]
fn the_named_attachment_survives_a_withdrawn_nomination_without_becoming_a_spatial_vote()
-> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let nomination = json!({"circularId":1,"version":1,"format":"text/plain","subject":"EP260321a","body":NAMED});
        let revision = store
            .import_circular(at("04:35:00")?, nomination.to_string().as_bytes(), None)?
            .revision
            .ok_or("missing fixture revision")?;
        let report = store
            .cases(&revision, at("04:35:00")?)?
            .reports
            .pop()
            .ok_or("missing nomination report")?;
        let receipt = report.receipt().ok_or("missing receipt")?;
        let mut sync = store.fink(&revision, &receipt.sha256, Mode::Synthetic)?;
        let saved = sync.refresh(&mut Script::new(
            "08:00:00",
            [controlled(FIRST, PageState::Last)?],
        )?)?;
        let pin = Some(LookupPin {
            revision: &revision,
            report_sha256: &receipt.sha256,
            mode: Mode::Synthetic,
            handle: &saved.handle,
        });
        let withdrawal = json!({"circularId":2,"version":1,"format":"text/plain","subject":"EP260321a",
            "body":"We withdraw the candidacy of ZTFtest in GCN 1 version 1."});
        let later = store
            .import_circular(at("10:00:00")?, withdrawal.to_string().as_bytes(), None)?
            .revision
            .ok_or("missing fixture revision")?;
        let view = store.assessed_cases(&later, at("10:00:00")?, pin)?;
        assert_eq!(
            view.lookup.ok_or("missing pinned lookup")?.evaluation["attachments"][0]["state"],
            "attached"
        );
        assert_eq!(view.assessment.decisions[0].state, Supported);
        assert_eq!(view.assessment.decisions[1].state, Withdrawn);
        assert!(
            view.assessment
                .decisions
                .iter()
                .all(|d| d.observations.is_empty())
        );
        Ok(())
    })
}

fn saved_position(store: &mut SqliteStore<Circulars>) -> TestResult<(String, String, String)> {
    let (revision, report) = selected(store, POSITION)?;
    let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
    let saved = sync.refresh(&mut Script::new(
        "08:00:00",
        [page(CONE), controlled(FIRST, PageState::Last)?],
    )?)?;
    Ok((revision, report, saved.handle))
}

#[test]
fn the_trigger_only_report_can_dispute_or_remove_the_timing_basis() -> TestResult {
    for version in [1, 2] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let (revision, report, handle) = saved_position(&mut store)?;
            let pin = Some(LookupPin {
                revision: &revision,
                report_sha256: &report,
                mode: Mode::Synthetic,
                handle: &handle,
            });
            let mut latest = String::new();
            for (time, v, body) in [
                (
                    "05:00:00",
                    1,
                    "EP260321a: WXT trigger 01:00:00 UTC on 2026-03-22.",
                ),
                ("09:00:00", version, "No trigger time is supplied."),
            ] {
                let trigger = json!({"circularId":2,"version":v,"format":"text/plain","body":body});
                latest = store
                    .import_circular(at(time)?, trigger.to_string().as_bytes(), None)?
                    .revision
                    .ok_or("missing fixture revision")?;
            }
            let view = store
                .assessed_cases(&latest, at("09:00:00")?, pin)?
                .assessment;
            assert_eq!(view.decisions[0].state, Proposed);
            let changed = &view.decisions[1];
            assert_eq!(changed.at, at("09:00:00")?);
            if version == 1 {
                assert_eq!(changed.state, Disputed);
                assert_eq!(
                    changed.conflicts.iter().copied().collect::<Vec<_>>(),
                    [1, 2]
                );
                assert_eq!(
                    changed.conflict_passages,
                    [ConflictPassage::Claim(changed.triggers[0])].into()
                );
            } else {
                assert_eq!(changed.state, Withdrawn);
                assert_eq!(
                    changed.replacements.iter().copied().collect::<Vec<_>>(),
                    [2]
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn a_new_canonical_representative_preserves_the_original_raw_lookup_pin() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report, handle) = saved_position(&mut store)?;
        let pin = Some(LookupPin {
            revision: &revision,
            report_sha256: &report,
            mode: Mode::Synthetic,
            handle: &handle,
        });
        let same = json!({"circularId":44075,"version":1,"format":"text/plain","body":POSITION});
        let latest = store
            .import_circular(
                at("04:35:00")?,
                &serde_json::to_vec_pretty(&same)?,
                Some("44075"),
            )?
            .revision
            .ok_or("missing fixture revision")?;
        let reports = store.cases(&latest, at("08:00:00")?)?.reports;
        assert_eq!(reports.len(), 1);
        assert_ne!(
            reports[0].receipt().ok_or("missing receipt")?.sha256,
            report
        );
        let view = store.assessed_cases(&latest, at("08:00:00")?, pin)?;
        assert_eq!(view.lookup_report, Some(0));
        assert_eq!(
            view.lookup.ok_or("missing pinned lookup")?.evaluation["scope"]["reportSha256"],
            report
        );
        assert_eq!(view.assessment.decisions[0].observations[0].candid, FIRST);
        Ok(())
    })
}

#[test]
fn backdating_the_loss_of_a_query_origin_preserves_other_assessments_and_the_pinned_rows()
-> TestResult {
    for (version, time) in [(1, "04:35:00"), (2, "04:30:00")] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let (revision, report, handle) = saved_position(&mut store)?;
            let pin = Some(LookupPin {
                revision: &revision,
                report_sha256: &report,
                mode: Mode::Synthetic,
                handle: &handle,
            });
            let earlier = json!({"circularId":44075,"version":version,"format":"text/plain","body":"No position supplied."});
            store.import_circular(at(time)?, earlier.to_string().as_bytes(), None)?;
            let other = json!({"circularId":5,"version":1,"format":"text/plain","subject":"EP260401a","body":"ZTFother is a candidate."});
            let latest = store
                .import_circular(at("09:00:00")?, other.to_string().as_bytes(), None)?
                .revision
                .ok_or("missing fixture revision")?;
            let view = store.assessed_cases(&latest, at("09:00:00")?, pin)?;
            assert!(view.view.reconciliation.work.is_empty());
            assert!(!view.assessment.limited);
            assert_eq!(view.lookup.ok_or("missing pinned lookup")?.handle, handle);
            assert_eq!(view.assessment.current.len(), 2);
            let current = view
                .assessment
                .current
                .iter()
                .map(|&i| &view.assessment.decisions[i])
                .collect::<Vec<_>>();
            assert_eq!(
                (current[0].object.as_str(), current[0].state),
                ("ZTFother", Supported)
            );
            assert_eq!(current[1].object, "ZTFtest");
            assert!(current[1].observations.is_empty());
            assert_eq!(current[1].uncompared.len(), 1);
            assert_eq!(current[1].uncompared[0].candid, FIRST);
            assert_eq!(
                Some(current[1].uncompared[0].queried.report),
                view.lookup_report
            );
            if version == 1 {
                assert_eq!(current[1].state, Disputed);
                assert_eq!(current[1].conflicts.len(), 2);
                assert_eq!(current[1].conflict_passages.len(), 1);
                let Some(ConflictPassage::Claim(origin)) = current[1].conflict_passages.first()
                else {
                    panic!("Missing contested position");
                };
                let position = &view.view.cases.reports[origin.report].claims[origin.claim];
                assert_eq!(position.kind, "position");
                assert_eq!(position.passage.text, POSITION.trim_end_matches('.'));
            } else {
                assert_eq!(current[1].state, Unresolved);
                assert!(current[1].replacements.contains(&0));
                let unrelated = json!({"circularId":44075,"version":2,"format":"text/plain",
                    "body":POSITION.replace("EP260321a","EP260402b")});
                let revision = store
                    .import_circular(at("09:30:00")?, unrelated.to_string().as_bytes(), None)?
                    .revision
                    .ok_or("missing fixture revision")?;
                let next = store
                    .assessed_cases(&revision, at("09:30:00")?, pin)?
                    .assessment;
                let old = &next.decisions[next.current[1]];
                assert_eq!(old.state, Unresolved);
                assert!(old.conflicts.is_empty());
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn replaying_one_of_two_conflicting_rows_preserves_the_page_without_an_extra_decision() -> TestResult
{
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION)?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut first = page(row(FIRST));
        let mut changed = page(row(FIRST).replace("19.699455", "19.8"));
        for reply in [&mut first, &mut changed] {
            if let Reply::Page { state, .. } = reply {
                *state = PageState::More;
            }
        }
        let partial = sync.refresh(&mut Script::new("08:00:00", [page(CONE), first, changed])?)?;
        let repeated = sync.retry(
            &partial.handle,
            &mut Script::new(
                "09:00:00",
                [page(row(FIRST).replace("19.699455", "19.6994550"))],
            )?,
        )?;
        let pin = Some(LookupPin {
            revision: &revision,
            report_sha256: &report,
            mode: Mode::Synthetic,
            handle: &repeated.handle,
        });
        let view = store.assessed_cases(&revision, at("09:00:00")?, pin)?;
        assert_eq!(
            view.lookup.ok_or("missing pinned lookup")?.evaluation["requests"][1]["pages"]
                .as_array()
                .map(Vec::len),
            Some(3)
        );
        assert_eq!(view.assessment.decisions.len(), 1);
        assert_eq!(view.assessment.decisions[0].state, Disputed);
        assert_eq!(view.assessment.decisions[0].observations.len(), 2);
        Ok(())
    })
}

#[test]
fn competing_circles_compare_the_same_supplied_row_across_an_unchanged_edition() -> TestResult {
    // Equal declinations give d = 2 asin(cos(dec) sin(delta_RA / 2)).
    let disjoint = ("155", 18256.194536, false);
    let overlapping = ("149.932", 11.879684, true);
    for (rivals, expected) in [
        (&[disjoint][..], Disputed),
        (&[overlapping][..], Proposed),
        (&[disjoint, overlapping][..], Disputed),
    ] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let far = rivals
                .iter()
                .map(|&(ra, _, _)| POSITION.replace("149.9287", ra))
                .collect::<Vec<_>>()
                .join(" ");
            let other_event = POSITION
                .replace("EP260321a", "EP260322b")
                .replace("149.9287", "149.9288");
            let body = format!(
                "{POSITION} {far} {other_event} EP260321a: WXT trigger 01:00:00 UTC on 2026-03-22."
            );
            let (revision, report) = selected(&mut store, &body)?;
            let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
            let mut script = Script::new(
                "08:00:00",
                [page(CONE), controlled(FIRST, PageState::Last)?],
            )?;
            for _ in 0..=rivals.len() {
                script.replies.push_front(page("[]"));
            }
            let saved = sync.refresh(&mut script)?;
            let pin = Some(LookupPin {
                revision: &revision,
                report_sha256: &report,
                mode: Mode::Synthetic,
                handle: &saved.handle,
            });
            let same = json!({"circularId":44075,"version":2,"format":"text/plain","body":body});
            let later = store
                .import_circular(at("09:00:00")?, same.to_string().as_bytes(), None)?
                .revision
                .ok_or("missing fixture revision")?;
            let view = store.assessed_cases(&later, at("09:00:00")?, pin)?;
            assert_eq!(view.assessment.decisions.len(), 2);
            for (edition, d) in view.assessment.decisions.iter().enumerate() {
                assert_eq!(d.event, "EP260321a");
                assert_eq!(d.observations.len(), 1 + rivals.len());
                let inside = &d.observations[0];
                assert!(inside.inside);
                assert_eq!(inside.rivals.len(), rivals.len());
                for (i, &(_, distance, overlap)) in rivals.iter().enumerate() {
                    let outside = &d.observations[i + 1];
                    let comparison = &inside.rivals[i];
                    assert!(!outside.inside);
                    assert_eq!(comparison.position, outside.position);
                    assert_eq!(comparison.overlap, overlap);
                    assert!((comparison.separation_arcsec - distance).abs() < 1e-6);
                }
                assert_eq!(d.state, expected);
                assert!(d.observations.iter().all(|o| o.cone == 1 + rivals.len()
                    && o.queried.report == 0
                    && o.position.report == edition));
            }
            let lookup = view.lookup.ok_or("missing pinned lookup")?;
            assert_eq!(
                lookup.evaluation["spatial"].as_array().map(Vec::len),
                Some(1)
            );
            assert_eq!(lookup.evaluation["spatial"][0]["inside"], false);
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn a_wide_revised_circle_can_compare_known_rows_but_an_unverified_frame_or_radius_cannot()
-> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let trigger = "EP260321a: WXT trigger 01:00:00 UTC on 2026-03-22.";
        let (revision, report) = selected(&mut store, &format!("{POSITION} {trigger}"))?;
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let saved = sync.refresh(&mut Script::new(
            "08:00:00",
            [page(CONE), controlled(FIRST, PageState::Last)?],
        )?)?;
        let pin = Some(LookupPin {
            revision: &revision,
            report_sha256: &report,
            mode: Mode::Synthetic,
            handle: &saved.handle,
        });
        let wide = POSITION.replace("10 arcsec", "30 arcsec");
        let mut later = String::new();
        for (time, version, position) in [
            ("09:00:00", 2, wide.as_str()),
            ("10:00:00", 3, &wide.replace(" (J2000)", "")),
            (
                "11:00:00",
                4,
                "EP260321a: FXT RA 149.9287 deg, Dec +0.4177 deg (J2000).",
            ),
        ] {
            let edited = json!({"circularId":44075,"version":version,"format":"text/plain","body":format!("{position} {trigger}")});
            later = store
                .import_circular(at(time)?, edited.to_string().as_bytes(), None)?
                .revision
                .ok_or("missing fixture revision")?;
        }
        let view = store.assessed_cases(&later, at("11:00:00")?, pin)?;
        assert_eq!(view.view.reconciliation.work.len(), 4);
        assert!(
            view.view.reconciliation.work[1..]
                .iter()
                .all(|w| w.deferred.is_some())
        );
        let changes = &view.assessment.decisions;
        assert_eq!(changes[1].state, Proposed);
        assert!(changes[1].observations[0].inside);
        assert_eq!(changes[1].observations[0].position.report, 1);
        assert_eq!(changes[1].observations[0].queried.report, 0);
        assert_eq!(changes.len(), 4);
        assert!(
            changes[2..]
                .iter()
                .all(|d| d.state == Withdrawn && d.observations.is_empty())
        );
        assert_eq!(
            view.lookup.ok_or("missing pinned lookup")?.attempts.len(),
            2
        );
        Ok(())
    })
}

#[test]
fn an_ineligible_lookup_cannot_reveal_its_report_hash_or_the_health_of_future_bytes() -> TestResult
{
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report, handle) = saved_position(&mut store)?;
        let pin = LookupPin {
            revision: &revision,
            report_sha256: &report,
            mode: Mode::Synthetic,
            handle: &handle,
        };
        let missing = "a".repeat(64);
        let hidden = || -> TestResult {
            for cutoff in ["04:34:59", "04:35:00", "07:59:59"] {
                for sha in [report.as_str(), missing.as_str()] {
                    let result = store.assessed_cases(
                        &revision,
                        at(cutoff)?,
                        Some(LookupPin {
                            report_sha256: sha,
                            ..pin
                        }),
                    );
                    assert!(
                        matches!(result, Err(StoreError::UnknownRevision)),
                        "unexpected lookup at {cutoff}: {result:?}"
                    );
                }
            }
            Ok(())
        };
        hidden()?;
        std::fs::write(dir.join("blobs").join(&report), b"broken")?;
        hidden()?;
        let visible = store.assessed_cases(&revision, at("08:00:00")?, Some(pin));
        assert!(
            matches!(visible, Err(StoreError::Unavailable)),
            "unexpected damaged lookup: {visible:?}"
        );
        Ok(())
    })
}
