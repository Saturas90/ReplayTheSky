use replay_evidence::adapters::{circulars::Circulars, sqlite::SqliteStore};
use replay_evidence::app::{
    MAX_DATA_BYTES, StoreError,
    sync::{Failure, Mode, Outcome, Progress, Reply, Request, Transport, Validator},
};
use replay_evidence::core::{
    UtcTime,
    lookup::{Lookup, PageState, Synthetic},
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

fn at(time: &str) -> UtcTime {
    format!("2026-03-22T{time}Z").parse().unwrap()
}

fn row(id: &str) -> String {
    format!(
        r#"[{{"i:objectId":"ZTFtest","i:candid":{id},"i:jd":2461121.8162615998,"i:fid":1,"i:ra":149.9287041,"i:dec":0.4184451,"i:magpsf":19.699455}}]"#
    )
}

fn selected(store: &mut SqliteStore<Circulars>, body: &str) -> (String, String) {
    let report = json!({"circularId":44075,"format":"text/plain","version":1,"body":body});
    let revision = store
        .import_circular(at("04:35:00"), report.to_string().as_bytes(), None)
        .unwrap()
        .revision
        .unwrap();
    let view = store.reconciled_cases(&revision, at("04:35:00")).unwrap();
    (
        revision,
        view.cases.reports.into_iter().next().unwrap().sha256,
    )
}

struct Script {
    clock: UtcTime,
    replies: VecDeque<Reply>,
    calls: Vec<(String, u32)>,
    validators: Vec<Option<String>>,
}

impl Script {
    fn new<const N: usize>(time: &str, replies: [Reply; N]) -> Self {
        Self {
            clock: at(time),
            replies: replies.into(),
            calls: vec![],
            validators: vec![],
        }
    }
}

impl Transport for Script {
    fn now(&self) -> UtcTime {
        self.clock
    }
    fn fetch(&mut self, request: Request<'_>) -> Reply {
        assert_eq!(request.timeout.as_secs(), 10);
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

fn page(text: &str) -> Reply {
    Reply::Page {
        bytes: text.as_bytes().to_vec(),
        state: PageState::Last,
        synthetic: None,
        validator: None,
    }
}

#[test]
fn fresh_cone_after_empty_without_a_named_report_keeps_both_views() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let empty = sync.refresh(&mut Script::new("04:35:00", [page("[]")]))?;
        assert_eq!(empty.progress, Progress::Complete);
        assert_eq!(
            empty.evaluation["requests"][0]["pages"][0]["objects"],
            json!([])
        );
        let mut script = Script::new("08:00:00", [page(CONE), page(&row(FIRST))]);
        let found = sync.refresh(&mut script)?;
        assert_eq!(script.calls, [("cone".into(), 1), ("ZTFtest".into(), 1)]);
        assert_ne!(found.refresh, empty.refresh);
        assert_eq!(found.evaluation["spatial"][0]["candid"], FIRST);
        assert_eq!(found.evaluation["spatial"][0]["candidate"], true);
        assert_eq!(found.counts.accepted, 1);
        assert_eq!(found.revision, revision);
        assert_eq!(found.evaluation["scope"]["reportSha256"], report);
        drop(sync);
        drop(store);
        let store = SqliteStore::open(dir, Circulars)?;
        let sync = store.fink(&revision, &report, Mode::Synthetic)?;
        assert_eq!(sync.read(&empty.handle)?.evaluation, empty.evaluation);
        assert_eq!(sync.latest()?.unwrap().evaluation, found.evaluation);
        Ok(())
    })
}

fn controlled(id: &str, state: PageState) -> Reply {
    Reply::Page {
        bytes: row(id).into_bytes(),
        state,
        validator: None,
        synthetic: Some(Synthetic {
            start_utc_by_candid: [(id.to_owned(), at("07:35:25"))].into(),
            complete_bin_utc: Some(at("07:35:25")),
        }),
    }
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
        let (revision, report) = selected(&mut store, NAMED);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut script = Script::new(
            "08:00:00",
            [controlled(FIRST, PageState::More), failed(Failure::Timeout)],
        );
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
                at("08:00:01"),
                br#"{"circularId":1,"body":"ZTFother is a candidate.","format":"text/plain"}"#,
                None,
            )?
            .revision
            .unwrap();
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
        let mut script = Script::new("08:00:05", [controlled(SECOND, PageState::Last)]);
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
            sync.retry(&partial.handle, &mut Script::new("08:00:03", []))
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
        let (revision, report) = selected(&mut store, POSITION);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let until = at("08:03:00");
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
        );
        let deferred = sync.refresh(&mut script)?;
        assert_eq!(deferred.retry_at, Some(until));
        let earlier = sync.refresh(&mut Script::new("04:35:00", [page("[]")]))?;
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
        let delay = (second.retry_at.unwrap() - until).num_milliseconds();
        assert!((2000..3000).contains(&delay));
        script.clock = at("08:04:00");
        let exhausted = sync.retry(&second.handle, &mut script)?;
        assert_eq!(exhausted.progress, Progress::Stopped);
        script.clock = at("08:05:00");
        let expired = sync.retry(&deferred.handle, &mut script)?;
        assert_eq!(expired.handle, exhausted.handle);
        assert_eq!(expired.retry_at, None);
        assert_eq!(sync.read(&expired.handle)?.retry_at, exhausted.retry_at);
        assert_eq!(script.calls.len(), 3);
        Ok(())
    })
}

#[test]
fn pending_capture_survives_publication_failure_without_another_request() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        db.execute_batch(
            "CREATE TRIGGER stop BEFORE INSERT ON detections
            BEGIN SELECT RAISE(ABORT,'interruption'); END;",
        )?;
        let mut script = Script::new("08:00:00", [controlled(FIRST, PageState::Last)]);
        assert!(sync.refresh(&mut script).is_err());
        let initial = sync.latest()?.unwrap();
        assert_eq!(initial.progress, Progress::Pending);
        assert!(initial.attempts.is_empty());
        db.execute_batch("DROP TRIGGER stop")?;
        drop(db);
        drop(sync);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let interim = sync.refresh(&mut Script::new("09:00:00", [page(&row(FIRST))]))?;
        let done = sync.retry(&initial.handle, &mut script)?;
        assert_eq!(done.evaluation["attachments"][0]["state"], "attached");
        assert_eq!(done.attempts.len(), 1);
        assert_eq!(sync.read(&initial.handle)?.progress, Progress::Pending);
        assert_eq!(sync.read(&interim.handle)?.evaluation, interim.evaluation);
        let latest = sync.latest()?.unwrap();
        assert_eq!(latest.handle, interim.handle);
        assert_eq!(latest.last_success_at, Some(at("09:00:00")));
        Ok(())
    })
}

#[test]
fn later_conflicting_science_suppresses_support_without_rewriting_the_first_refresh() -> TestResult
{
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let original = row(FIRST);
        let refresh = |sync: &mut replay_evidence::adapters::sqlite::Fink, time, text: &str| {
            sync.refresh(&mut Script::new(time, [page(CONE), page(text)]))
        };
        let first = refresh(&mut sync, "08:00:00", &original)?;
        let same = refresh(
            &mut sync,
            "09:00:00",
            &original.replace("19.699455", "19.6994550"),
        )?;
        assert!(same.previous_variants.is_empty());
        let change = refresh(
            &mut sync,
            "10:00:00",
            &original.replace("19.699455", "19.69945500000000001"),
        )?;
        assert_eq!(change.evaluation["conflictingCandids"], json!([FIRST]));
        assert_eq!(change.evaluation["spatial"][0]["candidate"], false);
        assert_eq!(change.counts.conflicted, 1);
        assert_eq!(change.previous_variants[0].handle, first.handle);
        assert_eq!(sync.read(&first.handle)?.evaluation, first.evaluation);
        assert_eq!(sync.read(&change.handle)?.evaluation, change.evaluation);
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        db.execute(
            "UPDATE publications SET serial=serial+100 WHERE handle=?",
            [&first.handle],
        )?;
        assert!(matches!(
            sync.read(&change.handle),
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
        let (revision, report) = selected(&mut store, NAMED);
        let mut live = store.fink(&revision, &report, Mode::Live)?;
        let one = Reply::Page {
            bytes: row(FIRST).into_bytes(),
            validator: Some(Validator::ETag(r#"W/"private-validator""#.into())),
            state: PageState::Last,
            synthetic: None,
        };
        let mut script = Script::new(
            "08:00:00",
            [one, Reply::NotModified, controlled(FIRST, PageState::Last)],
        );
        let original = live.refresh(&mut script)?;
        assert_eq!(original.evaluation["attachments"][0]["state"], "unresolved");
        script.clock = at("08:10:00");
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
        let mut other = store.fink(&revision, &report, Mode::Synthetic)?;
        let result = other.refresh(&mut Script::new("08:15:00", [Reply::NotModified]))?;
        assert_eq!(result.attempts[0].outcome, Outcome::Failed(Failure::Format));
        Ok(())
    })
}

#[test]
fn damaged_evidence_and_schema_drift_are_unavailable_while_circulars_stay_readable() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let first = sync.refresh(&mut Script::new("08:00:00", [page("[]")]))?;
        let next = sync.refresh(&mut Script::new("08:10:00", [page(&row(FIRST))]))?;
        let path = dir
            .join("blobs")
            .join(next.attempts[0].sha256.as_ref().unwrap());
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
            store.cases(&revision, at("04:35:00"))?.reports[0].sha256,
            report
        );
        Ok(())
    })
}

#[test]
fn each_batch_caps_pages_and_objects_and_keeps_remaining_work() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION);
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
            [page(&serde_json::to_string(&objects)?), more(), more()],
        );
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
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED);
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
            (page(&" ".repeat(MAX_DATA_BYTES + 1)), Failure::Oversize),
            (page(&format!("[{excess}]")), Failure::EvaluationTooLarge),
        ] {
            let mut script = Script::new("08:00:00", [reply]);
            let result = sync.refresh(&mut script)?;
            assert_eq!(result.progress, Progress::Stopped);
            assert!(!result.assessment_limited);
            assert_eq!(result.attempts[0].outcome, Outcome::Failed(expected));
            if expected == Failure::Restricted {
                let sha = result.attempts[0].sha256.as_ref().unwrap();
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
            [controlled(FIRST, PageState::Truncated)],
        ))?;
        assert_eq!(truncated.progress, Progress::Partial);
        assert_eq!(truncated.attempts[0].outcome, Outcome::Truncated);
        assert_eq!(
            truncated.evaluation["attachments"][0]["state"],
            "incompleteCoverage"
        );
        let empty = sync.refresh(&mut Script::new("08:02:00", [page("[]")]))?;
        assert_eq!(empty.attempts[0].outcome, Outcome::Empty);
        Ok(())
    })
}

#[test]
fn one_provider_writer_releases_sqlite_and_stops_on_a_page_of_unknown_rows() -> TestResult {
    struct DuringFetch {
        db: Connection,
        other: replay_evidence::adapters::sqlite::Fink,
    }
    impl Transport for DuringFetch {
        fn now(&self) -> UtcTime {
            at("08:00:00")
        }
        fn fetch(&mut self, request: Request<'_>) -> Reply {
            assert!(matches!(request.query, Lookup::Cone(_)));
            self.db.execute_batch("BEGIN EXCLUSIVE; ROLLBACK;").unwrap();
            let blocked = self.other.refresh(&mut Script::new("08:00:00", []));
            assert!(matches!(blocked, Err(StoreError::InvalidOperation)));
            assert!(self.other.latest().unwrap().unwrap().attempts.is_empty());
            page(r#"[{"secret":"not a data row"}]"#)
        }
    }
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, &format!("{POSITION} {NAMED}"));
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut transport = DuringFetch {
            db: Connection::open(dir.join("fink.sqlite3"))?,
            other: store.fink(&revision, &report, Mode::Synthetic)?,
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
        let (revision, report) = selected(&mut store, POSITION);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let first = sync.refresh(&mut Script::new(
            "08:00:00",
            [page(CONE), page(&row(FIRST))],
        ))?;
        let source = json!({"circularId":22,"format":"text/plain","body":NAMED});
        let next = store
            .import_circular(at("04:36:00"), source.to_string().as_bytes(), None)?
            .revision
            .unwrap();
        let other = store
            .cases(&next, at("04:36:00"))?
            .reports
            .pop()
            .unwrap()
            .sha256;
        let mut named = store.fink(&next, &other, Mode::Synthetic)?;
        let changed = row(FIRST).replace("19.699455", "19.7");
        let before = named.refresh(&mut Script::new("07:00:00", [page(&changed)]))?;
        assert!(before.previous_variants.is_empty());
        let later = named.refresh(&mut Script::new("09:00:00", [page(&changed)]))?;
        assert_eq!(
            later.evaluation["attachments"][0]["state"],
            "conflictingDetection"
        );
        assert_eq!(later.previous_variants[0].handle, first.handle);
        assert!(later.evaluation["spatial"].as_array().unwrap().is_empty());
        assert_eq!(named.read(&before.handle)?.evaluation, before.evaluation);
        assert!(named.read(&first.handle).is_err());
        let live = store
            .fink(&next, &other, Mode::Live)?
            .refresh(&mut Script::new("10:00:00", [page(&changed)]))?;
        assert!(live.previous_variants.is_empty());
        let new_revision = store
            .fink(&next, &report, Mode::Synthetic)?
            .refresh(&mut Script::new("11:00:00", [page(CONE), page(&changed)]))?;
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
        );
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut script = Script::new(
            "08:00:00",
            [
                failed(Failure::Pending),
                failed(Failure::Uncovered),
                failed(Failure::Timeout),
            ],
        );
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
            &mut Script::new("08:05:00", [failed(Failure::Timeout)]),
        )?;
        assert_eq!(later.progress, Progress::Deferred);
        let mut final_call = Script::new("08:06:00", [controlled(FIRST, PageState::Last)]);
        let resolved = sync.retry(&blocked.handle, &mut final_call)?;
        assert_eq!(resolved.progress, Progress::Partial);
        assert_eq!(resolved.evaluation["attachments"][0]["state"], "attached");
        assert_eq!(
            sync.retry(&blocked.handle, &mut final_call)?.handle,
            resolved.handle
        );
        let denied = sync.refresh(&mut Script::new("09:00:00", [failed(Failure::Denied)]))?;
        assert_eq!(denied.progress, Progress::Stopped);
        Ok(())
    })
}

#[test]
fn only_a_single_entity_tag_or_http_date_can_revalidate_bytes() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED);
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
            let mut script = Script::new("08:00:00", [one, Reply::NotModified]);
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
        let (revision, report) = selected(&mut store, NAMED);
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
        );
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
        let (revision, report) = selected(&mut store, &body);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let mut run = |time, reply| -> Result<_, StoreError> {
            let mut script = Script::new(time, []);
            script.replies.extend((0..25).map(|_| page(CONE)));
            script.replies.push_back(reply);
            let mut result = sync.refresh(&mut script)?;
            while result.progress == Progress::Pending {
                result = sync.retry(&result.handle, &mut script)?;
            }
            assert_eq!(script.calls.len(), 26);
            Ok(result)
        };
        let original = run("08:00:00", page(&row(FIRST)))?;
        let changed = row(FIRST).replace("19.699455", "19.7");
        let repeated = vec![&changed[1..changed.len() - 1]; 4001].join(",");
        let stopped = run("09:00:00", page(&format!("[{repeated}]")))?;
        assert_eq!(stopped.progress, Progress::Stopped);
        assert!(stopped.assessment_limited);
        assert_eq!(stopped.attempts.last().unwrap().outcome, Outcome::Accepted);
        assert_eq!(stopped.previous_variants[0].handle, original.handle);
        assert_eq!(stopped.evaluation["conflictingCandids"], json!([FIRST]));
        assert_eq!(stopped.evaluation["spatial"], json!([]));
        assert_eq!(
            stopped.evaluation["requests"][25]["pages"][0]["detections"]
                .as_array()
                .unwrap()
                .len(),
            4001
        );
        assert_eq!(stopped.last_success_at, Some(original.received_at));
        assert_eq!(sync.latest()?.unwrap().handle, stopped.handle);
        assert_eq!(sync.read(&stopped.handle)?.progress, Progress::Stopped);
        Ok(())
    })
}

#[test]
fn retry_before_a_pending_receipt_cannot_publish_or_refetch_it() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, NAMED);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let deferred = sync.refresh(&mut Script::new("08:00:00", [failed(Failure::Timeout)]))?;
        let db = Connection::open(dir.join("fink.sqlite3"))?;
        db.execute_batch(
            "CREATE TRIGGER stop BEFORE INSERT ON detections
            BEGIN SELECT RAISE(ABORT,'interruption'); END;",
        )?;
        assert!(
            sync.retry(
                &deferred.handle,
                &mut Script::new("09:00:00", [page(&row(FIRST))])
            )
            .is_err()
        );
        db.execute_batch("DROP TRIGGER stop")?;
        let early = sync.retry(&deferred.handle, &mut Script::new("08:30:00", []));
        assert_eq!(sync.latest()?.unwrap().handle, deferred.handle);
        assert!(early.is_err());
        let done = sync.retry(&deferred.handle, &mut Script::new("09:00:00", []))?;
        assert_eq!(done.progress, Progress::Complete);
        Ok(())
    })
}

#[test]
fn effective_provider_wait_is_reported_without_rewriting_the_saved_deadline() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let (revision, report) = selected(&mut store, POSITION);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        let wait = |time| Reply::Failed {
            reason: Failure::RateLimited,
            retry_after: Some(at(time)),
        };
        let early = sync.refresh(&mut Script::new("08:00:00", [wait("08:03:00")]))?;
        sync.refresh(&mut Script::new("08:03:00", [wait("08:10:00")]))?;
        let held = sync.retry(&early.handle, &mut Script::new("08:05:00", []))?;
        assert_eq!(held.progress, Progress::Deferred);
        assert_eq!(held.retry_at, Some(at("08:10:00")));
        assert_eq!(sync.read(&early.handle)?.retry_at, Some(at("08:03:00")));
        let complete = sync.retry(&early.handle, &mut Script::new("08:10:00", [page("[]")]))?;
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
            let (revision, report) = selected(&mut store, NAMED);
            let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
            let original = sync.refresh(&mut Script::new("08:00:00", [page(&row(FIRST))]))?;
            let db = Connection::open(dir.join("fink.sqlite3"))?;
            db.execute_batch(damage)?;
            let result = sync.refresh(&mut Script::new(
                "09:00:00",
                [controlled(FIRST, PageState::Last)],
            ));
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
        (page(&changed), Outcome::Accepted),
    ] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let body = (0..25)
                .map(|i| POSITION.replace("149.9287", &format!("149.9287{i:02}")))
                .collect::<Vec<_>>()
                .join(" ");
            let (revision, report) = selected(&mut store, &body);
            let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
            let one = row(FIRST);
            let repeated = vec![&one[1..one.len() - 1]; 4001].join(",");
            let mut script = Script::new("08:00:00", []);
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
                .import_circular(at("08:30:00"), source.to_string().as_bytes(), None)?
                .revision
                .unwrap();
            let hash = store
                .cases(&other, at("08:30:00"))?
                .reports
                .pop()
                .unwrap()
                .sha256;
            // Either a separate search or the last page itself supplies
            // the contradiction that puts the comparisons over budget.
            if expected != Outcome::Accepted {
                store
                    .fink(&other, &hash, Mode::Synthetic)?
                    .refresh(&mut Script::new("09:00:00", [page(&changed)]))?;
            }
            let stopped = sync.retry(&before.handle, &mut Script::new("10:00:00", [last]))?;
            assert!(stopped.assessment_limited);
            assert_eq!(stopped.attempts.last().unwrap().outcome, expected);
            assert_eq!(stopped.progress, Progress::Stopped);
            assert_eq!(stopped.evaluation["conflictingCandids"], json!([FIRST]));
            assert_eq!(stopped.evaluation["spatial"], json!([]));
            assert_eq!(stopped.counts.conflicted, 1);
            assert_eq!(stopped.counts.accepted, 0);
            assert_eq!(stopped.last_success_at, None);
            drop(sync);
            let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
            assert_eq!(sync.latest()?.unwrap().handle, stopped.handle);
            assert_eq!(
                sync.retry(&before.handle, &mut Script::new("11:00:00", []))?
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
                    .fink(&other, &hash, Mode::Synthetic)?
                    .refresh(&mut Script::new("11:00:00", [page(&one)]))?;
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
        let (revision, report) = selected(&mut store, NAMED);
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
        ))?;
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
            let other = sync.refresh(&mut Script::new("09:00:00", [changed]))?;
            assert_eq!(other.counts.conflicted, 1);
        }
        let stopped = sync.retry(&before.handle, &mut Script::new("10:00:00", [page("[]")]))?;
        assert!(stopped.assessment_limited);
        assert_eq!(stopped.counts.accepted, 0);
        assert_eq!(stopped.counts.repeated, 0);
        assert_eq!(stopped.attempts.last().unwrap().outcome, Outcome::Empty);
        assert_eq!(stopped.progress, Progress::Stopped);
        assert!(stopped.previous_variants.is_empty());
        assert_eq!(stopped.evaluation["attachments"], json!([]));
        drop(sync);
        let mut sync = store.fink(&revision, &report, Mode::Synthetic)?;
        assert_eq!(sync.read(&before.handle)?.counts.accepted, ids.len());
        let replay = sync.retry(&before.handle, &mut Script::new("11:00:00", []))?;
        assert_eq!(replay.handle, stopped.handle);
        assert_eq!(replay.counts.accepted, 0);
        assert_eq!(replay.evaluation, stopped.evaluation);
        Ok(())
    })
}
