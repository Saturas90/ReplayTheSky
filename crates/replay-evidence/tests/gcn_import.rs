#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};
use replay_evidence::adapters::{circulars::Circulars, sqlite::SqliteStore};
use replay_evidence::app::gcn::*;
use replay_evidence::app::{MAX_DATA_BYTES, Rejection, StoreError};
use replay_evidence::app::{Repository, Retention, Status};
use replay_evidence::core::{Delivery, Request as Evidence, UtcTime};
use rusqlite::Connection;
use std::time::Duration;

#[path = "../fixtures/gcn_index.rs"]
mod fixture;

fn data(bytes: impl Into<Vec<u8>>) -> Reply {
    Reply::Data {
        bytes: bytes.into(),
        validator: None,
    }
}

fn document(number: &str, version: &str) -> Reply {
    data(format!(
        r#"{{"circularId":"{number}","version":"{version}"}}"#
    ))
}

fn failed(reason: Failure) -> Reply {
    Reply::Failed {
        reason,
        retry_after: None,
    }
}

fn select(numbers: &[&str]) -> Action {
    Action::Import(numbers.iter().map(|n| n.to_string()).collect())
}

fn page(page: ArchivePage, ids: &[&str]) -> String {
    let mut html = fixture::INDEX.to_owned();
    if page == ArchivePage::Second {
        html = html
            .replace("?page=1", "?page=2")
            .replace(
                " usa-current\" aria-label=\"Page 1\" aria-current=\"true\"",
                "\" aria-label=\"Page 1\" aria-current=\"false\"",
            )
            .replace(
                "\" aria-label=\"Page 2\" aria-current=\"false\"",
                " usa-current\" aria-label=\"Page 2\" aria-current=\"true\"",
            );
    }
    for (from, to) in ["782", "002", "51", "913", "118"].into_iter().zip(ids) {
        html = html
            .replace(&format!(r#"value="{from}""#), &format!(r#"value="{to}""#))
            .replace(&format!("/{from}?"), &format!("/{to}?"));
    }
    html
}

struct Script<F> {
    at: UtcTime,
    script: F,
}

fn script<F: FnMut(Fetch<'_>) -> Reply>(at: UtcTime, script: F) -> Script<F> {
    Script { at, script }
}

impl<F: FnMut(Fetch<'_>) -> Reply> Transport for Script<F> {
    fn mode(&self) -> Mode {
        Mode::Synthetic
    }
    fn now(&self) -> UtcTime {
        self.at
    }
    fn fetch(&mut self, query: Fetch<'_>) -> Reply {
        assert_eq!(query.timeout, Duration::from_secs(10));
        (self.script)(query)
    }
}

#[test]
fn a_repeated_fetch_after_restart_does_not_change_membership() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut source = script(at, |_| document("732", "1"));
        let mut store = SqliteStore::open(dir, Circulars)?;
        let first = store.import_gcn(select(&["732"]), &mut source)?;
        let pin = store.latest()?.ok_or("missing first revision")?;
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let again = store.import_gcn(select(&["732"]), &mut source)?;
        assert_ne!(again.run.attempts[0].handle, first.run.attempts[0].handle);
        assert!(matches!(
            again.run.attempts[0].outcome,
            Outcome::Published { repeated: true, .. }
        ));
        assert_eq!(store.latest()?.as_deref(), Some(pin.as_str()));
        assert_eq!(store.read(&pin, at)?.len(), 1);
        let completed = store.import_gcn(
            Action::Resume,
            &mut script(at, |_| panic!("restarted finished work")),
        )?;
        assert_eq!(completed.run.id, again.run.id);
        Ok(())
    })
}

#[test]
fn mismatches_never_enter_a_pin_and_only_published_versions_close_a_gap() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let bad = store.import_gcn(select(&["043"]), &mut script(at, |_| document("43", "2")))?;
        assert!(matches!(
            bad.run.attempts[0].outcome,
            Outcome::Rejected(Rejection::WrongIdentity)
        ));
        assert_eq!(store.latest()?, None);
        let partial =
            store.import_gcn(Action::Resume, &mut script(at, |_| document("043", "2")))?;
        assert_eq!(partial.gap_count, 1);
        assert!(matches!(
            partial.run.attempts[1].outcome,
            Outcome::Rejected(Rejection::WrongVersion)
        ));
        let pin = store.latest()?.ok_or("missing v2")?;
        assert_eq!(store.read(&pin, at)?.len(), 1);
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let saved = store.gcn_progress()?.ok_or("missing checkpoint")?;
        assert_eq!(saved.pending[0].version(), Some("1"));
        let later = at + Duration::from_secs(60);
        let done=store.import_gcn(Action::Resume,&mut script(later,|q| {
            assert!(matches!(q.request,Request::Circular(r) if r.number()=="043" && r.version()==Some("1")));
            document("043","1")
        }))?;
        assert_eq!(done.run.progress, Progress::Complete);
        assert_eq!(done.gap_count, 0);
        let head = store.latest()?.ok_or("missing v1")?;
        assert_eq!(store.read(&head, at)?.len(), 1);
        assert_eq!(store.read(&head, later)?.len(), 2);
        assert_eq!(store.read(&pin, later)?.len(), 1);
        Ok(())
    })
}

#[test]
fn historic_retries_stay_on_the_requested_version_and_a_file_can_fill_it() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut source = script(at, |q| match q.request {
            Request::Circular(r) if r.version().is_none() => document("51", "3"),
            Request::Circular(r) if r.version() == Some("1") => failed(Failure::Timeout),
            _ => panic!("advanced before retrying v1"),
        });
        let partial = store.import_gcn(select(&["51"]), &mut source)?;
        source.at = partial.retry_at.ok_or("no delay")?;
        let again = store.import_gcn(Action::Resume, &mut source)?;
        source.at = again.retry_at.ok_or("no second delay")?;
        store.import_circular(source.at, br#"{"circularId":51,"version":1}"#, None)?;
        let done = store.import_gcn(
            Action::Resume,
            &mut script(source.at, |q| {
                assert!(matches!(q.request,Request::Circular(r) if r.version()==Some("2")));
                document("51", "2")
            }),
        )?;
        assert_eq!(done.gap_count, 0);
        assert_eq!(done.run.progress, Progress::Complete);
        Ok(())
    })
}

#[test]
fn huge_revision_ranges_and_permanent_failures_cannot_exclude_other_pending_ids() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut source = script(at, |q| {
            let Request::Circular(r) = q.request else {
                panic!("unexpected archive")
            };
            if r.number() == "5" {
                failed(Failure::Pending)
            } else if let Some(v) = r.version() {
                document(r.number(), v)
            } else {
                document(r.number(), &"8".repeat(128))
            }
        });
        let first = store.import_gcn(
            select(&["2", "3", "4", "5", "6", "7", "8", "9", "10", "11"]),
            &mut source,
        )?;
        assert_eq!(first.run.attempts.len(), 10);
        assert_eq!(first.run.limit, Some(Limit::Documents));
        assert_eq!(first.gap_count, 9);
        assert_eq!(first.pending_count, 10);
        assert_eq!(first.run.progress, Progress::Partial);
        let next = store.import_gcn(Action::Resume, &mut source)?;
        let requested: std::collections::BTreeSet<_> = next
            .run
            .attempts
            .iter()
            .map(|a| {
                let Request::Circular(r) = &a.request else {
                    panic!("unexpected archive")
                };
                assert_eq!(r.version(), (r.number() != "5").then_some("1"));
                r.number()
            })
            .collect();
        assert_eq!(requested.len(), 10);
        assert_eq!(next.gap_count, 9);
        assert_eq!(next.pending_count, 10);
        Ok(())
    })
}

const HEAD: [&str; 10] = ["81", "12", "04", "79", "61", "70", "56", "40", "33", "06"];

fn respond(request: &Request, ids: &[&str]) -> Reply {
    match request {
        Request::Archive(p) => data(page(*p, &ids[5 * usize::from(p.number() - 1)..])),
        Request::Circular(r) => document(r.number(), "1"),
    }
}

#[test]
fn discovery_requires_stable_overlap_and_rotates_edits_outside_the_window() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        store.import_gcn(
            select(&["991", "992"]),
            &mut script(at, |q| respond(q.request, &HEAD)),
        )?;
        let mut source = script(at, |q| respond(q.request, &HEAD));
        let initial = store.import_gcn(Action::Discover, &mut source)?;
        assert_eq!(initial.boundary, Some(Boundary::ConfirmAgain));
        assert_eq!(initial.run.attempts.len(), 12);
        assert_eq!(initial.pending_count, 1);
        assert!(initial.last_complete.is_none());
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let stable = store.import_gcn(
            Action::Resume,
            &mut script(at, |q| match q.request {
                Request::Circular(r) if r.number() == "992" && r.version().is_none() => {
                    document("992", "2")
                }
                _ => respond(q.request, &HEAD),
            }),
        )?;
        assert!(matches!(
            stable.run.attempts[0].request,
            Request::Archive(ArchivePage::First)
        ));
        assert!(
            stable
                .run
                .attempts
                .iter()
                .any(|a| matches!(&a.outcome,Outcome::Published{version:Some(v),..} if v=="2"))
        );
        assert_eq!(stable.boundary, Some(Boundary::Complete));
        let old = stable.last_complete.ok_or("missing confirmed window")?;
        assert_eq!(old.numbers, HEAD);
        let mut mixed = HEAD;
        mixed[5] = HEAD[4];
        let moved = store.import_gcn(
            Action::Discover,
            &mut script(at, |q| respond(q.request, &mixed)),
        )?;
        assert_eq!(moved.boundary, Some(Boundary::Moving));
        let mut shifted = HEAD;
        shifted.rotate_right(1);
        shifted[0] = "101";
        let mut new_head = script(at, |q| respond(q.request, &shifted));
        let unconfirmed = store.import_gcn(Action::Resume, &mut new_head)?;
        assert_eq!(unconfirmed.boundary, Some(Boundary::ConfirmAgain));
        assert_eq!(unconfirmed.last_complete.as_ref(), Some(&old));
        let fresh = store.import_gcn(Action::Resume, &mut new_head)?;
        let newest = fresh.last_complete.ok_or("missing confirmed replacement")?;
        assert_eq!(newest.numbers, shifted);
        for _ in 0..2 {
            let missed = store.import_gcn(Action::Discover, &mut source)?;
            assert_eq!(missed.boundary, Some(Boundary::MissingAnchor));
            assert_eq!(missed.last_complete.as_ref(), Some(&newest));
            assert_eq!(missed.run.progress, Progress::Partial);
        }
        Ok(())
    })
}

#[test]
fn malformed_index_and_non_retryable_responses_stop_without_disclosing_content() -> TestResult {
    for reason in [
        Failure::Format,
        Failure::Denied,
        Failure::Redirect,
        Failure::Oversize,
    ] {
        with_scratch(|dir| {
            let at = "2026-03-22T01:00:00Z".parse()?;
            let mut store = SqliteStore::open(dir, Circulars)?;
            let view = store.import_gcn(
                Action::Discover,
                &mut script(at, |_| match reason {
                    Failure::Format => data("<main>secret-token</main>"),
                    Failure::Oversize => data(vec![0; MAX_DATA_BYTES + 1]),
                    _ => failed(reason),
                }),
            )?;
            assert_eq!(view.run.progress, Progress::Stopped);
            assert_eq!(view.run.attempts.len(), 1);
            assert!(matches!(view.run.attempts[0].outcome,Outcome::Failed(why) if why==reason));
            assert!(!serde_json::to_string(&view)?.contains("secret-token"));
            assert_eq!(store.latest()?, None);
            drop(store);
            let mut store = SqliteStore::open(dir, Circulars)?;
            let stopped = store.import_gcn(
                Action::Resume,
                &mut script(at, |_| panic!("retried a stopped page")),
            )?;
            assert_eq!(stopped.run.progress, Progress::Stopped);
            let fresh = store.import_gcn(
                Action::Discover,
                &mut script(at, |_| failed(Failure::Denied)),
            )?;
            assert_eq!(fresh.run.attempts.len(), 1);
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn missing_file_after_gap_fill_cannot_advance_success() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let first = store.import_gcn(select(&["72"]), &mut script(at, |_| document("72", "2")))?;
        let capture = store.import_circular(at, br#"{"circularId":"72","version":"1"}"#, None)?;
        let sha: String = Connection::open(dir.join("evidence.sqlite3"))?.query_row(
            "SELECT sha256 FROM receipts WHERE operation=?",
            [capture.receipt],
            |row| row.get(0),
        )?;
        std::fs::write(dir.join("blobs").join(sha), b"damaged")?;
        let resume = store.import_gcn(
            Action::Resume,
            &mut script(at, |_| failed(Failure::Pending)),
        )?;
        assert_eq!(first.last_success_at, resume.last_success_at);
        assert_eq!(resume.gap_count, 1);
        assert_ne!(resume.run.progress, Progress::Complete);
        Ok(())
    })
}

#[test]
fn corrupt_growth_of_an_old_blob_cannot_block_repair_or_consume_the_capture_budget() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut filler = br#"{"circularId":80}"#.to_vec();
        filler.resize(MAX_DATA_BYTES, b' ');
        for i in 0..6 {
            store.capture(
                &format!("base-{i}"),
                &Delivery {
                    request: Evidence::Circular("80".into()),
                    received_at: at,
                    bytes: &filler,
                },
                Retention::Local,
            )?;
        }
        let original = store.import_gcn(
            select(&["64", "65"]),
            &mut script(at, |q| respond(q.request, &HEAD)),
        )?;
        let pin = original.run.revision.ok_or("no original pin")?;
        let hash = original.run.attempts[0]
            .sha256
            .as_ref()
            .ok_or("missing hash")?;
        std::fs::write(dir.join("blobs").join(hash), vec![0; 4 * 1024 * 1024])?;
        let blocked =
            store.import_gcn(select(&["65"]), &mut script(at, |_| document("65", "1")))?;
        assert_ne!(blocked.run.progress, Progress::Complete);
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let repaired =
            store.import_gcn(select(&["64"]), &mut script(at, |_| document("64", "1")))?;
        assert_eq!(repaired.run.revision.as_ref(), Some(&pin));
        assert_eq!(repaired.pending_count, 0);
        assert_eq!(store.read(&pin, at)?.len(), 8);

        // A new document must also survive ordinary workspace startup while
        // the size of the damaged publication exceeds the joint budget.
        std::fs::write(dir.join("blobs").join(hash), vec![0; 4 * 1024 * 1024])?;
        let later = at + Duration::from_secs(10);
        let waiting =
            store.import_gcn(select(&["66"]), &mut script(later, |_| document("66", "1")))?;
        let receipt = &waiting.run.attempts[0].handle;
        assert_eq!(store.status(receipt)?, Status::Pending);
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let startup = store.resume();
        assert_eq!(store.status(receipt)?, Status::Pending);
        assert_eq!(startup, Err(StoreError::Unavailable));
        assert_eq!(store.latest()?.as_ref(), Some(&pin));
        let last = later + Duration::from_secs(60);
        let restored =
            store.import_gcn(select(&["64"]), &mut script(last, |_| document("64", "1")))?;
        assert_eq!(restored.pending_count, 0);
        let head = restored.run.revision.ok_or("no revision after repair")?;
        assert_eq!(store.read(&pin, last)?.len(), 8);
        let inputs = store.read(&head, later)?;
        assert_eq!(inputs.len(), 9);
        assert!(
            inputs
                .iter()
                .any(|i| &i.operation == receipt && i.received_at == later)
        );
        Ok(())
    })
}

#[test]
fn losing_an_extracted_correction_keeps_its_edition_and_predecessors_reachable() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let first = store.import_gcn(select(&["41"]), &mut script(at, |_| document("41", "1")))?;
        let blobs = dir.join("blobs");
        std::fs::remove_file(
            blobs.join(first.run.attempts[0].sha256.as_ref().ok_or("no A hash")?),
        )?;
        let later = at + Duration::from_secs(10);
        let second =
            store.import_gcn(select(&["51"]), &mut script(later, |_| document("51", "3")))?;
        let correction = &second.run.attempts[0];
        assert_eq!(store.status(&correction.handle)?, Status::Pending);
        std::fs::remove_file(blobs.join(correction.sha256.as_ref().ok_or("no B hash")?))?;
        let repaired =
            store.import_gcn(select(&["41"]), &mut script(later, |_| document("41", "1")))?;
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let last = later + Duration::from_secs(60);
        let old = store.import_gcn(
            select(&["51"]),
            &mut script(last, |q| match q.request {
                Request::Circular(r) if r.version() == Some("2") => document("51", "2"),
                _ => document("51", "1"),
            }),
        )?;
        assert_eq!(old.run.progress, Progress::Partial);
        assert_eq!(old.gap_count, 1);
        assert_eq!(old.pending[0].version(), Some("3"));
        assert_eq!(old.last_success_at, repaired.last_success_at);
        assert_eq!(store.status(&correction.handle)?, Status::Unavailable);
        let pin = old
            .run
            .revision
            .ok_or("no revision with the two older editions")?;
        assert_eq!(store.read(&pin, last)?.len(), 3);

        let done = store.import_gcn(
            Action::Resume,
            &mut script(last, |q| {
                assert!(matches!(q.request, Request::Circular(r) if r.number() == "51" && r.version() == Some("3")));
                document("51", "3")
            }),
        )?;
        assert_eq!(done.run.progress, Progress::Complete);
        assert_eq!(done.pending_count, 0);
        let head = done.run.revision.ok_or("no restored revision")?;
        assert_eq!(store.read(&head, last)?.len(), 4);
        assert!(
            store
                .read(&head, later)?
                .iter()
                .any(|i| i.operation == correction.handle)
        );
        Ok(())
    })
}

#[test]
fn a_budget_rejection_keeps_the_extracted_edition_as_a_hint_only() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut filler = br#"{"circularId":80}"#.to_vec();
        filler.resize(MAX_DATA_BYTES, b' ');
        let delivery = Delivery {
            request: Evidence::Circular("80".into()),
            received_at: at,
            bytes: &filler,
        };
        for i in 0..6 {
            store.capture(&format!("base-{i}"), &delivery, Retention::Local)?;
        }
        let base = store.resume()?;
        let stopped = store.import_gcn(
            select(&["51"]),
            &mut script(at, |_| {
                let mut large = br#"{"circularId":"51","version":"3"}"#.to_vec();
                large.resize(3 * 1024 * 1024, b' ');
                data(large)
            }),
        )?;
        assert_eq!(stopped.run.progress, Progress::Stopped);
        assert_eq!(stopped.run.limit, Some(Limit::FreshAction));
        assert_eq!(stopped.run.revision, base);
        let rejected = &stopped.run.attempts[0];
        assert!(matches!(
            rejected.outcome,
            Outcome::Failed(Failure::EvaluationTooLarge)
        ));
        drop(store);

        let mut store = SqliteStore::open(dir, Circulars)?;
        let later = at + Duration::from_secs(60);
        let old = store.import_gcn(select(&["51"]), &mut script(later, |_| document("51", "1")))?;
        assert_eq!(old.run.progress, Progress::Partial);
        assert_eq!(old.gap_count, 1);
        assert_eq!(stopped.gap_count, 1);
        assert!(old.last_success_at.is_none());
        let last = later + Duration::from_secs(60);
        let done = store.import_gcn(
            Action::Resume,
            &mut script(last, |q| match q.request {
                Request::Circular(r) if r.number() == "51" => match r.version() {
                    Some(v @ ("2" | "3")) => document("51", v),
                    _ => panic!("expected an explicit missing edition"),
                },
                _ => panic!("unexpected request"),
            }),
        )?;
        assert_eq!(done.run.progress, Progress::Complete);
        assert_eq!(done.pending_count, 0);
        assert_eq!(done.run.attempts.len(), 2);
        assert_eq!(
            store.status(&rejected.handle)?,
            Status::Rejected("EvaluationTooLarge".into())
        );
        let head = done.run.revision.ok_or("no revision after backfill")?;
        assert_eq!(store.read(&head, later)?.len(), 7);
        assert_eq!(store.read(&head, last)?.len(), 9);
        Ok(())
    })
}

#[test]
fn latest_recheck_reopens_a_lost_historical_edition_for_explicit_repair() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let initial = store.import_gcn(
            select(&["69"]),
            &mut script(at, |q| match q.request {
                Request::Circular(r) => document("69", r.version().unwrap_or("2")),
                _ => panic!("unexpected page"),
            }),
        )?;
        let pin = initial.run.revision.ok_or("no pin")?;
        let hash = initial.run.attempts[1]
            .sha256
            .as_ref()
            .ok_or("missing hash")?;
        std::fs::remove_file(dir.join("blobs").join(hash))?;
        let pending =
            store.import_gcn(select(&["69"]), &mut script(at, |_| document("69", "2")))?;
        assert_eq!(pending.gap_count, 1);
        assert_ne!(pending.run.progress, Progress::Complete);
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let done = store.import_gcn(
            Action::Resume,
            &mut script(at, |q| {
                assert!(matches!(q.request,Request::Circular(r) if r.version()==Some("1")));
                document("69", "1")
            }),
        )?;
        assert_eq!(done.pending_count, 0);
        assert_eq!(done.run.progress, Progress::Complete);
        assert_eq!(store.latest()?.as_ref(), Some(&pin));
        assert_eq!(store.read(&pin, at)?.len(), 2);
        Ok(())
    })
}

#[test]
fn archive_confirmation_requires_gaps_from_new_file_versions_outside_rotation() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        store.import_gcn(
            Action::Discover,
            &mut script(at, |q| respond(q.request, &HEAD)),
        )?;
        let number = HEAD[1];
        let later = at + Duration::from_secs(60);
        store.import_circular(
            later,
            format!(r#"{{"circularId":"{number}","version":3}}"#).as_bytes(),
            None,
        )?;
        let confirm = store.import_gcn(
            Action::Resume,
            &mut script(later, |q| respond(q.request, &HEAD)),
        )?;
        assert_eq!(confirm.gap_count, 1);
        assert_eq!(confirm.pending[0].number(), number);
        assert_eq!(confirm.pending[0].version(), Some("2"));
        assert!(confirm.last_complete.is_none());
        let done = store.import_gcn(
            Action::Resume,
            &mut script(later, |q| match q.request {
                Request::Circular(r) if r.version() == Some("2") => document(number, "2"),
                _ => respond(q.request, &HEAD),
            }),
        )?;
        assert_eq!(done.boundary, Some(Boundary::Complete));
        assert_eq!(done.gap_count, 0);
        Ok(())
    })
}

#[test]
fn inaccessible_publication_allows_deliberate_repair_and_keeps_intervening_receipts() -> TestResult
{
    for (missing, revised) in [(false, false), (true, false), (true, true)] {
        with_scratch(|dir| {
            let at = "2026-03-22T01:00:00Z".parse()?;
            let mut store = SqliteStore::open(dir, Circulars)?;
            let first =
                store.import_gcn(select(&["41"]), &mut script(at, |_| document("41", "1")))?;
            let pin = first.run.revision.ok_or("no original pin")?;
            let path = dir.join("blobs").join(
                first.run.attempts[0]
                    .sha256
                    .as_ref()
                    .ok_or("missing hash")?,
            );
            std::fs::write(&path, b"corrupt")?;
            let later = at + Duration::from_secs(10);
            let second =
                store.import_gcn(select(&["51"]), &mut script(later, |_| document("51", "1")))?;
            assert_ne!(second.run.progress, Progress::Complete);
            let b = &second.run.attempts[0];
            assert!(matches!(b.outcome, Outcome::Pending { receipt: Some(_) }));
            store.import_gcn(select(&["51"]), &mut script(later, |_| document("51", "1")))?;
            if missing {
                let path = dir
                    .join("blobs")
                    .join(b.sha256.as_ref().ok_or("missing B hash")?);
                if revised {
                    std::fs::write(path, b"damaged")?;
                } else {
                    std::fs::remove_file(path)?;
                }
            }
            drop(store);
            let mut store = SqliteStore::open(dir, Circulars)?;
            let last = later + Duration::from_secs(70);
            let wrong =
                store.import_gcn(select(&["41"]), &mut script(last, |_| document("41", "2")))?;
            assert_ne!(wrong.run.progress, Progress::Complete);
            assert!(matches!(
                store.read(&pin, last),
                Err(StoreError::Unavailable)
            ));
            let fixed =
                store.import_gcn(select(&["41"]), &mut script(last, |_| document("41", "1")))?;
            assert_eq!(store.read(&pin, last)?.len(), 1);
            let revision = fixed.run.revision.ok_or("missing restored revision")?;
            assert_eq!(
                store.read(&revision, later)?.len(),
                if missing { 1 } else { 2 }
            );
            if missing && !revised {
                let delivery = Delivery {
                    request: Evidence::Circular("51".into()),
                    received_at: later,
                    bytes: br#"{"circularId":"51","version":"1"}"#,
                };
                store.capture(&b.handle, &delivery, Retention::Local)?;
                store.resume()?;
                store.capture(&b.handle, &delivery, Retention::Local)?;
                store.resume()?;
            }
            let done = store.import_gcn(
                Action::Resume,
                &mut script(last, |q| {
                    assert!(
                        missing && matches!(q.request,Request::Circular(r) if r.number()=="51")
                    );
                    document("51", if revised { "2" } else { "1" })
                }),
            )?;
            assert_eq!(done.pending_count, usize::from(revised));
            let revision = store.latest()?.ok_or("missing second revision")?;
            let inputs = store.read(&revision, last)?;
            assert_eq!(inputs.len(), 3);
            assert_eq!(
                inputs
                    .iter()
                    .any(|i| i.operation == b.handle && i.received_at == later),
                !revised
            );
            if revised {
                assert_eq!(store.read(&revision, later)?.len(), 1);
                assert_eq!(done.pending[0].version(), Some("1"));
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn rejected_latest_document_needs_fresh_selection_and_allows_its_neighbor() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let halted = store.import_gcn(
            select(&["17", "18"]),
            &mut script(at, |_| data("malformed")),
        )?;
        assert_eq!(halted.run.limit, Some(Limit::FreshAction));
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let resumed = store.import_gcn(
            Action::Resume,
            &mut script(at, |q| {
                assert!(matches!(q.request,Request::Circular(r) if r.number()=="18"));
                document("18", "1")
            }),
        )?;
        assert_eq!(resumed.pending_count, 1);
        let fresh = store.import_gcn(select(&["17"]), &mut script(at, |_| document("17", "1")))?;
        assert_eq!(fresh.pending_count, 0);
        Ok(())
    })
}

#[test]
fn stopped_historical_fetch_survives_rescheduling_until_explicit_import() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        store.import_gcn(
            select(&["53"]),
            &mut script(at, |q| match q.request {
                Request::Circular(r) if r.version().is_none() => document("53", "3"),
                _ => failed(Failure::Denied),
            }),
        )?;
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let old = store.import_gcn(
            Action::Resume,
            &mut script(at, |q| {
                assert!(matches!(q.request,Request::Circular(r) if r.version()==Some("2")));
                document("53", "2")
            }),
        )?;
        assert_eq!(old.gap_count, 1);
        store.import_gcn(
            Action::Resume,
            &mut script(at, |_| panic!("retried denied v1")),
        )?;
        let fresh = store.import_gcn(
            select(&["53"]),
            &mut script(at, |q| match q.request {
                Request::Circular(r) => document("53", r.version().unwrap_or("3")),
                _ => panic!("unexpected page"),
            }),
        )?;
        assert_eq!(fresh.gap_count, 0);
        Ok(())
    })
}

#[test]
fn exhausted_archive_does_not_block_independent_revision_work() -> TestResult {
    with_scratch(|dir| {
        let mut at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        for action in [Action::Discover, Action::Resume, Action::Resume] {
            let page = store.import_gcn(action, &mut script(at, |_| failed(Failure::Timeout)))?;
            at = page.retry_at.ok_or("missing page cooldown")?;
        }
        store.import_gcn(select(&["14"]), &mut script(at, |_| document("14", "2")))?;
        let backfill = store.import_gcn(
            Action::Resume,
            &mut script(at, |q| {
                assert!(matches!(q.request,Request::Circular(r) if r.version()==Some("1")));
                document("14", "1")
            }),
        )?;
        assert_eq!(backfill.gap_count, 0);
        assert_ne!(backfill.boundary, Some(Boundary::Complete));
        assert_eq!(backfill.run.progress, Progress::Stopped);
        Ok(())
    })
}

#[test]
fn provider_cooldown_and_retry_limits_survive_restart() -> TestResult {
    with_scratch(|dir| {
        let at: UtcTime = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let until = at + Duration::from_secs(90);
        let deferred = store.import_gcn(
            select(&["11"]),
            &mut script(at, |_| Reply::Failed {
                reason: Failure::RateLimited,
                retry_after: Some(until),
            }),
        )?;
        assert_eq!(deferred.retry_at, Some(until));
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let blocked = store.import_gcn(
            Action::Resume,
            &mut script(at, |_| panic!("ignored Retry-After")),
        )?;
        assert_eq!(blocked.run.progress, Progress::Deferred);
        let backoff = store.import_gcn(
            Action::Resume,
            &mut script(until, |_| failed(Failure::Timeout)),
        )?;
        let retry = backoff.retry_at.ok_or("expected backoff")?;
        assert!((2000..=2255).contains(&(retry - until).num_milliseconds()));
        let stopped = store.import_gcn(
            Action::Resume,
            &mut script(retry, |_| failed(Failure::Server(503))),
        )?;
        assert_eq!(stopped.run.progress, Progress::Stopped);
        let later = stopped.retry_at.ok_or("missing final cooldown")?;
        let held = store.import_gcn(
            Action::Resume,
            &mut script(later, |_| panic!("exceeded retry limit")),
        )?;
        assert_eq!(held.run.progress, Progress::Stopped);
        assert_eq!(held.run.limit, Some(Limit::Retries));
        let fresh =
            store.import_gcn(select(&["11"]), &mut script(later, |_| document("11", "1")))?;
        assert_eq!(fresh.run.progress, Progress::Complete);
        Ok(())
    })
}

#[test]
fn conditional_fetch_is_scoped_to_the_exact_request_and_verified_bytes() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let first = store.import_gcn(
            select(&["901"]),
            &mut script(at, |q| {
                assert!(q.validator.is_none());
                match q.request {
                    Request::Circular(r) if r.version().is_none() => Reply::Data {
                        bytes: br#"{"circularId":"901","version":2}"#.to_vec(),
                        validator: Some(Validator::ETag("\"private-tag\"".into())),
                    },
                    _ => document("901", "1"),
                }
            }),
        )?;
        assert_eq!(first.run.attempts.len(), 2);
        assert!(!serde_json::to_string(&first)?.contains("private-tag"));
        let hash = first.run.attempts[0]
            .sha256
            .as_ref()
            .ok_or("missing hash")?;
        let later = at + Duration::from_secs(99);
        let mut conditional = script(later, |q| {
            assert!(matches!(q.validator,Some(Validator::ETag(v)) if v=="\"private-tag\""));
            Reply::NotModified
        });
        let fresh = store.import_gcn(select(&["901"]), &mut conditional)?;
        assert_eq!(
            fresh.run.attempts[0].revalidated_from.as_ref(),
            Some(&first.run.attempts[0].handle)
        );
        assert_eq!(fresh.last_success_at, Some(later));
        assert_eq!(first.run.revision, fresh.run.revision);
        std::fs::write(dir.join("blobs").join(hash), b"corrupt")?;
        let repaired = store.import_gcn(
            select(&["901"]),
            &mut script(later, |q| {
                assert!(q.validator.is_none());
                data(br#"{"circularId":"901","version":2}"#.to_vec())
            }),
        )?;
        assert_eq!(repaired.run.revision, first.run.revision);
        assert_eq!(
            store
                .read(
                    repaired.run.revision.as_deref().ok_or("missing pin")?,
                    later
                )?
                .len(),
            2
        );
        Ok(())
    })
}

#[test]
fn page_failure_and_a_crash_after_publication_resume_at_the_head() -> TestResult {
    const CHILD: &str = "REPLAY_TEST_GCN_INTERRUPTION";
    let at = "2026-03-22T01:00:00Z".parse()?;
    if std::env::var_os(CHILD).is_some() {
        let path = std::env::current_dir()?;
        assert_eq!(
            path.parent().ok_or("temporary directory")?.canonicalize()?,
            std::env::temp_dir().canonicalize()?
        );
        assert!(
            path.file_name()
                .is_some_and(|p| p.to_string_lossy().starts_with("replay-db-"))
        );
        let mut store = SqliteStore::open(".", Circulars)?;
        let mut count = 0;
        store.import_gcn(
            Action::Discover,
            &mut script(at, |q| {
                let db = Connection::open("evidence.sqlite3").expect("second connection");
                db.execute_batch("BEGIN EXCLUSIVE; ROLLBACK;")
                    .expect("transport called inside a transaction");
                count += 1;
                match count {
                    2 => failed(Failure::Provider),
                    4 => std::process::exit(67),
                    _ => respond(q.request, &HEAD),
                }
            }),
        )?;
        panic!("child missed interruption");
    }
    with_scratch(|dir| {
        let child = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "page_failure_and_a_crash_after_publication_resume_at_the_head",
                "--nocapture",
            ])
            .current_dir(dir)
            .env(CHILD, "yes")
            .output()?;
        assert_eq!(
            child.status.code(),
            Some(67),
            "{}",
            String::from_utf8_lossy(&child.stderr)
        );
        let mut store = SqliteStore::open(dir, Circulars)?;
        let saved = store.gcn_progress()?.ok_or("missing interrupted work")?;
        assert_eq!(saved.boundary, Some(Boundary::Interrupted));
        assert_eq!(saved.pending_count, 4);
        assert!(matches!(
            saved.run.attempts[1].outcome,
            Outcome::Failed(Failure::Provider)
        ));
        let pin = store.latest()?.ok_or("missing first publication")?;
        assert_eq!(store.resume()?.as_deref(), Some(pin.as_str()));
        assert_eq!(store.read(&pin, at)?.len(), 1);
        let mut source = script(at, |q| respond(q.request, &HEAD));
        let resumed = store.import_gcn(Action::Resume, &mut source)?;
        assert!(matches!(
            resumed.run.attempts[0].request,
            Request::Archive(ArchivePage::First)
        ));
        assert_eq!(resumed.boundary, Some(Boundary::ConfirmAgain));
        let done = store.import_gcn(Action::Resume, &mut source)?;
        assert_eq!(done.boundary, Some(Boundary::Complete));
        assert_eq!(store.read(&pin, at)?.len(), 1);
        assert_eq!(
            store
                .read(done.run.revision.as_deref().ok_or("no revision")?, at)?
                .len(),
            10
        );
        Ok(())
    })
}

#[test]
fn invalid_selection_or_damaged_checkpoint_fails_before_transport() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut no_requests = script(at, |_| panic!("out-of-scope request"));
        for action in [select(&[]), select(&["10", "/2"]), select(&["11"; 11])] {
            assert!(matches!(
                store.import_gcn(action, &mut no_requests),
                Err(StoreError::InvalidOperation)
            ));
        }
        assert!(store.gcn_progress()?.is_none());
        store.import_gcn(
            select(&["23"]),
            &mut script(at, |_| failed(Failure::Pending)),
        )?;
        let db = Connection::open(dir.join("evidence.sqlite3"))?;
        for damage in [
            "UPDATE gcn_checkpoint SET data=x'00'",
            "DELETE FROM gcn_checkpoint",
        ] {
            db.execute_batch(damage)?;
            assert!(matches!(store.gcn_progress(), Err(StoreError::Unavailable)));
            assert!(matches!(
                store.import_gcn(Action::Resume, &mut no_requests),
                Err(StoreError::Unavailable)
            ));
        }
        Ok(())
    })
}
