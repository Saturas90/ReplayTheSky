use replay_evidence::adapters::{circulars::Circulars, sqlite::SqliteStore};
use replay_evidence::core::{UtcTime, assessment::State::*};
use serde_json::{Value, json};
#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};

fn at(second: u32) -> Result<UtcTime, chrono::ParseError> {
    format!("2026-03-22T09:00:{second:02}Z").parse()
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

const EVENT: &str = "EP260321a";
const POSITIVE: &str = "ZTFtest is a candidate.";

#[test]
fn a_withdrawal_removes_only_its_exact_support_and_the_pinned_history_survives() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let first = import(&mut store, 1, &source(1, 1, EVENT, POSITIVE))?;
        import(&mut store, 2, &source(2, 1, EVENT, POSITIVE))?;
        import(
            &mut store,
            3,
            &source(
                3,
                1,
                EVENT,
                "We withdraw the candidacy of ZTFtest in GCN 1 version 1.",
            ),
        )?;
        let last = import(
            &mut store,
            4,
            &source(
                4,
                1,
                EVENT,
                "We withdraw the candidacy of ZTFtest in GCN 2 version 1.",
            ),
        )?;
        let view = store.assessed_cases(&last, at(4)?, None)?;
        let changes = &view.assessment.decisions;
        assert_eq!(changes.len(), 4);
        assert_eq!(changes[1].support.len(), 2);
        assert_eq!(changes[2].support.len(), 1);
        assert_eq!(changes[2].support[0].report, 1);
        assert_eq!(changes[2].withdrawals.len(), 1);
        assert_eq!(serde_json::to_value(changes[2].state)?, "supported");
        assert_eq!(serde_json::to_value(changes[3].state)?, "withdrawn");
        assert_eq!(changes[3].at, at(4)?);
        assert_eq!(changes[3].withdrawals.len(), 2);
        let reversal = import(
            &mut store,
            5,
            &source(4, 2, EVENT, "The withdrawal was in error."),
        )?;
        let after = store.assessed_cases(&reversal, at(5)?, None)?.assessment;
        assert!(after.decisions.starts_with(changes));
        assert_eq!(after.decisions[4].state, Supported);
        assert_eq!(after.decisions[4].support[0].report, 1);
        assert_eq!(
            after.decisions[4]
                .replacements
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [4]
        );
        assert_eq!(
            store.assessed_cases(&first, at(1)?, None)?.assessment,
            store.assessed_cases(&last, at(1)?, None)?.assessment
        );
        Ok(())
    })
}

const NEIGHBOUR: &str = "GRB 260321B";

fn discussion(id: u32, edition: u32, a: &str, b: &str, relation: &str) -> Value {
    source(
        id,
        edition,
        &format!("{a} and {b} are {relation}"),
        &format!("References for {a} and {b}: GCNs 1, 2."),
    )
}

#[test]
fn direct_discussion_changes_append_ids_and_effective_links_without_moving_old_claims() -> TestResult
{
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        import(&mut store, 1, &source(1, 1, EVENT, POSITIVE))?;
        import(&mut store, 1, &source(2, 1, NEIGHBOUR, POSITIVE))?;
        let grouped = import(&mut store, 2, &discussion(3, 1, EVENT, NEIGHBOUR, "paired"))?;
        import(
            &mut store,
            3,
            &discussion(3, 2, EVENT, NEIGHBOUR, "separate"),
        )?;
        let last = import(&mut store, 4, &discussion(3, 3, EVENT, NEIGHBOUR, "paired"))?;
        let view = store.assessed_cases(&last, at(4)?, None)?.assessment;
        let events = &view.events;
        assert_eq!(events.len(), 6);
        assert_eq!(events[0].successors, [events[2].id.as_str()]);
        assert_eq!(events[1].successors, [events[2].id.as_str()]);
        assert_eq!(events[2].predecessors.len(), 2);
        assert_eq!(events[2].members, [EVENT, "GRB260321B"]);
        assert_eq!(events[2].opened_by, [2]);
        assert_eq!(events[2].closed_at, Some(at(3)?));
        assert_eq!(events[2].closed_by, [3]);
        assert_eq!(
            events[2].successors,
            [events[3].id.as_str(), events[4].id.as_str()]
        );
        assert_eq!(events[3].successors, [events[5].id.as_str()]);
        assert_eq!(events[4].successors, [events[5].id.as_str()]);
        assert_ne!(events[2].id, events[5].id);
        assert_eq!(events[5].opened_by, [4]);
        assert_eq!(view.current.len(), 2);
        assert!(view.decisions.iter().all(|d| d.support.len() == 1));
        assert_eq!(
            view.decisions
                .iter()
                .filter(|d| d.case_id == events[2].id)
                .count(),
            2
        );
        let earlier = store.assessed_cases(&grouped, at(2)?, None)?.assessment;
        assert_eq!(
            earlier,
            store.assessed_cases(&last, at(2)?, None)?.assessment
        );
        assert!(earlier.events[2].successors.is_empty());
        assert_eq!(earlier.events[2].closed_at, None);
        Ok(())
    })
}

#[test]
fn ties_overlap_and_scoped_denials_are_independent_of_simultaneous_receipt_order() -> TestResult {
    let inputs = [
        source(
            1,
            1,
            EVENT,
            "ZTFtwo is a candidate. ZTFone is a candidate. ZTFbad is not a candidate.",
        ),
        source(2, 1, NEIGHBOUR, "ZTFone is a candidate."),
        discussion(3, 1, EVENT, NEIGHBOUR, "paired"),
        discussion(4, 1, NEIGHBOUR, "EP260322c", "paired"),
        source(
            5,
            1,
            "Comparison with EP260321a",
            "ZTFother is a candidate.",
        ),
        source(
            6,
            1,
            EVENT,
            "We withdraw the candidacy of ZTFtwo in GCN 1 version 2.",
        ),
        source(7, 1, EVENT, "Quote: ZTFone is not a candidate."),
    ];
    let mut later = inputs[0].clone();
    later["eventId"] = json!("future-alias");
    let mut baseline = None;
    for reverse in [false, true] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            let mut rev = String::new();
            for i in 0..inputs.len() {
                let k = if reverse { inputs.len() - 1 - i } else { i };
                rev = import(&mut store, 2, &inputs[k])?;
            }
            import(&mut store, 2, &inputs[0])?;
            let last = import(&mut store, 3, &later)?;
            let first = store.assessed_cases(&rev, at(2)?, None)?.assessment;
            let actual = store.assessed_cases(&last, at(2)?, None)?.assessment;
            assert_eq!(first, actual);
            assert_eq!(actual.withheld_discussions.len(), 2);
            assert!(actual.events.iter().all(|e| e.members.len() == 1));
            let ranked = actual
                .current
                .iter()
                .map(|&i| {
                    let d = &actual.decisions[i];
                    (d.event.as_str(), d.object.as_str(), d.state)
                })
                .collect::<Vec<_>>();
            assert_eq!(
                ranked,
                [
                    (EVENT, "ZTFone", Supported),
                    (EVENT, "ZTFtwo", Supported),
                    ("GRB260321B", "ZTFone", Supported),
                    (EVENT, "ZTFbad", Disputed)
                ]
            );
            if let Some(expected) = &baseline {
                assert_eq!(expected, &actual);
            }
            baseline = Some(actual);
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn conflicting_or_unordered_editions_contest_the_pair_until_a_unique_correction() -> TestResult {
    for version in [Some(2), None] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            for text in [POSITIVE, "ZTFtest is not a candidate."] {
                let mut claim = source(7, 2, EVENT, text);
                claim["version"] = version.into();
                import(&mut store, 1, &claim)?;
            }
            import(&mut store, 2, &source(8, 1, EVENT, POSITIVE))?;
            let revision = import(&mut store, 3, &source(7, 3, EVENT, POSITIVE))?;
            let view = store.assessed_cases(&revision, at(3)?, None)?.assessment;
            let changes = &view.decisions;
            assert_eq!(changes[0].state, Disputed);
            assert_eq!(
                changes[0].conflicts.iter().copied().collect::<Vec<_>>(),
                [0, 1]
            );
            assert_eq!(changes[1].at, at(2)?);
            assert_eq!(changes[1].support.len(), 1);
            assert_eq!(changes[1].state, Disputed);
            assert_eq!(
                changes[2].state,
                if version.is_none() {
                    Disputed
                } else {
                    Supported
                }
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn a_newer_conflict_on_another_target_does_not_restore_an_old_pair() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        import(&mut store, 1, &source(1, 1, EVENT, POSITIVE))?;
        import(
            &mut store,
            2,
            &source(1, 2, EVENT, "ZTFother is a candidate."),
        )?;
        let revision = import(
            &mut store,
            3,
            &source(1, 2, EVENT, "ZTFother is not a candidate."),
        )?;
        let view = store.assessed_cases(&revision, at(3)?, None)?.assessment;
        let current = view
            .current
            .iter()
            .map(|&i| &view.decisions[i])
            .collect::<Vec<_>>();
        assert_eq!(
            (current[0].object.as_str(), current[0].state),
            ("ZTFother", Disputed)
        );
        assert_eq!(
            (current[1].object.as_str(), current[1].state),
            ("ZTFtest", Withdrawn)
        );
        assert!(current[1].conflicts.is_empty());
        Ok(())
    })
}

#[test]
fn superseding_a_discussion_with_unrelated_text_still_cites_what_split_the_pair() -> TestResult {
    for (version, expected) in [(1, vec![0, 1]), (2, vec![1])] {
        with_scratch(|dir| {
            let mut store = SqliteStore::open(dir, Circulars)?;
            import(&mut store, 1, &discussion(3, 1, EVENT, NEIGHBOUR, "paired"))?;
            let last = import(
                &mut store,
                2,
                &source(3, version, "Other", "No further information."),
            )?;
            let view = store.assessed_cases(&last, at(2)?, None)?.assessment;
            assert_eq!(view.events[0].closed_by, expected);
            assert_eq!(view.events[0].successors.len(), 2);
            assert!(view.events[1..].iter().all(|e| e.opened_by == expected));
            Ok(())
        })?;
    }
    Ok(())
}
