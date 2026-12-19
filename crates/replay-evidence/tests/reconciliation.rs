use replay_evidence::adapters::{
    circulars::{
        Circulars,
        case_b::{Selection::*, replay},
    },
    sqlite::SqliteStore,
};
use replay_evidence::app::{Repository, Status};
use replay_evidence::core::{UtcTime, reconciliation::Status::*, reports::Detail};
use serde_json::{Value, json};
#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};

fn at(time: &str) -> Result<UtcTime, chrono::ParseError> {
    format!("2026-12-16T{time}Z").parse()
}

#[test]
fn earlier_edition_received_last_cannot_displace_the_current_text() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut revision = String::new();
        for (time, version, trigger) in [
            ("13:20:00", "10", "10:00:00"),
            ("13:25:00", "9", "09:00:00"),
            ("13:30:00", "10", "10:00:00"),
        ] {
            let body = json!({"circularId":1, "version":version, "format":"text/plain",
            "body":format!("EP260101a: WXT trigger {trigger} UTC.")});
            revision = import(&mut store, time, body)?;
        }
        let result = store.reconciled_cases(&revision, at("13:31:00")?)?;
        assert_eq!(result.reconciliation.versions, [Current, Earlier]);
        assert_eq!(result.cases.trigger_discrepancies.len(), 1);
        assert!(result.current_trigger_discrepancies.is_empty());
        Ok(())
    })
}

#[test]
fn public_gap_requires_its_own_clock_and_equal_text_keeps_its_real_anchor() -> TestResult {
    let midday = at("12:30:00")?;
    let hidden = replay(V2Only, midday)?;
    assert!(hidden.reports.is_empty() && hidden.missing_text.is_none());
    assert!(!serde_json::to_string(&hidden)?.contains("46458"));
    let gap = replay(V2AndPublication, midday)?;
    assert!(gap.reports.is_empty());
    assert_eq!(gap.missing_text.map(|notice| notice.number), Some("46458"));
    assert!(
        replay(V2AndPublication, at("12:09:04.399")?)?
            .missing_text
            .is_none()
    );

    let before = replay(Supplemented, at("13:08:16.223")?)?;
    let original = before
        .reports
        .last()
        .ok_or("missing pre-edit report")?
        .source;
    assert_eq!((original.number, original.version), ("46458", Some("1")));
    assert_eq!(
        original.original,
        Some("https://gcn.nasa.gov/circulars/46458/1")
    );
    assert_eq!(
        original.version_evidence,
        Some("https://gcn.nasa.gov/circulars/46458/1.json")
    );
    assert!(
        before
            .reports
            .iter()
            .all(|r| r.synthetic_receipts.is_empty())
    );
    let edit = at("13:08:16.224")?;
    let changed = replay(Supplemented, edit)?;
    let revised = changed
        .reports
        .last()
        .ok_or("missing revised report")?
        .source;
    assert_eq!(revised.version, Some("2"));
    assert_eq!(
        revised.version_evidence,
        Some("https://gcn.nasa.gov/circulars/46458.json")
    );
    assert_eq!(
        (original.subject, original.body),
        (revised.subject, revised.body)
    );
    assert_eq!(&changed.reconciliation.versions[2..], &[Earlier, Current]);
    let still_partial = replay(V2AndPublication, edit)?;
    assert!(still_partial.missing_text.is_none());
    assert_eq!(still_partial.reports.len(), 1);
    assert_eq!(still_partial.reports[0].source.version, Some("2"));
    Ok(())
}

#[test]
fn synthetic_received_prefix_keeps_both_editions_and_retry_without_duplicate_work() -> TestResult {
    assert!(
        replay(SyntheticReceipts, at("13:15:00")?)?
            .reports
            .is_empty()
    );
    let first = replay(SyntheticReceipts, at("13:21:00")?)?;
    assert_eq!(first.reports.len(), 1);
    assert_eq!(first.reports[0].source.version, Some("2"));
    assert_eq!(first.reports[0].synthetic_receipts, [at("13:20:00")?]);
    let full = replay(SyntheticReceipts, at("13:31:00")?)?;
    assert_eq!(
        full.reports[0].synthetic_receipts,
        [at("13:20:00")?, at("13:30:00")?]
    );
    assert_eq!(full.reports[1].source.version, Some("1"));
    assert_eq!(full.reports[1].available_by, at("13:25:00")?);
    assert_eq!(full.reconciliation.versions, [Current, Earlier]);
    assert_eq!(first.reconciliation.work, full.reconciliation.work);
    Ok(())
}

#[test]
fn delayed_correction_and_reversal_append_work_and_preserve_the_old_support() -> TestResult {
    let first = replay(SyntheticAmendment, at("13:59:59.999")?)?.reconciliation;
    let changed = replay(SyntheticAmendment, at("14:00:00")?)?.reconciliation;
    let restored = replay(SyntheticAmendment, at("15:00:00")?)?.reconciliation;
    assert_eq!(first.history.len(), 1);
    assert_eq!(first.history[0].state, "inside");
    assert_eq!(first.comparisons[0].second_contains_first, Some(true));
    assert!(changed.history.starts_with(&first.history));
    assert_eq!(changed.history[1].state, "withdrawn");
    assert_eq!(changed.history[1].at, at("14:00:00")?);
    assert_eq!(changed.history[1].evidence, first.comparisons[0]);
    assert_eq!(changed.comparisons[0].second_contains_first, Some(false));
    assert!(restored.history.starts_with(&changed.history));
    assert_eq!(
        restored.history.last().map(|change| change.state),
        Some("inside")
    );
    assert_eq!(restored.comparisons[0].second.report, 3);
    fn pending_work(
        v: &replay_evidence::core::reconciliation::Analysis,
    ) -> impl Iterator<Item = (UtcTime, &str)> {
        v.work
            .iter()
            .filter(|w| w.deferred.is_none())
            .map(|w| (w.at, w.centre_deg_decimal[0].as_str()))
    }
    assert_eq!(pending_work(&first).count(), 1);
    assert_eq!(pending_work(&changed).count(), 2);
    assert_eq!(
        pending_work(&restored).collect::<Vec<_>>(),
        [
            (at("12:06:00")?, "10.001"),
            (at("14:00:00")?, "11"),
            (at("15:00:00")?, "10.001"),
        ]
    );
    Ok(())
}

#[test]
fn distinct_observers_share_a_discussion_only_through_the_affirmative_report() -> TestResult {
    let early = replay(Supplemented, at("13:58:48.358")?)?;
    assert!(early.reconciliation.comparisons.is_empty());
    let at = "2026-12-18T10:25:28.435Z".parse()?;
    let view = replay(Supplemented, at)?;
    let instruments = |i: usize| {
        view.reports[i]
            .claims
            .iter()
            .filter(|r| r.kind == "instrument")
            .map(|r| r.target.as_deref())
            .collect::<Vec<_>>()
    };
    assert_eq!(instruments(0), [Some("SVOM/ECLAIRs"), Some("SVOM/MXT")]);
    assert_eq!(instruments(1), [Some("COLIBRÍ")]);
    let [bridge] = &*view.reconciliation.discussions else {
        panic!()
    };
    assert_eq!(
        early.reconciliation.discussions,
        view.reconciliation.discussions
    );
    assert_eq!(view.reports[bridge.report].source.number, "46462");
    assert_eq!(bridge.pairing.events, ["EP261216a", "GRB261216B"]);
    let [pair] = &*view.reconciliation.comparisons else {
        panic!()
    };
    assert_eq!(pair.discussion, Some(bridge.report));
    assert!((pair.separation_arcsec - 3.4630).abs() <= 0.01);
    assert_eq!(
        (
            pair.first_contains_second,
            pair.second_contains_first,
            pair.overlap
        ),
        (None, Some(true), None)
    );
    let vt = &view.reports[pair.first.report];
    assert_eq!((vt.source.number, vt.source.version), ("46458", Some("2")));
    assert_eq!(
        vt.claims[pair.first.claim].target.as_deref(),
        Some("SVOM/VT")
    );
    let fxt = &view.reports[pair.second.report];
    assert_eq!(fxt.source.number, "46479");
    assert!(matches!(
        fxt.claims[pair.second.claim].detail,
        Detail::Position {
            radius_arcsec: Some(10.0),
            confidence_percent: Some(90.0),
            ..
        }
    ));
    let control = replay(ComparisonOnly, at)?;
    assert!(control.reconciliation.discussions.is_empty());
    assert!(control.reconciliation.comparisons.is_empty());
    assert_eq!(control.reconciliation.work, view.reconciliation.work);
    Ok(())
}

fn import(
    store: &mut SqliteStore<Circulars>,
    time: &str,
    data: Value,
) -> Result<String, Box<dyn std::error::Error>> {
    let result = store.import_circular(at(time)?, &serde_json::to_vec(&data)?, None)?;
    // A rejected import can still return the previous published revision.
    assert_eq!(result.status, Status::Published, "import at {time}");
    Ok(result
        .revision
        .ok_or_else(|| format!("no published revision at {time}"))?)
}

#[test]
fn fallback_clocks_exact_tokens_and_conflicts_are_resolved_before_work() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut revision = String::new();
        for (number, version, edited, ra) in [
            (1, Some("9007199254740993"), None, 1),
            (1, Some("9007199254740992"), None, 2),
            (2, None, Some(100), 1),
            (2, None, Some(200), 2),
            (3, None, None, 1),
            (3, None, None, 2),
            (4, Some("01"), None, 1),
            (4, Some("1"), None, 2),
            (5, Some("9"), None, 1),
            (5, Some("9"), None, 2),
            (6, None, Some(100), 1),
            (6, None, Some(100), 2),
            (7, None, Some(100), 1),
            (7, Some("3"), None, 2),
        ] {
            revision = import(
                &mut store,
                "13:20:00",
                json!({
                    "circularId":number,"version": version,"editedOn":edited,"format":"text/plain",
                    "body":format!("FXT RA {ra} deg, Dec 0 deg (J2000), radius 1 arcsec.")
                }),
            )?;
        }
        let view = store.reconciled_cases(&revision, at("13:20:00")?)?;
        assert_eq!(view.reconciliation.work.len(), 2);
        for (report, state) in view.cases.reports.iter().zip(view.reconciliation.versions) {
            let expected = match report.number.as_str() {
                "1" if report.version.as_deref() == Some("9007199254740993") => Current,
                "2" if report
                    .edited_on
                    .ok_or("missing fallback edit clock")?
                    .timestamp_millis()
                    == 200 =>
                {
                    Current
                }
                "1" | "2" => Earlier,
                "5" | "6" => Conflict,
                _ => Unordered,
            };
            assert_eq!(state, expected, "{}", report.number);
        }
        Ok(())
    })
}

#[test]
fn pinned_imports_require_direct_scoped_context_and_preserve_earlier_support() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let point = |id, body| {
            json!({"circularId":id, "eventId":"shared", "version":"1",
        "format":"text/plain", "subject":"EP260101a", "body":body})
        };
        import(
            &mut store,
            "13:10:00",
            point(
                10,
                "EP260101a: FXT RA 1 deg, Dec 0 deg (J2000), radius 10 arcsec.",
            ),
        )?;
        import(
            &mut store,
            "13:10:00",
            point(11, "GRB 260101B: SVOM/VT RA 1 deg, Dec 0 deg (J2000)."),
        )?;
        import(
            &mut store,
            "13:10:00",
            point(12, "GRB 260101C: SVOM/MXT RA 1 deg, Dec 0 deg (J2000)."),
        )?;
        // A name in a different sentence or in the title cannot scope a position.
        import(
            &mut store,
            "13:10:00",
            point(13, "EP260101a. COLIBRÍ RA 1 deg, Dec 0 deg (J2000)."),
        )?;
        let subject = "EP260101a and GRB 260101B are paired";
        let context = "References for EP260101a and GRB 260101B: GCNs 10, 11.";
        let report = |id, version, subject, body| {
            json!({"circularId":id, "eventId":"other", "version":version,
        "format":"text/plain", "subject":subject, "body":body})
        };
        for (i, (title, body)) in [
            ("EP260101a and GRB 260101B", context),
            ("EP260101a and GRB 260101B are not paired", context),
            ("EP260101a versus GRB 260101B", context),
            (subject, "GCNs 10, 11."),
            (subject, "For comparison, GCNs 10, 11."),
            (
                subject,
                "References for EP260101a and GRB 260101A: GCNs 10, 11.",
            ),
            (subject, "References for EP260101a and GRB 260101B: GCN 26."),
        ]
        .into_iter()
        .enumerate()
        {
            import(&mut store, "13:11:00", report(20 + i, 1, title, body))?;
        }
        let linked = import(&mut store, "13:15:00", report(30, 1, subject, context))?;
        let chain = import(
            &mut store,
            "13:16:00",
            report(
                31,
                1,
                "GRB 260101B and GRB 260101C are paired",
                "References for GRB 260101B and GRB 260101C: GCNs 11, 12.",
            ),
        )?;
        let before = store.reconciled_cases(&chain, at("13:14:59")?)?;
        assert!(before.reconciliation.discussions.is_empty());
        assert!(before.reconciliation.comparisons.is_empty());
        let both = store.reconciled_cases(&chain, at("13:16:00")?)?;
        assert_eq!(both.reconciliation.discussions.len(), 2);
        assert_eq!(both.reconciliation.comparisons.len(), 2);
        for pair in &both.reconciliation.comparisons {
            assert!(
                [pair.first, pair.second]
                    .iter()
                    .any(|a| both.cases.reports[a.report].number == "11")
            );
        }
        let replacement = import(
            &mut store,
            "13:17:00",
            report(30, 2, subject, "For comparison, GCNs 10, 11."),
        )?;
        let current = store.reconciled_cases(&replacement, at("13:17:00")?)?;
        assert_eq!(current.reconciliation.discussions.len(), 1);
        let loss = current
            .reconciliation
            .history
            .last()
            .ok_or("missing withdrawal after replacement")?;
        assert_eq!((loss.at, loss.state), (at("13:17:00")?, "withdrawn"));
        let [historical] = &*current.reconciliation.historical_discussions else {
            panic!()
        };
        assert_eq!(historical.pairing.context.text, context);
        assert_eq!(Some(historical.report), loss.evidence.discussion);
        let original = store.reconciled_cases(&linked, at("13:17:00")?)?;
        assert_eq!(
            original.reconciliation.comparisons,
            std::slice::from_ref(&loss.evidence)
        );
        assert_eq!(
            original.reconciliation.discussions[0].pairing.context.text,
            context
        );
        assert_eq!(store.cases(&linked, at("13:17:00")?)?, original.cases);
        assert!(
            store
                .published_run(&linked)?
                .get("reconciliation")
                .is_none()
        );
        Ok(())
    })
}

#[test]
fn search_cap_uses_the_decimal_radius_and_keeps_unscoped_geometry_separate() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let version = import(
            &mut store,
            "13:00:00",
            json!({
                "circularId":"32","format":"text/plain","body":
                "EP260101a: FXT RA 0 deg, Dec 0 deg (J2000), radius 20.00000000000000001 arcsec. \
                 EP260101b: MXT RA 1 deg, Dec 0 deg (J2000), radius 0.25 arcmin. \
                 EP260101b: VT RA 1 deg, Dec 0 deg, radius 1 arcsec. \
                 FXT RA 2 deg, Dec 0 deg (J2000), radius 10 arcsec."
            }),
        )?;
        let view = store
            .reconciled_cases(&version, at("13:00:00")?)?
            .reconciliation;
        let [too_large, pending, unknown, unscoped] = &*view.work else {
            panic!()
        };
        assert!(
            too_large
                .deferred
                .is_some_and(|reason| reason.contains("exceeds"))
        );
        assert!(pending.deferred.is_none());
        assert_eq!(
            pending
                .radius_arcsec_decimal
                .as_deref()
                .map(str::parse::<f64>)
                .transpose()?,
            Some(15.0)
        );
        assert!(
            unknown
                .deferred
                .is_some_and(|reason| reason.contains("J2000"))
        );
        assert!(unscoped.deferred.is_some());
        assert!(view.comparisons.is_empty());
        Ok(())
    })
}

#[test]
fn oversized_join_retains_the_published_evidence_without_partial_decisions() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut version = String::new();
        for (number, instrument) in [(1, "FXT"), (2, "MXT")] {
            let clause = format!("EP260101a: {instrument} RA 1 deg, Dec 0 deg (J2000). ");
            version = import(
                &mut store,
                "13:00:00",
                json!({
                    "circularId":number,"format":"text/plain","body":clause.repeat(65)
                }),
            )?;
        }
        let view = store.reconciled_cases(&version, at("13:00:00")?)?;
        assert_eq!(view.cases.reports.len(), 2);
        assert!(view.reconciliation.comparison_limit_reached);
        assert!(
            view.reconciliation.comparisons.is_empty() && view.reconciliation.history.is_empty()
        );
        Ok(())
    })
}

#[test]
fn replacing_a_circle_does_not_transfer_support_between_two_measurements() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let points = "EP260101a: VT RA 9.998 deg, Dec 0 deg (J2000). EP260101a: VT RA 10.002 deg, Dec 0 deg (J2000).";
        import(
            &mut store,
            "12:01:00",
            json!({
                "circularId":1, "version":1, "format":"text/plain", "body":points
            }),
        )?;
        let circle = |version, ra| {
            json!({"circularId":2,"version":version,"format":"text/plain",
        "body":format!("EP260101a: FXT RA {ra} deg, Dec 0 deg (J2000), radius 10 arcsec.")})
        };
        import(&mut store, "12:02:00", circle(1, "10"))?;
        let revision = import(&mut store, "12:03:00", circle(2, "10.0025"))?;
        let view = store.reconciled_cases(&revision, at("12:03:00")?)?;
        let withdrawn: Vec<_> = view
            .reconciliation
            .history
            .iter()
            .filter(|change| change.state == "withdrawn")
            .map(|change| change.evidence.first)
            .collect();
        let lost = view
            .reconciliation
            .comparisons
            .iter()
            .find(|pair| pair.second_contains_first == Some(false))
            .ok_or("missing comparison outside the revised circle")?;
        assert_eq!(withdrawn, [lost.first]);
        assert!(
            view.cases.reports[lost.first.report].claims[lost.first.claim]
                .passage
                .text
                .contains("9.998")
        );
        let reissue = import(
            &mut store,
            "12:02:30",
            json!({
                "circularId":1,"version":2,"format":"text/plain","body":points
            }),
        )?;
        let reissued_at = at("12:02:30")?;
        let unchanged = store.reconciled_cases(&reissue, reissued_at)?;
        let replaced: Vec<_> = unchanged
            .reconciliation
            .history
            .iter()
            .filter(|change| change.at == reissued_at && change.state != "inside")
            .map(|change| change.state)
            .collect();
        assert_eq!(replaced, ["superseded", "superseded"]);
        Ok(())
    })
}

#[test]
fn comparable_maxima_survive_unordered_editions_in_any_delivery_order() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut revision = String::new();
        for (number, order) in [
            (1, [0, 1, 2, 3, 4]),
            (2, [1, 2, 3, 4, 0]),
            (3, [4, 3, 0, 2, 1]),
        ] {
            for (minute, item) in order.into_iter().enumerate() {
                let (version, edit) = [
                    (None, None),
                    (Some(1), None),
                    (Some(2), None),
                    (None, Some(3)),
                    (None, Some(4)),
                ][item];
                revision = import(
                    &mut store,
                    &format!("12:0{minute}:00"),
                    json!({"circularId":number,"version":version,"editedOn":edit}),
                )?;
            }
        }
        let view = store.reconciled_cases(&revision, at("12:05:00")?)?;
        for (r, status) in view.cases.reports.iter().zip(view.reconciliation.versions) {
            let older = r.version.as_deref() == Some("1")
                || r.edited_on.is_some_and(|t| t.timestamp_millis() == 3);
            assert_eq!(
                status,
                if older { Earlier } else { Unordered },
                "document {}",
                r.number
            );
        }
        Ok(())
    })
}

#[test]
fn inclusive_centre_and_overlap_use_exact_angular_boundaries() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut results = Vec::new();
        for (i, (a, b, r, s)) in [
            (
                "20 deg, Dec 0",
                "20.001 deg, Dec 0",
                "3.6 arcsec",
                "1 arcsec",
            ),
            (
                "359.9995 deg, Dec 0",
                "0.0005 deg, Dec 0",
                "0.06 arcmin",
                "1 arcsec",
            ),
            (
                "20 deg, Dec 0",
                "20.0010000000000000001 deg, Dec 0",
                "0.001 deg",
                "1 arcsec",
            ),
            (
                "5 deg, Dec 90",
                "92 deg, Dec 89.997",
                "0.1 arcsec",
                "10.7 arcsec",
            ),
            (
                "5 deg, Dec 90",
                "92 deg, Dec 89.997",
                "0.1 arcsec",
                "10.6999999999999999999 arcsec",
            ),
            (
                "1 deg, Dec 21",
                "1 deg, Dec 21.003",
                "0.001 deg",
                "0.12 arcmin",
            ),
            (
                "1 deg, Dec 89.999",
                "181 deg, Dec 89.998",
                "10.8 arcsec",
                "1 arcsec",
            ),
            (
                "0 deg, Dec 89.99",
                "0.00001 deg, Dec 89.991",
                "3.6 arcsec",
                "1 arcsec",
            ),
            (
                "0 deg, Dec 89.99",
                "0.00001 deg, Dec 89.991",
                "1 arcsec",
                "2.6 arcsec",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let point = |n, instrument, coords, radius| {
                json!({
                    "circularId":n,"format":"text/plain",
                    "body":format!("EP26011{i}a: {instrument} RA {coords} deg (J2000), radius {radius}.")
                })
            };
            import(&mut store, "12:01:00", point(i * 2, "FXT", a, r))?;
            let revision = import(&mut store, "12:02:00", point(i * 2 + 1, "VT", b, s))?;
            let view = store.reconciled_cases(&revision, at("12:03:00")?)?;
            let pair = view
                .reconciliation
                .comparisons
                .iter()
                .find(|pair| view.cases.reports[pair.first.report].number == (i * 2).to_string())
                .ok_or_else(|| format!("missing comparison for boundary case {i}"))?;
            let (Some(contains), Some(overlap)) = (pair.first_contains_second, pair.overlap) else {
                return Err(format!("undetermined circle comparison in boundary case {i}").into());
            };
            results.push((contains, overlap));
        }
        assert_eq!(
            results,
            [
                (true, true),
                (true, true),
                (false, true),
                (false, true),
                (false, false),
                (false, true),
                (true, true),
                (false, true),
                (false, false)
            ]
        );
        Ok(())
    })
}
