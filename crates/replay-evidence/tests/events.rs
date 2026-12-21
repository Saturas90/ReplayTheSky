use replay_evidence::adapters::{
    circulars::Circulars,
    sqlite::{EventView, SqliteStore, Visit},
};
use replay_evidence::app::{Repository, Retention, StoreError};
use replay_evidence::core::{
    Delivery, Request, UtcTime,
    assessment::State,
    events::{EventFilter, Kind},
    reconciliation::Anchor,
    reports::{Detail, ReportClock},
};
use serde_json::{Value, json};
#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};

fn at(second: u32) -> TestResult<UtcTime> {
    Ok(format!("2026-03-22T09:00:{second:02}Z").parse()?)
}

fn source(number: u32, version: u32, subject: &str, body: &str) -> Value {
    json!({"circularId":number,"version":version,"subject":subject,"body":body,"format":"text/plain"})
}

fn import(store: &mut SqliteStore<Circulars>, second: u32, data: &Value) -> TestResult<String> {
    store
        .import_circular(at(second)?, data.to_string().as_bytes(), None)?
        .revision
        .ok_or_else(|| "missing fixture revision".into())
}

const EP: &str = "EP260321a";
const GRB: &str = "GRB 260321B";
const POINT: &str = "EP260321a: FXT RA 1 deg, Dec 0 deg (J2000).";
const SUPPORT: &str = "ZTFtest is a candidate.";

#[test]
fn a_later_name_and_a_confirmed_visit_cannot_change_a_pinned_search() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let first = import(&mut store, 1, &source(1, 1, EP, POINT))?;
        let query = EventFilter {
            name: "ZTFtest".into(),
            ..Default::default()
        };
        let early = store.events_at(&first, at(1)?, None, &query)?;
        assert!(early.event_index.visible.is_empty());
        let latest = import(&mut store, 2, &source(2, 1, EP, SUPPORT))?;
        let current = filtered_latest(&store, &query)?;
        assert_eq!(current.event_index.visible.len(), 1);
        assert_eq!(current.event_index.mapped, 1);
        assert!(
            current
                .visit
                .ok_or("missing visit")?
                .previous_revision
                .is_none()
        );
        assert_eq!(
            store.acknowledge_events(&first),
            Err(StoreError::UnknownRevision)
        );
        store.acknowledge_events(&latest)?;
        assert!(
            store
                .events_at(&latest, at(2)?, None, &query)?
                .visit
                .is_none()
        );
        let pinned = store.events_at(&first, at(1)?, None, &query)?;
        assert_eq!(serde_json::to_value(&early)?, serde_json::to_value(pinned)?);
        let rewound = store.events_at(&latest, at(1)?, None, &query)?;
        assert!(rewound.visit.is_none());
        assert_eq!(early.event_index, rewound.event_index);
        Ok(())
    })
}

fn latest(store: &SqliteStore<Circulars>) -> TestResult<EventView> {
    filtered_latest(store, &EventFilter::default())
}

fn filtered_latest(store: &SqliteStore<Circulars>, query: &EventFilter) -> TestResult<EventView> {
    store
        .latest_events(query)?
        .ok_or_else(|| "missing latest event view".into())
}

fn latest_visit(store: &SqliteStore<Circulars>) -> TestResult<Visit> {
    latest(store)?
        .visit
        .ok_or_else(|| "missing latest visit".into())
}

#[test]
fn archive_search_and_decisions_exclude_later_editions_wrappers_and_conflicts() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut original = source(1, 1, EP, &format!("{POINT} {SUPPORT}"));
        original["createdOn"] = json!(at(1)?.timestamp_millis());
        let first = import(&mut store, 10, &original)?;
        let filter = EventFilter {
            from: Some(at(1)?),
            until: Some(at(1)?),
            name: "ZTFtest".into(),
            ..Default::default()
        };
        let read = |s: &SqliteStore<Circulars>, pin: &str, t| {
            s.events_on(pin, t, ReportClock::Archive, None, &filter)
        };
        let initial = read(&store, &first, at(2)?)?;
        assert_eq!(initial.event_index.visible, [0]);
        assert_eq!(initial.assessed.assessment.decisions[0].at, at(1)?);
        let mut expected = serde_json::to_value(initial)?;
        original["eventId"] = json!("later group");
        original["other"] = json!("wrapper");
        import(&mut store, 11, &original)?;
        let mut later = source(
            1,
            1,
            GRB,
            "GRB 260321B: SVOM/VT RA 25 deg, Dec 42 deg (J2000).",
        );
        later["createdOn"] = json!(at(1)?.timestamp_millis());
        later["editedOn"] = json!(at(3)?.timestamp_millis());
        let last = import(&mut store, 12, &later)?;
        expected["revision"] = json!(last);
        let conflict = read(&store, &last, at(3)?)?;
        assert!(
            conflict
                .assessed
                .view
                .cases
                .reports
                .iter()
                .all(|r| r.has_alternatives)
        );
        let inputs = store.read(&last, at(12)?)?;
        for input in &inputs[1..] {
            std::fs::remove_file(dir.join("blobs").join(&input.sha256))?;
        }
        assert_eq!(
            serde_json::to_value(read(&store, &last, at(2)?)?)?,
            expected
        );
        let db = rusqlite::Connection::open(dir.join("evidence.sqlite3"))?;
        db.execute(
            "DELETE FROM members WHERE revision=? AND operation=?",
            [&last, &inputs[0].operation],
        )?;
        assert!(matches!(
            read(&store, &last, at(2)?),
            Err(StoreError::Unavailable)
        ));
        Ok(())
    })
}

#[test]
fn filters_intersect_on_scoped_names_and_direct_sources_after_assessment() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut a = source(
            1,
            1,
            EP,
            &format!("{POINT} {SUPPORT} ZTFother is not a candidate."),
        );
        a["eventId"] = json!("shared-group");
        import(&mut store, 1, &a)?;
        let mut b = source(
            2,
            1,
            GRB,
            "GRB 260321B: SVOM/VT RA 22 deg, Dec 1 deg. ZTFtest is a candidate.",
        );
        b["eventId"] = json!("shared-group");
        import(&mut store, 2, &b)?;
        import(
            &mut store,
            3,
            &source(
                3,
                1,
                EP,
                "EP260321a: WXT trigger 01:00:00 UTC. EP260321a: WXT RA 2 deg, Dec 3 deg (J2000), radius 30 arcsec.",
            ),
        )?;
        import(
            &mut store,
            4,
            &source(4, 1, EP, "FXT RA 177 deg, Dec -1 deg (J2000)."),
        )?;
        let all = latest(&store)?;
        let index = &all.event_index;
        assert_eq!(index.visible, [0, 1]);
        assert_eq!(index.mapped, 1);
        assert!(
            index.rows[0]
                .unmapped
                .is_some_and(|reason| reason.contains("J2000"))
        );
        let ep = &index.rows[1];
        assert_eq!(ep.reports.iter().copied().collect::<Vec<_>>(), [0, 2]);
        assert_eq!(ep.measurements.len(), 3);
        assert_eq!(ep.positions.len(), 2);
        for (i, anchor) in ep.positions.iter().enumerate() {
            let claim = &all.assessed.view.cases.reports[anchor.report].claims[anchor.claim];
            let Detail::Position { ra_deg, frame, .. } = claim.detail else {
                panic!()
            };
            assert_eq!(ra_deg, [1., 2.][i]);
            assert_eq!(frame, Some("J2000"));
        }
        for (query, expected) in [
            (json!({"name":"ZTFtest"}), vec![0, 1]),
            (
                json!({"name":"GRB 260321B","from":at(2)?,"until":at(2)?,
                "instrument":"SVOM/VT","status":"supported"}),
                vec![0],
            ),
            (json!({"name":"GRB260321B","until":at(1)?}), vec![]),
            (json!({"name":"GRB260321b"}), vec![]),
            (json!({"name":"shared-group"}), vec![]),
            (json!({"name":"ZTFtest","status":"disputed"}), vec![]),
            (json!({"name":"ZTFother","status":"disputed"}), vec![1]),
            (
                json!({"instrument":"Einstein Probe/FXT","status":"current"}),
                vec![1],
            ),
        ] {
            let filtered = filtered_latest(&store, &serde_json::from_value(query)?)?;
            assert_eq!(filtered.event_index.visible, expected);
            assert_eq!(filtered.assessed.assessment, all.assessed.assessment);
            assert_eq!(
                filtered.visit.ok_or("missing visit")?.changes,
                all.visit
                    .as_ref()
                    .ok_or("missing unfiltered visit")?
                    .changes
            );
        }
        let query = EventFilter {
            instrument: Some("Einstein Probe/WXT".into()),
            ..Default::default()
        };
        let filtered = filtered_latest(&store, &query)?;
        assert_eq!(filtered.event_index.rows[1].positions, ep.positions[1..]);
        for bad in [
            json!({"from":at(2)?,"until":at(1)?}),
            json!({"name":"a".repeat(129)}),
            json!({"instrument":"x\n"}),
        ] {
            assert!(matches!(
                store.latest_events(&serde_json::from_value(bad)?),
                Err(StoreError::InvalidRecord)
            ));
        }
        Ok(())
    })
}

#[test]
fn review_ignores_receipt_and_index_changes_but_tracks_exact_editions_and_support() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let original = source(1, 1, EP, SUPPORT);
        let first = import(&mut store, 3, &original)?;
        store.acknowledge_events(&first)?;
        let mut wrapped = original;
        wrapped["eventId"] = json!("new-group-hint");
        import(&mut store, 1, &wrapped)?;
        import(&mut store, 4, &wrapped)?;
        import(&mut store, 0, &source(9, 1, GRB, "Comparison only."))?;
        assert!(latest_visit(&store)?.changes.is_empty());

        let second = import(&mut store, 5, &source(1, 2, EP, SUPPORT))?;
        let changed = latest_visit(&store)?;
        assert_eq!(changed.previous_revision.as_ref(), Some(&first));
        assert_eq!(changed.changes.len(), 1);
        assert_eq!(changed.changes[0].kind, Kind::Changed);
        store.acknowledge_events(&second)?;
        let both = import(&mut store, 6, &source(2, 1, EP, SUPPORT))?;
        store.acknowledge_events(&both)?;
        let partial = import(
            &mut store,
            7,
            &source(
                3,
                1,
                EP,
                "We withdraw the candidacy of ZTFtest in GCN 1 version 2.",
            ),
        )?;
        let review = latest_visit(&store)?;
        assert_eq!(review.changes[0].kind, Kind::Changed);
        assert!(review.changes[0].withdrawn.is_empty());
        store.acknowledge_events(&partial)?;
        import(
            &mut store,
            8,
            &source(
                4,
                1,
                EP,
                "We withdraw the candidacy of ZTFtest in GCN 2 version 1.",
            ),
        )?;
        let last = import(&mut store, 9, &source(5, 1, GRB, SUPPORT))?;
        let only_new = EventFilter {
            name: GRB.into(),
            ..Default::default()
        };
        let filtered = filtered_latest(&store, &only_new)?;
        assert_eq!(filtered.event_index.visible.len(), 1);
        let changes = filtered.visit.ok_or("missing visit")?.changes;
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].kind, Kind::New);
        assert_eq!(changes[1].kind, Kind::Withdrawn);
        assert_eq!(changes[1].withdrawn[0].event, EP);
        assert_eq!(changes[1].withdrawn[0].object, "ZTFtest");
        assert_eq!(
            store.acknowledge_events(&both),
            Err(StoreError::UnknownRevision)
        );
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        let reopened = latest_visit(&store)?;
        assert_eq!(reopened.previous_revision.as_ref(), Some(&partial));
        assert_eq!(reopened.changes, changes);
        store.acknowledge_events(&last)?;
        assert!(latest_visit(&store)?.changes.is_empty());
        import(
            &mut store,
            10,
            &source(4, 2, EP, "The withdrawal was in error."),
        )?;
        assert_eq!(latest_visit(&store)?.changes[0].kind, Kind::Changed);
        Ok(())
    })
}

#[test]
fn newly_withdrawn_pairs_survive_an_entire_proposal_cycle_between_visits() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let first = import(&mut store, 1, &source(1, 1, EP, POINT))?;
        store.acknowledge_events(&first)?;
        import(&mut store, 2, &source(2, 1, EP, SUPPORT))?;
        let last = import(
            &mut store,
            3,
            &source(
                3,
                1,
                EP,
                "We withdraw the candidacy of ZTFtest in GCN 2 version 1.",
            ),
        )?;
        let changes = latest_visit(&store)?.changes;
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].kind, Kind::Withdrawn);
        assert_eq!(changes[0].withdrawn.len(), 1);
        assert_eq!(changes[0].withdrawn[0].event, EP);
        assert_eq!(changes[0].withdrawn[0].object, "ZTFtest");
        store.acknowledge_events(&last)?;
        let reviewed = import(
            &mut store,
            4,
            &source(1, 2, EP, &POINT.replace("RA 1", "RA 5")),
        )?;
        let later = latest_visit(&store)?.changes;
        assert_eq!(later[0].kind, Kind::Changed);
        assert!(later[0].withdrawn.is_empty());
        store.acknowledge_events(&reviewed)?;
        // Received before the withdrawal, the correction prevents the old
        // action from ever becoming effective in the new chronology.
        import(
            &mut store,
            1,
            &source(3, 2, "Correction", "Unrelated text."),
        )?;
        let restored = latest(&store)?;
        let assessment = &restored.assessed.assessment;
        assert_eq!(
            assessment.decisions[assessment.current[0]].state,
            State::Supported
        );
        let changes = restored.visit.ok_or("missing visit")?.changes;
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].kind, Kind::Changed);
        assert_eq!(changes[0].replacements.len(), 1);
        let replacement = changes[0]
            .replacements
            .first()
            .ok_or("missing replacement")?;
        let cause = restored
            .assessed
            .view
            .cases
            .reports
            .get(*replacement)
            .ok_or("unknown replacement report")?;
        assert_eq!(cause.number, "3");
        assert_eq!(cause.version.as_deref(), Some("2"));
        Ok(())
    })
}

#[test]
fn a_replacement_dropping_the_only_position_explains_the_loss_without_becoming_a_position()
-> TestResult {
    for (body, rival) in [
        (POINT, false),
        ("EP260321a: WXT trigger 01:00:00 UTC.", false),
        (POINT, true),
    ] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let pin = import(&mut store, 1, &source(1, 1, EP, body))?;
            store.acknowledge_events(&pin)?;
            import(&mut store, 2, &source(1, 2, "Correction", "No location."))?;
            if rival {
                import(&mut store, 3, &source(1, 2, "Correction", "No details."))?;
            }
            let view = latest(&store)?;
            assert_eq!(view.event_index.mapped, 0);
            assert!(view.event_index.rows[0].measurements.is_empty());
            assert!(view.event_index.rows[0].decisions.is_empty());
            let changes = view.visit.ok_or("missing visit")?.changes;
            assert_eq!(changes[0].kind, Kind::Withdrawn);
            assert_eq!(
                serde_json::to_value(&changes[0])?["replacements"],
                if rival { json!([1, 2]) } else { json!([1]) }
            );
            if rival {
                assert_eq!(
                    serde_json::to_value(&view.assessed.view.reconciliation.versions[1..])?,
                    json!(["conflict", "conflict"])
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn historical_events_keep_direct_positions_at_closure_and_link_across_split_and_merge() -> TestResult
{
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        import(&mut store, 1, &source(1, 1, EP, POINT))?;
        let pair = import(&mut store, 2, &source(2, 1, GRB, SUPPORT))?;
        store.acknowledge_events(&pair)?;
        let discussion = |version, mode| {
            source(
                3,
                version,
                &format!("{EP} and {GRB} are {mode}"),
                &format!("References for {EP} and {GRB}: GCNs 1, 2."),
            )
        };
        let merged = import(&mut store, 3, &discussion(1, "paired"))?;
        let changes = latest_visit(&store)?.changes;
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].kind, Kind::Changed);
        assert_eq!(changes[0].previous_ids.len(), 2);
        store.acknowledge_events(&merged)?;
        import(&mut store, 4, &discussion(2, "separate"))?;
        let split = latest_visit(&store)?.changes;
        assert_eq!(split.len(), 2);
        for child in &split {
            assert_eq!(child.kind, Kind::Changed);
            assert_eq!(
                child.previous_ids,
                [changes[0]
                    .current_id
                    .as_deref()
                    .ok_or("missing merged event ID")?]
            );
        }
        let historical = serde_json::from_value(json!({"name":EP,"status":"historical"}))?;
        let before = filtered_latest(&store, &historical)?;
        fn past(view: &EventView) -> Vec<&[Anchor]> {
            view.event_index
                .visible
                .iter()
                .map(|&i| view.event_index.rows[i].positions.as_slice())
                .collect()
        }
        assert_eq!(past(&before).len(), 2);
        let later = import(
            &mut store,
            5,
            &source(1, 2, EP, &POINT.replace("(J2000)", "")),
        )?;
        let after = filtered_latest(&store, &historical)?;
        assert_eq!(past(&before), past(&after));
        assert_eq!(after.event_index.mapped, 2);
        let today = serde_json::from_value(json!({"name":EP,"status":"current"}))?;
        let current = store.events_at(&later, at(5)?, None, &today)?;
        assert_eq!(current.event_index.visible.len(), 1);
        assert_eq!(current.event_index.mapped, 0);
        let old = store.events_at(&merged, at(3)?, None, &today)?;
        assert_eq!(old.event_index.mapped, 1);
        import(&mut store, 6, &source(1, 2, EP, POINT))?;
        let disputed = filtered_latest(&store, &today)?;
        assert_eq!(disputed.event_index.mapped, 0);
        let uncontested = import(&mut store, 7, &source(1, 3, EP, POINT))?;
        let active = store.events_at(&uncontested, at(7)?, None, &today)?;
        let ep = &active.event_index.rows[active.event_index.visible[0]];
        assert_eq!(ep.positions.len(), 1);
        assert_eq!(ep.positions[0].report, 6);
        assert_eq!(past(&before), past(&filtered_latest(&store, &historical)?));
        Ok(())
    })
}

#[test]
fn a_reversed_merge_is_a_lineage_change_even_with_unchanged_endpoint_measurements() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        import(&mut store, 1, &source(1, 1, EP, POINT))?;
        let before = import(&mut store, 2, &source(2, 1, GRB, SUPPORT))?;
        store.acknowledge_events(&before)?;
        import(
            &mut store,
            3,
            &source(
                3,
                1,
                &format!("{EP} and {GRB} are paired"),
                &format!("References for {EP} and {GRB}: GCNs 1, 2."),
            ),
        )?;
        import(&mut store, 4, &source(3, 2, "Correction", "No pairing."))?;
        let changes = latest_visit(&store)?.changes;
        assert_eq!(changes.len(), 2);
        assert!(
            changes
                .iter()
                .all(|c| c.kind == Kind::Changed && c.previous_ids.len() == 1)
        );
        Ok(())
    })
}

#[test]
fn a_backdated_replacement_can_remove_the_only_origin_without_losing_the_previous_link()
-> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let pin = import(
            &mut store,
            4,
            &source(
                1,
                1,
                EP,
                &format!("{POINT} {SUPPORT} ZTFother is not a candidate."),
            ),
        )?;
        let earlier = latest(&store)?;
        store.acknowledge_events(&pin)?;
        import(&mut store, 3, &source(1, 2, EP, "No location."))?;
        let now = latest(&store)?;
        assert!(now.event_index.visible.is_empty());
        let changes = now.visit.ok_or("missing visit")?.changes;
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].kind, Kind::Withdrawn);
        assert!(changes[0].current_id.is_none());
        assert_eq!(changes[0].withdrawn.len(), 1);
        assert_eq!(changes[0].withdrawn[0].event, EP);
        assert_eq!(changes[0].withdrawn[0].object, "ZTFtest");
        assert_eq!(
            serde_json::to_value(&changes[0])?["replacements"],
            json!([0])
        );
        assert_eq!(
            changes[0].previous_ids,
            [earlier.assessed.assessment.events[0].id.as_str()]
        );
        Ok(())
    })
}

#[test]
fn incomplete_assessment_never_becomes_an_empty_review_or_a_new_baseline() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let first = import(&mut store, 1, &source(1, 1, EP, POINT))?;
        store.acknowledge_events(&first)?;
        // Competing editions on the same pairs exhaust the bounded decision
        // history while the immutable source reports still fit.
        let body: String = (0..180)
            .map(|i| format!("ZTF{i} is a candidate. "))
            .collect();
        for i in 2..17 {
            let bytes = serde_json::to_vec(&source(
                2,
                1,
                EP,
                &format!("{body} ZTFextra{i} is a candidate."),
            ))?;
            store.capture(
                &format!("edition-{i}"),
                &Delivery {
                    received_at: at(i)?,
                    request: Request::Circular("2".into()),
                    bytes: &bytes,
                },
                Retention::Local,
            )?;
        }
        let last = store
            .resume()?
            .ok_or("missing revision after competing editions")?;
        let view = latest(&store)?;
        assert!(view.event_index.limited);
        assert!(view.visit.is_none());
        assert_eq!(
            store.acknowledge_events(&last),
            Err(StoreError::EvaluationTooLarge)
        );
        assert_eq!(
            store
                .events_at(&first, at(1)?, None, &EventFilter::default())?
                .event_index
                .mapped,
            1
        );
        Ok(())
    })
}

#[test]
fn both_publications_require_all_receipts_even_when_their_cutoff_is_unchanged() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let old = import(&mut store, 1, &source(1, 1, EP, POINT))?;
        import(&mut store, 2, &source(1, 1, EP, POINT))?;
        let baseline = import(&mut store, 3, &source(2, 1, GRB, SUPPORT))?;
        store.acknowledge_events(&baseline)?;
        import(&mut store, 4, &source(3, 1, EP, SUPPORT))?;
        import(&mut store, 5, &source(3, 1, EP, SUPPORT))?;
        let current = import(&mut store, 6, &source(4, 1, GRB, "Comparison only."))?;
        let db = rusqlite::Connection::open(dir.join("evidence.sqlite3"))?;
        let ids = store.read(&current, at(6)?)?;
        let query = EventFilter::default();
        for (revision, index) in [(&baseline, 0), (&baseline, 1), (&current, 3), (&current, 4)] {
            let member = [revision, &ids[index].operation];
            let before = at(index as u32)?;
            let early = serde_json::to_value(store.events_at(revision, before, None, &query)?)?;
            assert_eq!(
                db.execute(
                    "DELETE FROM members WHERE revision=? AND operation=?",
                    member
                )?,
                1
            );
            assert!(matches!(
                store.latest_events(&query),
                Err(StoreError::Unavailable)
            ));
            assert_eq!(
                serde_json::to_value(store.events_at(revision, before, None, &query)?)?,
                early
            );
            for time in [ids[index].received_at, at(6)?] {
                assert!(matches!(
                    store.events_at(revision, time, None, &query),
                    Err(StoreError::Unavailable)
                ));
            }
            assert_eq!(
                store.acknowledge_events(&current),
                Err(StoreError::Unavailable)
            );
            assert_eq!(
                store
                    .events_at(&old, at(1)?, None, &query)?
                    .event_index
                    .mapped,
                1
            );
            db.execute("INSERT INTO members VALUES(?, ?)", member)?;
            assert_eq!(
                latest_visit(&store)?.previous_revision.as_ref(),
                Some(&baseline)
            );
        }
        for revision in [&baseline, &current] {
            let run: String = db.query_row(
                "SELECT evaluation FROM revisions WHERE handle=?",
                [revision],
                |r| r.get(0),
            )?;
            db.execute(
                "UPDATE revisions SET evaluation='{}' WHERE handle=?",
                [revision],
            )?;
            assert!(matches!(
                store.latest_events(&query),
                Err(StoreError::Unavailable)
            ));
            assert_eq!(
                store.acknowledge_events(&current),
                Err(StoreError::Unavailable)
            );
            db.execute(
                "UPDATE revisions SET evaluation=? WHERE handle=?",
                [&run, revision],
            )?;
        }
        Ok(())
    })
}

#[test]
fn a_concurrent_publication_or_damaged_evidence_cannot_move_the_local_visit() -> TestResult {
    with_scratch(|dir| {
        let mut reader = SqliteStore::open(dir, Circulars)?;
        let first = import(&mut reader, 1, &source(1, 1, EP, POINT))?;
        reader.acknowledge_events(&first)?;
        let shown = import(
            &mut reader,
            2,
            &source(1, 2, EP, &POINT.replace("RA 1", "RA 3")),
        )?;
        let mut writer = SqliteStore::open(dir, Circulars)?;
        let last = import(&mut writer, 3, &source(2, 1, GRB, SUPPORT))?;
        for id in [&shown, &"f".repeat(32)] {
            assert_eq!(
                reader.acknowledge_events(id),
                Err(StoreError::UnknownRevision)
            );
        }
        let review = latest(&reader)?;
        assert_eq!(review.visit.ok_or("missing visit")?.changes.len(), 2);
        let damaged = dir.join("blobs").join(
            &review.assessed.view.cases.reports[2]
                .receipt()
                .ok_or("missing receipt")?
                .sha256,
        );
        let bytes = std::fs::read(&damaged)?;
        std::fs::write(&damaged, "broken")?;
        assert_eq!(
            reader
                .events_at(&last, at(1)?, None, &EventFilter::default())?
                .event_index
                .mapped,
            1
        );
        assert_eq!(
            reader.acknowledge_events(&last),
            Err(StoreError::Unavailable)
        );
        assert!(
            reader
                .events_at(&first, at(1)?, None, &EventFilter::default())
                .is_ok()
        );
        std::fs::write(&damaged, bytes)?;
        assert_eq!(
            latest_visit(&reader)?.previous_revision.as_ref(),
            Some(&first)
        );
        Ok(())
    })
}
