#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};
use replay_evidence::adapters::{
    circulars::Circulars,
    sqlite::{
        SqliteStore,
        evidence::{Origin, ReceiptEvidence},
    },
};
use replay_evidence::app::gcn::*;
use replay_evidence::app::{MAX_DATA_BYTES, Rejection, StoreError};
use replay_evidence::app::{Repository, Retention, Status};
use replay_evidence::core::{
    Delivery,
    Mode::{StrictPublic, StrictReceived},
    Request as Evidence, UtcTime,
    events::EventFilter,
    lead::{Exclusion, Mention, Pair, Proposal, Sample},
    reconciliation::Status::{Current, Earlier},
    reports::{
        Basis,
        ReportClock::{Archive, Public},
    },
    time::{self, Tai},
};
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
    mode: Mode,
}

fn script<F: FnMut(Fetch<'_>) -> Reply>(at: UtcTime, script: F) -> Script<F> {
    Script {
        at,
        script,
        mode: Mode::Synthetic,
    }
}

impl<F: FnMut(Fetch<'_>) -> Reply> Transport for Script<F> {
    fn mode(&self) -> Mode {
        self.mode
    }
    fn now(&self) -> UtcTime {
        self.at
    }
    fn fetch(&mut self, query: Fetch<'_>) -> Reply {
        assert_eq!(query.timeout, Duration::from_secs(10));
        (self.script)(query)
    }
}

// Exercise the live journal format with controlled bytes and no HTTP.
fn recorded(at: UtcTime, bytes: &[u8]) -> impl Transport + '_ {
    let mut transport = script(at, move |_| data(bytes));
    transport.mode = Mode::Live;
    transport
}

fn replace_attempts(db: &Connection, receipt: &str, data: &[u8]) -> rusqlite::Result<usize> {
    use sha2::{Digest, Sha256};
    db.execute(
        "UPDATE gcn_attempts SET data=?,sha256=? WHERE receipt=?",
        rusqlite::params![data, format!("{:x}", Sha256::digest(data)), receipt],
    )
}

#[test]
fn edition_dates_and_out_of_order_receipts_rebuild_independent_event_histories() -> TestResult {
    with_scratch(|dir| {
        let at = |s: &str| format!("2026-12-16T{s}Z").parse::<UtcTime>();
        let created = at("12:09:04.400")?;
        let edited = at("13:08:16.224")?;
        let one_ns = chrono::TimeDelta::nanoseconds(1);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let report = |v, edit: Option<UtcTime>, group| {
            serde_json::to_vec(&serde_json::json!({
                "circularId":46458,"version":v,"subject":"GRB 261216B","format":"text/plain",
                "body":"GRB 261216B: SVOM/VT RA 303.73743 deg, Dec 81.77884 deg (J2000).",
                "createdOn":created.timestamp_millis(),"editedOn":edit.map(|t|t.timestamp_millis()),
                "eventId":group, "laterField":true,
            }))
        };
        let v2 = report(2, Some(edited), "later group")?;
        let v1 = report(1, None, "first group")?;
        let first = store.import_gcn(select(&["46458"]), &mut recorded(at("13:20:00")?, &v2))?;
        let pin = first.run.revision.ok_or("missing v2")?;
        // The text is identical in both editions. Neither v1's later
        // retrieval nor the creation field on v2 can date missing v1.
        assert!(
            store
                .receipt_evidence(&pin, edited - one_ns, &[])?
                .circulars()
                .is_empty()
        );
        let filter = EventFilter::default();
        let missing = store.events_on(&pin, at("12:30:00")?, Public, None, &filter)?;
        assert!(missing.assessed.view.cases.reports.is_empty());
        assert!(missing.event_index.rows.is_empty());
        let prior = store.import_gcn(Action::Resume, &mut recorded(at("13:25:00")?, &v1))?;
        let prior = prior.run.attempts.last().ok_or("missing v1 attempt")?;
        let again = store.import_gcn(select(&["46458"]), &mut recorded(at("13:30:00")?, &v2))?;
        let revision = again.run.revision.ok_or("missing v1")?;
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let evidence = store.receipt_evidence(&revision, at("13:31:00")?, &[])?;
        assert_eq!(ReceiptEvidence::CONVERSION, time::VERSION);
        assert_eq!(evidence.revision(), revision);
        assert_eq!(evidence.through().utc(), Some(at("13:31:00")?));
        assert_eq!(evidence.circulars().len(), 2);
        let find = |token| {
            evidence
                .circulars()
                .iter()
                .find(|(_, e)| e.number == "46458" && e.version.as_deref() == Some(token))
                .ok_or("missing exact edition")
        };
        let (original, one) = find("1")?;
        let (correction, two) = find("2")?;
        for (edition, attempt, requested, basis, date) in [
            (
                one,
                prior,
                Some("1"),
                Basis::CreatedOn,
                "2026-12-16T12:09:04.400Z",
            ),
            (
                two,
                &first.run.attempts[0],
                None,
                Basis::EditedOn,
                "2026-12-16T13:08:16.224Z",
            ),
        ] {
            let release = edition.release.as_ref().ok_or("missing release")?;
            assert_eq!((release.basis, release.utc.as_str()), (basis, date));
            let receipt = edition.received().ok_or("missing receipt")?;
            assert_eq!(receipt.operation, attempt.handle);
            assert_eq!(receipt.received_at, attempt.received_at);
            assert_eq!(Some(&receipt.sha256), attempt.sha256.as_ref());
            let Origin::Gcn {
                request,
                requested_at,
            } = &receipt.origin
            else {
                return Err("unverified GCN capture".into());
            };
            assert_eq!((request.number(), request.version()), ("46458", requested));
            assert_eq!(*requested_at, attempt.requested_at);
        }
        let released = store.receipt_evidence(&pin, edited, &[])?;
        let report = released
            .circulars()
            .get(correction)
            .ok_or("missing public edit")?;
        assert!(report.received().is_none() && report.public_capture.is_none());
        assert!(report.release.is_some());
        assert!(
            !store
                .receipt_evidence(&pin, at("13:31:00")?, &[])?
                .circulars()
                .contains_key(original)
        );

        // Arithmetic control for an invented endpoint, not a Case B claim.
        let pair = Pair {
            episode: "episode",
            candidate: "candidate",
        };
        let tick = |utc| Tai::from_utc(utc).ok_or("unsupported test time");
        let inputs = [correction.as_str()];
        let proposals =
            [tick(created)?, tick(edited)?, tick(at("13:20:00")?)?].map(|at| Proposal {
                pair,
                at,
                inputs: &inputs,
            });
        let mentions = [Mention {
            pair,
            edition: original,
        }];
        for (clock, expected) in [(StrictPublic, edited), (StrictReceived, at("13:20:00")?)] {
            let lead = evidence
                .lead(clock, pair, Sample::CoveredMatch, &proposals, &mentions)
                .map_err(|why| format!("missing bound: {why:?}"))?;
            assert_eq!(lead.proposed_at, tick(expected)?);
            assert_eq!(lead.first_mention, tick(created)?..=tick(created)?);
        }
        assert_eq!(
            released.lead(
                StrictReceived,
                pair,
                Sample::CoveredMatch,
                &proposals,
                &mentions
            ),
            Err(Exclusion::UnavailableInputs)
        );
        let horizon = at("12:30:00")?;
        let proposed = [Proposal {
            pair,
            at: tick(horizon)?,
            inputs: &[original],
        }];
        let compare = |prefix: &ReceiptEvidence<'_>, claims: &[Mention<'_>]| {
            prefix
                .lead(StrictPublic, pair, Sample::CoveredMatch, &proposed, claims)
                .map(|lead| lead.first_mention)
        };
        let prefix = store.receipt_evidence(&revision, horizon, &[])?;
        assert!(!prefix.circulars().contains_key(correction));
        let claims = [original, correction].map(|edition| Mention { pair, edition });
        assert_eq!(
            compare(&prefix, &claims),
            Ok(tick(created)?..=tick(created)?)
        );
        assert_eq!(compare(&prefix, &claims[1..]), Err(Exclusion::NoMention));
        assert_eq!(
            compare(
                &prefix,
                &[Mention {
                    pair,
                    edition: "missing"
                }]
            ),
            Err(Exclusion::UnknownPublication)
        );
        store.acknowledge_events(&revision)?;
        let run = store.published_run(&revision)?;
        let early = store.events_on(&pin, at("12:30:00")?, Public, None, &filter)?;
        assert_eq!(serde_json::to_value(missing)?, serde_json::to_value(early)?);
        for (t, versions) in [
            ("13:15:00", vec![]),
            ("13:21:00", vec![Current]),
            ("13:31:00", vec![Current, Earlier]),
        ] {
            let view = store
                .events_at(&revision, at(t)?, None, &filter)?
                .assessed
                .view;
            assert_eq!(view.reconciliation.versions, versions);
            assert_eq!(
                view.cases
                    .reports
                    .first()
                    .and_then(|r| r.version.as_deref()),
                (!versions.is_empty()).then_some("2")
            );
        }
        for clock in [Public, Archive] {
            let read = |t| store.events_on(&revision, t, clock, None, &filter);
            assert!(
                read(created - one_ns)?
                    .assessed
                    .view
                    .cases
                    .reports
                    .is_empty()
            );
            let initial = read(created)?;
            assert!(initial.visit.is_none());
            assert_eq!(initial.event_index.mapped, 1);
            assert_eq!(initial.assessed.assessment.events[0].opened_at, created);
            let old = &initial.assessed.view.cases.reports[0];
            assert_eq!(old.version.as_deref(), Some("1"));
            assert!(old.receipt().is_none() && old.group_hint.is_none());
            assert!(!serde_json::to_string(&initial)?.contains("unrecognized field"));
            let changed = read(edited)?.assessed.view;
            assert_eq!(changed.reconciliation.versions, [Earlier, Current]);
            assert_ne!(
                changed.cases.reports[0].payload_sha256,
                changed.cases.reports[1].payload_sha256
            );
            assert_eq!(changed.reconciliation.work[1].at, edited);
            let before = serde_json::to_value(read(edited - one_ns)?)?;
            let path = dir.join("blobs").join(
                first.run.attempts[0]
                    .sha256
                    .as_deref()
                    .ok_or("missing hash")?,
            );
            std::fs::write(&path, "changed")?;
            if clock == Public {
                let damaged = store.receipt_evidence(&revision, horizon, &[])?;
                assert_eq!(
                    compare(&damaged, &claims),
                    Err(Exclusion::UnknownPublication)
                );
                assert!(
                    !store
                        .receipt_evidence(&revision, edited - one_ns, &[])?
                        .circulars()
                        .contains_key(correction)
                );
                assert!(matches!(
                    store.receipt_evidence(&revision, edited, &[]),
                    Err(StoreError::Unavailable)
                ));
            }
            assert_eq!(serde_json::to_value(read(edited - one_ns)?)?, before);
            std::fs::remove_file(&path)?;
            assert_eq!(serde_json::to_value(read(edited - one_ns)?)?, before);
            assert!(matches!(read(edited), Err(StoreError::Unavailable)));
            std::fs::write(&path, &v2)?;
            let db = Connection::open(dir.join("evidence.sqlite3"))?;
            let original = &first.run.attempts[0];
            let change_creation = |stamp: &str| {
                db.execute(
                    "UPDATE versions SET published_at=? WHERE identity='2'",
                    [stamp],
                )
            };
            assert_eq!(change_creation("2026-12-16T12:bad")?, 1);
            assert_eq!(serde_json::to_value(read(edited - one_ns)?)?, before);
            assert!(matches!(read(edited), Err(StoreError::Unavailable)));
            change_creation(&created.to_rfc3339_opts(chrono::SecondsFormat::Nanos, true))?;
            for table in ["deliveries", "receipts", "report_origins"] {
                let change = |stamp: &str| {
                    db.execute(
                        &format!("UPDATE {table} SET received_at=? WHERE operation=?"),
                        [stamp, &original.handle],
                    )
                };
                assert_eq!(change("broken")?, 1);
                assert_eq!(serde_json::to_value(read(edited - one_ns)?)?, before);
                assert!(matches!(read(edited), Err(StoreError::Unavailable)));
                change(
                    &original
                        .received_at
                        .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
                )?;
            }
            if clock == Public {
                // v2 was fetched first. Damage to its reference or data must
                // neither mask the later v1 fetch nor substitute a repeat.
                let (serial, data): (i64, Vec<u8>) = db.query_row(
                    "SELECT serial,data FROM gcn_attempts ORDER BY serial LIMIT 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                let change = |receipt: &str, bytes: &[u8]| {
                    db.execute(
                        "UPDATE gcn_attempts SET receipt=?, data=? WHERE serial=?",
                        rusqlite::params![receipt, bytes, serial],
                    )
                };
                for (id, body) in [
                    (&prior.handle, data.as_slice()),
                    (&original.handle, b"broken"),
                ] {
                    assert_eq!(change(id, body)?, 1);
                    assert_eq!(serde_json::to_value(read(edited - one_ns)?)?, before);
                    assert!(matches!(read(edited), Err(StoreError::Unavailable)));
                }
                change(&original.handle, &data)?;
            }
            let point_origin_at = |payload: &str| {
                db.execute(
                    "UPDATE report_origins SET payload_sha256=? WHERE operation=?",
                    [payload, &prior.handle],
                )
            };
            assert_eq!(
                point_origin_at(&changed.cases.reports[1].payload_sha256)?,
                1
            );
            assert!(
                read(created - one_ns)?
                    .assessed
                    .view
                    .cases
                    .reports
                    .is_empty()
            );
            assert!(matches!(read(created), Err(StoreError::Unavailable)));
            point_origin_at(&old.payload_sha256)?;
            for (change, stamp) in [
                ("UPDATE versions SET edited_at=? WHERE identity='2'", edited),
                (
                    "UPDATE versions SET published_at=? WHERE identity='1'",
                    created,
                ),
            ] {
                assert_eq!(db.execute(change, [None::<String>])?, 1);
                if stamp == edited {
                    assert_eq!(serde_json::to_value(read(edited - one_ns)?)?, before);
                }
                assert!(matches!(read(edited), Err(StoreError::Unavailable)));
                db.execute(
                    change,
                    [stamp.to_rfc3339_opts(chrono::SecondsFormat::Nanos, true)],
                )?;
            }
            db.execute(
                "UPDATE versions SET identity_kind='unordered' WHERE identity='2'",
                [],
            )?;
            assert!(matches!(read(edited), Err(StoreError::Unavailable)));
            db.execute(
                "UPDATE versions SET identity_kind='token' WHERE identity='2'",
                [],
            )?;
        }
        assert_eq!(store.published_run(&revision)?, run);
        Ok(())
    })
}

#[test]
fn a_public_capture_belongs_only_to_its_own_pin_and_never_uses_a_files_receipt() -> TestResult {
    for version in [Some(2), None] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let created: UtcTime = "2026-03-22T04:32:32.742Z".parse()?;
            let captured = created + Duration::from_secs(3600);
            let bytes = serde_json::to_vec(&serde_json::json!({
                "circularId":732, "version":version, "createdOn":created.timestamp_millis(),
                "subject":"EP260321a","format":"text/plain","body":"ZTFtest is a candidate."
            }))?;
            let local = store
                .import_circular(created, &bytes, None)?
                .revision
                .ok_or("missing upload")?;
            let fetched = store.import_gcn(select(&["732"]), &mut recorded(captured, &bytes))?;
            let pin = fetched.run.revision.ok_or("missing capture")?;
            let read =
                |id: &str, at, clock| store.events_on(id, at, clock, None, &EventFilter::default());
            let check_excluded = || -> TestResult {
                for (id, at, clock) in [
                    (&local, captured, Public),
                    (&pin, captured - chrono::TimeDelta::nanoseconds(1), Public),
                    (&pin, captured, Archive),
                ] {
                    assert!(read(id, at, clock)?.assessed.view.cases.reports.is_empty());
                }
                Ok(())
            };
            check_excluded()?;
            let local_only = store.receipt_evidence(&local, captured, &[])?;
            let (key, upload) = local_only
                .circulars()
                .first_key_value()
                .ok_or("missing file")?;
            assert!(upload.release.is_none() && upload.public_capture.is_none());
            // The later live capture proves no release date for this
            // version. Its mention still censors a local proposal.
            let prefix = store.receipt_evidence(&pin, created, &[])?;
            let pair = Pair {
                episode: "episode",
                candidate: "candidate",
            };
            assert_eq!(
                prefix.lead(
                    StrictReceived,
                    pair,
                    Sample::CoveredMatch,
                    &[Proposal {
                        pair,
                        at: prefix.through(),
                        inputs: &[key]
                    }],
                    &[Mention { pair, edition: key }],
                ),
                Err(Exclusion::UnknownPublication)
            );
            let evidence = store.receipt_evidence(&pin, captured, &[])?;
            let edition = evidence.circulars().get(key).ok_or("missing edition")?;
            assert!(edition.release.is_none());
            assert_eq!(edition.received().map(|r| r.received_at), Some(created));
            assert_eq!(
                edition.public_capture.as_ref().map(|r| r.received_at),
                Some(captured)
            );
            let public = read(&pin, captured, Public)?;
            assert_eq!(public.assessed.assessment.decisions[0].at, captured);
            assert_eq!(
                serde_json::to_value(&public)?["cases"]["reports"][0]["basis"],
                "publicCapture"
            );
            let db = Connection::open(dir.join("evidence.sqlite3"))?;
            let operation = &fetched.run.attempts[0].handle;
            // Creation does not date either of these editions. Only the
            // public capture makes its damaged metadata relevant.
            for damage in [
                "UPDATE versions SET published_at='2026-03-22T04:bad'",
                "UPDATE versions SET published_at=CAST(substr(published_at,1,13) ||
                    X'FF' || substr(published_at,15) AS TEXT)",
            ] {
                assert_eq!(db.execute(damage, [])?, 1);
                check_excluded()?;
                assert!(matches!(
                    read(&pin, captured, Public),
                    Err(StoreError::Unavailable)
                ));
                db.execute(
                    "UPDATE versions SET published_at=?",
                    [created.to_rfc3339_opts(chrono::SecondsFormat::Nanos, true)],
                )?;
            }
            assert_eq!(db.execute("UPDATE documents SET external_id='733'", [])?, 1);
            assert!(
                read(&pin, created, Public)?
                    .assessed
                    .view
                    .cases
                    .reports
                    .is_empty()
            );
            assert!(matches!(
                read(&pin, captured, Public),
                Err(StoreError::Unavailable)
            ));
            db.execute("UPDATE documents SET external_id='732'", [])?;
            for table in ["report_origins", "receipts"] {
                let original: (String, String) = db.query_row(
                    &format!("SELECT received_at,request FROM {table} WHERE operation=?"),
                    [operation],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                for (field, changed) in [
                    ("received_at", "2026-03-22T06:32:32.742000000Z".to_owned()),
                    (
                        "request",
                        serde_json::to_string(&Evidence::Circular("local-file".into()))?,
                    ),
                ] {
                    db.execute(
                        &format!("UPDATE {table} SET {field}=? WHERE operation=?"),
                        [&changed, operation],
                    )?;
                    assert!(
                        read(&pin, created, Public)?
                            .assessed
                            .view
                            .cases
                            .reports
                            .is_empty()
                    );
                    assert!(matches!(
                        read(&pin, captured, Public),
                        Err(StoreError::Unavailable)
                    ));
                    db.execute(
                        &format!("UPDATE {table} SET received_at=?,request=? WHERE operation=?"),
                        [&original.0, &original.1, operation],
                    )?;
                }
            }
            let replace_attempt = |data: &[u8]| replace_attempts(&db, operation, data);
            let attempt = &fetched.run.attempts[0];
            let mut wrong_owner = serde_json::to_value((attempt, None::<Validator>, Mode::Live))?;
            wrong_owner[0]["handle"] = serde_json::json!(local);
            assert_eq!(replace_attempt(&serde_json::to_vec(&wrong_owner)?)?, 1);
            assert!(matches!(
                read(&pin, captured, Public),
                Err(StoreError::Unavailable)
            ));
            // Old, checksummed attempts without a mode remain operational
            // evidence but cannot prove a public capture.
            replace_attempt(&serde_json::to_vec(&(attempt, None::<Validator>))?)?;
            let legacy = store.receipt_evidence(&pin, captured, &[])?;
            assert!(
                legacy
                    .circulars()
                    .get(key)
                    .is_some_and(|e| e.public_capture.is_none())
            );
            assert!(
                read(&pin, captured, Public)?
                    .assessed
                    .view
                    .cases
                    .reports
                    .is_empty()
            );
            db.execute(
                "UPDATE gcn_attempts SET sha256='broken' WHERE receipt IS NOT NULL",
                [],
            )?;
            assert!(matches!(
                read(&pin, captured, Public),
                Err(StoreError::Unavailable)
            ));
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn a_repeated_wrapper_cannot_replace_the_first_public_capture_on_a_damaged_pin() -> TestResult {
    for damage in [
        "UPDATE gcn_attempts SET sha256='broken' WHERE receipt=?",
        "UPDATE report_origins SET sha256=printf('%064d',0) WHERE operation=?",
    ] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let first: UtcTime = "2026-03-22T01:00:00Z".parse()?;
            let repeated = first + Duration::from_secs(3600);
            let mut fetch = |at, group| {
                let bytes = serde_json::json!({
                    "circularId":732, "version":1, "eventId":group,
                    "createdOn":first.timestamp_millis() - 1
                })
                .to_string();
                store.import_gcn(select(&["732"]), &mut recorded(at, bytes.as_bytes()))
            };
            let original = fetch(first, "one")?;
            let again = fetch(repeated, "two")?;
            let revision = again.run.revision.ok_or("missing second wrapper")?;
            let db = Connection::open(dir.join("evidence.sqlite3"))?;
            assert_eq!(db.execute(damage, [&again.run.attempts[0].handle])?, 1);
            let prefix = store.receipt_evidence(&revision, first, &[])?;
            let capture = prefix
                .circulars()
                .values()
                .next()
                .and_then(|report| report.public_capture.as_ref())
                .ok_or("lost first proof")?;
            assert_eq!(capture.operation, original.run.attempts[0].handle);
            assert!(matches!(
                store.receipt_evidence(&revision, repeated, &[]),
                Err(StoreError::Unavailable)
            ));
            Ok(())
        })?;
    }
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let first: UtcTime = "2026-03-22T01:00:00Z".parse()?;
        let repeated = first + Duration::from_secs(3600);
        let mut fetch = |at, group| {
            let bytes = serde_json::json!({"circularId":732, "eventId":group}).to_string();
            store.import_gcn(select(&["732"]), &mut recorded(at, bytes.as_bytes()))
        };
        let original = fetch(first, "one")?;
        let repeat = fetch(first + Duration::from_secs(1800), "one")?;
        assert!(matches!(
            &repeat.run.attempts[0].outcome,
            Outcome::Published { receipt, repeated: true, .. }
                if receipt == &original.run.attempts[0].handle
        ));
        let again = fetch(repeated, "two")?;
        let revision = again.run.revision.ok_or("missing second wrapper")?;
        assert_eq!(store.read(&revision, repeated)?.len(), 2);
        let read = |at, clock| store.events_on(&revision, at, clock, None, &EventFilter::default());
        let reports = read(repeated, Public)?.assessed.view.cases.reports;
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].available_by(), first);
        with_scratch(|target| {
            use replay_evidence::adapters::sqlite::recovery::{backup, restore};
            let generation = target.join("generation");
            let copy = target.join("copy");
            backup(dir, &generation)?;
            restore(&generation, &copy)?;
            let workspace = copy.join("workspace");
            let mut restored = SqliteStore::open(&workspace, Circulars)?;
            let mut offline = script(repeated, |_| panic!("unexpected fetch during resume"));
            offline.mode = Mode::Live;
            let resumed = restored.import_gcn(Action::Resume, &mut offline)?;
            assert_eq!(resumed.run.id, again.run.id);
            assert_eq!(
                restored
                    .events_on(&revision, repeated, Public, None, &EventFilter::default())?
                    .assessed
                    .view
                    .cases
                    .reports,
                reports
            );
            drop(restored);
            let path = workspace.join("evidence.sqlite3");
            let intact = std::fs::read(&path)?;
            for (i, damage) in [
                "DELETE FROM gcn_attempts",
                "UPDATE gcn_attempts SET scope='other' WHERE serial=1",
                "UPDATE gcn_attempts SET run=(SELECT run FROM gcn_attempts WHERE serial=2) WHERE serial=1",
                "UPDATE gcn_runs SET data=CAST(json_set(CAST(data AS TEXT),'$.attempts',json('[]')) AS BLOB)",
                "DELETE FROM gcn_attempts WHERE serial=3;
                 UPDATE gcn_runs SET data=CAST(json_set(CAST(data AS TEXT),'$.attempts',json('[]')) AS BLOB)
                 WHERE id=(SELECT json_extract(CAST(data AS TEXT),'$.run.id') FROM gcn_checkpoint)",
            ].iter().enumerate() {
                Connection::open(&path)?.execute_batch(damage)?;
                let bad = target.join(format!("bad-gcn-{i}"));
                assert!(backup(&workspace, &bad).is_err(), "{damage}");
                assert!(!bad.join("snapshot").exists());
                std::fs::write(&path, &intact)?;
            }
            let attempt = &again.run.attempts[0];
            let legacy = serde_json::to_vec(&(attempt, None::<Validator>))?;
            assert_eq!(
                replace_attempts(&Connection::open(&path)?, &attempt.handle, &legacy)?,
                1
            );
            backup(&workspace, &target.join("legacy"))?;
            Ok(())
        })?;
        let db = Connection::open(dir.join("evidence.sqlite3"))?;
        // Either clock can sort the damaged capture behind the intact repeat.
        for table in ["report_origins", "receipts"] {
            let change = |stamp: &str| {
                db.execute(
                    &format!("UPDATE {table} SET received_at=? WHERE operation=?"),
                    [stamp, &original.run.attempts[0].handle],
                )
            };
            assert_eq!(change("2026-03-22T03:00:00.000000000Z")?, 1);
            assert!(
                read(repeated, Archive)?
                    .assessed
                    .view
                    .cases
                    .reports
                    .is_empty()
            );
            assert!(matches!(
                read(repeated, Public),
                Err(StoreError::Unavailable)
            ));
            change("2026-03-22T01:00:00.000000000Z")?;
        }
        let change_index = |receipt: Option<&str>| {
            db.execute(
                "UPDATE gcn_attempts SET receipt=? WHERE run=?",
                rusqlite::params![receipt, original.run.id],
            )
        };
        assert_eq!(change_index(None)?, 1);
        assert!(matches!(
            read(repeated, Public),
            Err(StoreError::Unavailable)
        ));
        let owner = &original.run.attempts[0].handle;
        assert_eq!(change_index(Some(owner))?, 1);
        let overwrite_owner = |run: &str| {
            db.execute(
                "UPDATE gcn_attempts SET (data,sha256)=(
                    SELECT data,sha256 FROM gcn_attempts WHERE run=?2
                 ) WHERE run=?1",
                [&original.run.id, run],
            )
        };
        let check_damage = || {
            assert!(matches!(
                read(first - chrono::TimeDelta::nanoseconds(1), Public),
                Ok(view) if view.assessed.view.cases.reports.is_empty()
            ));
            for at in [first, repeated] {
                assert!(matches!(read(at, Public), Err(StoreError::Unavailable)));
            }
        };
        // The two rows now carry the same repeat handle. That is impossible
        // even in legacy stores that allowed reuse of unverified receipts.
        assert_eq!(overwrite_owner(&repeat.run.id)?, 1);
        check_damage();
        let attempt = &repeat.run.attempts[0];
        let legacy = serde_json::to_vec(&(attempt, None::<Validator>))?;
        assert_eq!(replace_attempts(&db, owner, &legacy)?, 2);
        check_damage();
        assert_eq!(
            db.execute("DELETE FROM gcn_attempts WHERE run=?", [&repeat.run.id])?,
            1
        );
        assert!(read(first, Public)?.assessed.view.cases.reports.is_empty());
        // A single modern live repeat requires an authenticated original.
        let live = serde_json::to_vec(&(attempt, None::<Validator>, Mode::Live))?;
        assert_eq!(replace_attempts(&db, owner, &live)?, 1);
        check_damage();
        // Its checked outcome still names the receipt after losing the index.
        change_index(None)?;
        check_damage();
        change_index(Some(owner))?;
        assert_eq!(overwrite_owner(&again.run.id)?, 1);
        check_damage();
        Ok(())
    })
}

#[test]
fn a_repeated_fetch_after_restart_does_not_change_membership() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut source = script(at, |_| document("732", "1"));
        let mut store = SqliteStore::open_synthetic(dir)?;
        let first = store.import_gcn(select(&["732"]), &mut source)?;
        let pin = store.latest()?.ok_or("missing first revision")?;
        drop(store);
        let mut store = SqliteStore::open_synthetic(dir)?;
        let again = store.import_gcn(select(&["732"]), &mut source)?;
        assert_ne!(again.run.attempts[0].handle, first.run.attempts[0].handle);
        assert!(matches!(
            again.run.attempts[0].outcome,
            Outcome::Published { repeated: true, .. }
        ));
        assert_eq!(store.latest()?.as_deref(), Some(pin.as_str()));
        assert_eq!(store.read(&pin, at)?.len(), 1);
        assert!(matches!(
            store.receipt_evidence(&pin, at, &[]),
            Err(StoreError::DifferentProfile)
        ));
        assert!(
            store
                .events_on(&pin, at, Public, None, &EventFilter::default())?
                .assessed
                .view
                .cases
                .reports
                .is_empty()
        );
        let completed = store.import_gcn(
            Action::Resume,
            &mut script(at, |_| panic!("restarted finished work")),
        )?;
        assert_eq!(completed.run.id, again.run.id);
        with_scratch(|target| {
            use replay_evidence::adapters::sqlite::recovery::{backup, restore};
            let generation = target.join("generation");
            let copy = target.join("copy");
            backup(dir, &generation)?;
            restore(&generation, &copy)?;
            let workspace = copy.join("workspace");
            // Both operations have exactly the same clocks. The two
            // independent run records still order the owner before the repeat.
            Connection::open(workspace.join("evidence.sqlite3"))?.execute_batch(
                "UPDATE gcn_attempts SET serial=-serial; UPDATE gcn_attempts SET serial=3+serial",
            )?;
            assert!(backup(&workspace, &target.join("reordered")).is_err());
            Ok(())
        })?;
        Connection::open(dir.join("evidence.sqlite3"))?.execute(
            "UPDATE gcn_runs SET data=CAST(json_set(CAST(data AS TEXT),'$.mode','live') AS BLOB)",
            [],
        )?;
        assert!(
            store
                .events_on(&pin, at, Public, None, &EventFilter::default())?
                .assessed
                .view
                .cases
                .reports
                .is_empty()
        );
        drop(store);
        // A pre-isolation workspace used the ordinary profile even for a
        // scripted GCN journal. The checked checkpoint still identifies it.
        Connection::open(dir.join("evidence.sqlite3"))?
            .execute("UPDATE profile SET mode='strict-received'", [])?;
        assert!(matches!(
            SqliteStore::open(dir, Circulars),
            Err(StoreError::DifferentProfile)
        ));
        Ok(())
    })
}

#[test]
fn a_later_capture_can_first_verify_an_edit_after_an_early_reply() -> TestResult {
    for version in [Some(1), None] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let early: UtcTime = "2026-03-22T13:00:00Z".parse()?;
            let edited = early + Duration::from_secs(1);
            let bytes = serde_json::to_vec(&serde_json::json!({
                "circularId":732, "version":version, "createdOn":early.timestamp_millis(), "editedOn":edited.timestamp_millis()
            }))?;
            let mut fetch = |t| store.import_gcn(select(&["732"]), &mut recorded(t, &bytes));
            let first = fetch(early)?.run.revision.ok_or("missing first pin")?;
            let second = fetch(early + Duration::from_secs(3600))?
                .run
                .revision
                .ok_or("missing second pin")?;
            let third = fetch(early + Duration::from_secs(7200))?
                .run
                .revision
                .ok_or("missing third pin")?;
            assert_eq!(second, third);
            let first_pin = store.receipt_evidence(&first, edited, &[])?;
            let (key, initial) = first_pin
                .circulars()
                .first_key_value()
                .ok_or("missing early receipt")?;
            assert!(initial.release.is_none() && initial.public_capture.is_none());
            let corrected =
                store.receipt_evidence(&second, early + Duration::from_secs(3600), &[])?;
            let edition = corrected
                .circulars()
                .get(key)
                .ok_or("missing verified edit")?;
            assert_eq!(edition.received().map(|r| r.received_at), Some(early));
            assert_eq!(
                edition.public_capture.as_ref().map(|r| r.received_at),
                Some(early + Duration::from_secs(3600))
            );
            let tick = chrono::TimeDelta::nanoseconds(1);
            for (pin, at, count) in [
                (&first, edited, 0),
                (&second, edited - tick, 0),
                (&second, edited, 1),
                (&second, edited + tick, 1),
            ] {
                let view = store.events_on(pin, at, Public, None, &EventFilter::default())?;
                assert_eq!(view.assessed.view.cases.reports.len(), count);
                if count == 1 {
                    assert_eq!(
                        serde_json::to_value(view)?["cases"]["reports"][0]["basis"],
                        "editedOn"
                    );
                }
            }
            if version.is_none() {
                let future = early + Duration::from_secs(10_800);
                let changed = serde_json::to_vec(&serde_json::json!({
                    "circularId":732, "editedOn":future.timestamp_millis(), "subject":"EP260321a"
                }))?;
                let later = store.import_gcn(select(&["732"]), &mut recorded(future, &changed))?;
                let revision = later.run.revision.ok_or("missing later edit")?;
                let read =
                    || store.events_on(&revision, edited, Public, None, &EventFilter::default());
                let expected = serde_json::to_value(read()?)?;
                assert_eq!(expected["cases"]["reports"][0]["basis"], "editedOn");
                let path = dir.join("blobs").join(
                    later.run.attempts[0]
                        .sha256
                        .as_deref()
                        .ok_or("missing hash")?,
                );
                std::fs::write(&path, "replaced")?;
                assert_eq!(serde_json::to_value(read()?)?, expected);
                std::fs::remove_file(path)?;
                assert_eq!(serde_json::to_value(read()?)?, expected);
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn mismatches_never_enter_a_pin_and_only_published_versions_close_a_gap() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
            let mut store = SqliteStore::open_synthetic(dir)?;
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
            let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        with_scratch(|target| {
            let generation = target.join("lost-correction");
            assert!(replay_evidence::adapters::sqlite::recovery::backup(dir, &generation).is_err());
            assert!(!generation.join("snapshot").exists());
            Ok(())
        })?;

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
        with_scratch(|target| {
            replay_evidence::adapters::sqlite::recovery::backup(dir, &target.join("repaired"))?;
            Ok(())
        })?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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

        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
            let mut store = SqliteStore::open_synthetic(dir)?;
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
            let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
        let halted = store.import_gcn(
            select(&["17", "18"]),
            &mut script(at, |_| data("malformed")),
        )?;
        assert_eq!(halted.run.limit, Some(Limit::FreshAction));
        drop(store);
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
        store.import_gcn(
            select(&["53"]),
            &mut script(at, |q| match q.request {
                Request::Circular(r) if r.version().is_none() => document("53", "3"),
                _ => failed(Failure::Denied),
            }),
        )?;
        drop(store);
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        with_scratch(|target| {
            use replay_evidence::adapters::sqlite::recovery::{backup, restore};
            let generation = target.join("generation");
            let copy = target.join("copy");
            backup(dir, &generation)?;
            restore(&generation, &copy)?;
            let workspace = copy.join("workspace");
            let db = Connection::open(workspace.join("evidence.sqlite3"))?;
            assert_eq!(
                db.execute("UPDATE gcn_attempts SET serial=4 WHERE serial=1", [])?,
                1
            );
            assert!(backup(&workspace, &target.join("broken-retry")).is_err());
            Ok(())
        })?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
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
        let mut store = SqliteStore::open_synthetic(".")?;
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
        let mut store = SqliteStore::open_synthetic(dir)?;
        let saved = store.gcn_progress()?.ok_or("missing interrupted work")?;
        assert_eq!(saved.boundary, Some(Boundary::Interrupted));
        assert_eq!(saved.pending_count, 4);
        assert_eq!(saved.run.progress, Progress::Pending);
        assert_eq!(saved.last_success_at, None);
        assert!(matches!(
            saved.run.attempts[1].outcome,
            Outcome::Failed(Failure::Provider)
        ));
        let pin = store.latest()?.ok_or("missing first publication")?;
        assert_eq!(saved.run.revision.as_ref(), Some(&pin));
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
fn a_first_gcn_request_cannot_cross_the_workspace_profile() -> TestResult {
    for mode in [Mode::Live, Mode::Synthetic] {
        with_scratch(|dir| {
            let mut store = match mode {
                Mode::Live => SqliteStore::open_synthetic(dir)?,
                Mode::Synthetic => SqliteStore::open(dir, Circulars)?,
            };
            let mut source = script("2026-03-22T01:00:00Z".parse()?, |_| {
                panic!("unexpected fetch")
            });
            source.mode = mode;
            assert!(matches!(
                store.import_gcn(select(&["23"]), &mut source),
                Err(StoreError::DifferentProfile)
            ));
            assert!(store.gcn_progress()?.is_none());
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn invalid_selection_or_damaged_checkpoint_fails_before_transport() -> TestResult {
    with_scratch(|dir| {
        let at = "2026-03-22T01:00:00Z".parse()?;
        let mut store = SqliteStore::open_synthetic(dir)?;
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
