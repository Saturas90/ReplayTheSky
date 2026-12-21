use replay_evidence::adapters::{
    circulars::Circulars,
    fink::{decode, plan},
    sqlite::SqliteStore,
};
use replay_evidence::app::{MAX_DATA_BYTES, Rejection};
use replay_evidence::core::{
    UtcTime,
    correlation::MentionState::*,
    lookup::{InvalidRefresh, Lookup, Origin, Page, PageState::*, Plan, Synthetic},
};
use serde_json::json;
#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};

const FIRST: &str = "3367316265315015017";
const SECOND: &str = "3367316265315015018";
const POSITION: &str = "EP260321a: FXT located the source at RA 149.9287 deg, Dec +0.4177 deg (J2000), radius about 10 arcsec at 90% confidence.";
const NAMED: &str =
    "ZTFtest is a candidate. On 2026-03-22 at 07:35:25 UTC it measured g = 19.7 ± 0.2 mag.";
const CONE: &[u8] = br#"[{"i:objectId":"ZTFtest","i:candid":111,"d:nalerthist":24}]"#;

fn at(time: &str) -> Result<UtcTime, chrono::ParseError> {
    format!("2026-03-22T{time}Z").parse()
}

fn evaluation_error(error: InvalidRefresh) -> String {
    format!("failed to evaluate fixture pages: {error:?}")
}

fn page_error(error: Rejection) -> String {
    format!("fixture page rejected: {error:?}")
}

fn selected(body: &str) -> TestResult<Plan> {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut revision = String::new();
        for (number, version, text, time) in [
            (11, 1, "ZTFoutdated is a candidate.", "04:30:00"),
            (12, 1, "ZTFunselected is a candidate.", "04:31:00"),
            (11, 2, body, "04:35:00"),
        ] {
            let report =
                json!({"circularId":number,"format":"text/plain","version":version,"body":text});
            revision = store
                .import_circular(at(time)?, report.to_string().as_bytes(), None)?
                .revision
                .ok_or("missing fixture revision")?;
        }
        let view = store.reconciled_cases(&revision, at("04:35:00")?)?;
        let old = view.cases.reports[0]
            .receipt()
            .ok_or("missing superseded receipt")?;
        let current = view.cases.reports[2]
            .receipt()
            .ok_or("missing current receipt")?;
        assert!(plan(&view, &old.sha256).is_err());
        Ok(plan(&view, &current.sha256)?)
    })
}

fn first(plan: &Plan) -> TestResult<Lookup> {
    let mut pending = plan
        .evaluate(&[], at("04:35:00")?)
        .map_err(evaluation_error)?
        .requests;
    assert_eq!(pending.len(), 1);
    Ok(pending.remove(0).query)
}

fn page(query: &Lookup, bytes: &[u8]) -> TestResult<Page> {
    decode(query, bytes, at("08:00:00")?, 1, Last, None).map_err(|e| page_error(e).into())
}

fn row(id: &str) -> String {
    format!(
        r#"{{"i:objectId":"ZTFtest","i:candid":{id},"i:jd":2461121.8162615998,"i:fid":1,"i:ra":149.9287041,"i:dec":0.4184451,"i:magpsf":19.699455,"i:sigmapsf":0.175448}}"#
    )
}

#[test]
fn adjacent_unquoted_tokens_survive_an_object_history_response() -> TestResult {
    let plan = selected(NAMED)?;
    let query = first(&plan)?;
    let response = format!("[{},{}]", row(FIRST), row(SECOND))
        .replace("0.175448}", r#"null,"i:pid":9007199254740993,"i:isdiffpos":"f","i:drb":0.725,"i:drbversion":"test","extra":{"x":1},"assumedUtc":"2026-03-22T07:35:25Z","completeBinUtc":"2026-03-22T07:35:25Z"}"#);
    let pages = [page(&query, response.as_bytes())?];
    let history = &pages[0];
    assert_eq!(history.unknown_fields.len(), 6);
    let one = &history.detections[0];
    assert_eq!(one.jd, "2461121.8162615998");
    assert_eq!(one.sigma_mag, None);
    assert_eq!(one.metadata["i:pid"], "9007199254740993");
    assert_eq!(one.metadata["i:isdiffpos"], "f");
    assert_eq!(one.metadata["i:drb"], "0.725");
    assert_eq!(one.metadata["i:drbversion"], "test");
    assert!(one.synthetic_start_utc.is_none() && history.complete_bin_utc.is_none());
    let view = plan
        .evaluate(&pages, at("08:00:00")?)
        .map_err(evaluation_error)?;
    assert!(view.spatial.is_empty());
    assert_eq!(view.attachments[0].state, Unresolved);
    let response = serde_json::to_value(view)?;
    let rows = &response["requests"][0]["pages"][0]["detections"];
    assert_eq!(rows[0]["candid"], FIRST);
    assert_eq!(rows[1]["candid"], SECOND);
    Ok(())
}

#[test]
fn malformed_rows_are_quarantined_without_losing_their_neighbours_or_leaking_values() -> TestResult
{
    let query = first(&selected(NAMED)?)?;
    let invalid = [
        row("1e2"),
        row("12.0"),
        row("-1"),
        row("1").replace("ZTFtest", "ZTFdifferent"),
        row("1").replace("0.4184451", "90.000000000000000001"),
        row("1").replace("149.9287041", "-0.1"),
        row("1").replace("0.175448", "-0.2"),
        row("1").replace("0.175448}", r#"0.1,"i:\u0063andid":3}"#),
        row("1").replace("0.175448}", r#"0.1,"secret":{"x":0,"x":1}}"#),
        row("1").replace(r#""i:objectId":"ZTFtest","#, ""),
        "[]".into(),
    ];
    let valid = row(r#""000002""#).replace(r#""i:fid":1"#, r#""i:fid":99"#);
    let reply = format!("[{valid},{},{}]", invalid.join(","), row(FIRST));
    let result = page(&query, reply.as_bytes())?;
    assert_eq!(result.quarantine.len(), invalid.len());
    assert_eq!(result.quarantine[3].field, "i:objectId");
    assert_eq!(result.detections.len(), 2);
    let unknown = &result.detections[0];
    assert_eq!(
        (&*unknown.candid, unknown.filter_id, unknown.band),
        ("000002", 99, None)
    );
    assert_eq!(result.detections[1].row, invalid.len() + 1);
    let output = serde_json::to_string(&result)?;
    assert!(!output.contains("secret") && !output.contains("ZTFdifferent"));
    Ok(())
}

#[test]
fn arrays_have_hard_size_and_structure_limits_and_an_empty_body_is_not_an_empty_array() -> TestResult
{
    let query = first(&selected(POSITION)?)?;
    let received = at("04:35:00")?;
    let read = |bytes: &[u8]| decode(&query, bytes, received, 1, Last, None);
    assert!(matches!(read(b""), Err(Rejection::Empty)));
    assert!(matches!(
        read(&vec![b' '; MAX_DATA_BYTES + 1]),
        Err(Rejection::TooLarge)
    ));
    for invalid in [
        b"{}".as_slice(),
        b"[] []",
        b"[",
        b"[\xff]",
        format!("[{}0]", "0,".repeat(4096)).as_bytes(),
    ] {
        assert!(read(invalid).is_err());
    }
    let empty = read(b"[]").map_err(page_error)?;
    assert!(empty.objects.is_empty() && empty.quarantine.is_empty());
    for (count, length, valid) in [(256, 256, true), (257, 256, false), (256, 257, false)] {
        let extras = (2..count)
            .map(|i| format!(r#","extra{i}":0"#))
            .collect::<String>();
        let row = format!(
            r#"[{{"{}":0,"i:objectId":"ZTFtest"{extras}}}]"#,
            "z".repeat(length)
        );
        let page = read(row.as_bytes()).map_err(page_error)?;
        assert_eq!(page.objects.len(), usize::from(valid));
        assert_eq!(page.quarantine.len(), usize::from(!valid));
        if valid {
            assert_eq!(
                page.unknown_fields,
                (0..count)
                    .filter(|&i| i != 1)
                    .map(|i| (0, i))
                    .collect::<Vec<_>>()
            );
        }
    }
    Ok(())
}

#[test]
fn only_the_selected_current_sources_generate_work_and_both_causes_survive_deduplication()
-> TestResult {
    let other = POSITION
        .replace("149.9287", "149.928700")
        .replace("10 arcsec", "10.0 arcsec");
    let wide = POSITION.replace("10 arcsec", "3 arcmin");
    let plan = selected(&format!(
        "{POSITION} {other} {wide} {NAMED} ZTFdenied is not a candidate. For comparison, ZTFanother is a candidate."
    ))?;
    let start = plan
        .evaluate(&[], at("04:35:00")?)
        .map_err(evaluation_error)?;
    assert_eq!(start.requests.len(), 2);
    let cone = &start.requests[0];
    let Lookup::Cone(circle) = &cone.query else {
        panic!("expected cone")
    };
    assert_eq!(circle.centre_deg(), ["149.9287", "0.4177"]);
    assert_eq!(circle.radius_arcsec(), "10");
    assert_eq!(cone.origins.len(), 2);
    let response = br#"[{"i:objectId":"ZTFtest"},{"i:objectId":"ZTFother"},{"i:objectId":"ZTFtest"},{"i:objectId":"ZTFbad&extra=1"},{"i:objectId":"ZTFbad","i:candid":1.0}]"#;
    let pages = [page(&cone.query, response)?];
    let result = plan
        .evaluate(&pages, at("08:00:00")?)
        .map_err(evaluation_error)?;
    assert_eq!(result.requests.len(), 3);
    assert_eq!(result.requests[0].pages[0].quarantine.len(), 2);
    let test = &result.requests[2];
    assert_eq!(test.query, start.requests[1].query);
    assert_eq!(test.next_page, Some(1));
    assert!(matches!(
        test.origins.as_slice(),
        [
            Origin::Named(_),
            Origin::Named(_),
            Origin::Returned { row: 0, .. },
            Origin::Returned { row: 2, .. }
        ]
    ));
    assert_eq!(result.scope.report, 2);
    assert!(result.spatial.is_empty());
    let named = decode(
        &test.query,
        format!("[{}]", row(FIRST)).as_bytes(),
        at("07:59:59")?,
        1,
        Last,
        None,
    )
    .map_err(page_error)?;
    let [cone_reply] = pages;
    let early = [named, cone_reply];
    let view = plan
        .evaluate(&early, at("08:00:00")?)
        .map_err(evaluation_error)?;
    assert!(view.spatial.is_empty());
    assert_eq!(view.attachments[0].possible, [FIRST].into());
    assert_eq!(
        serde_json::to_value(&view)?["pendingFollowups"],
        json!([{"cone":0,"history":1}, {"cone":0,"history":2}])
    );
    Ok(())
}

#[test]
fn each_refresh_requires_its_own_cone_and_an_eligible_history_for_a_spatial_candidate() -> TestResult
{
    let plan = selected(POSITION)?;
    let cone = first(&plan)?;
    let empty = [decode(&cone, b"[]", at("04:35:00")?, 1, Last, None).map_err(page_error)?];
    let initial = plan
        .evaluate(&empty, at("04:35:00")?)
        .map_err(evaluation_error)?;
    assert_eq!(initial.requests[0].next_page, None);
    assert!(matches!(
        plan.evaluate(&empty, "2027-06-28T00:00:00Z".parse()?),
        Err(InvalidRefresh::WrongScope)
    ));
    let mut pages = vec![page(&cone, CONE)?];
    let expanded = plan
        .evaluate(&pages, at("08:00:00")?)
        .map_err(evaluation_error)?;
    assert!(expanded.spatial.is_empty());
    let two = format!(
        "[{},{}]",
        row(FIRST),
        row(SECOND).replace("0.4184451", "0.47")
    );
    pages.push(page(&expanded.requests[1].query, two.as_bytes())?);
    assert!(matches!(
        plan.evaluate(&pages[1..], at("08:00:00")?),
        Err(InvalidRefresh::WrongScope)
    ));
    let before = plan
        .evaluate(&pages, at("07:59:59")?)
        .map_err(evaluation_error)?;
    assert_eq!(before.requests.len(), 1);
    assert_eq!(before.requests[0].next_page, Some(1));
    let result = plan
        .evaluate(&pages, at("08:00:00")?)
        .map_err(evaluation_error)?;
    assert_eq!(result.spatial.len(), 2);
    assert!(result.pending_followups.is_empty());
    let candidate = &result.spatial[0];
    assert_eq!(candidate.candid, FIRST);
    assert!(candidate.candidate && (candidate.separation_arcsec - 2.6824).abs() < 0.01);
    assert!(!result.spatial[1].inside && !result.spatial[1].candidate);
    assert!(initial.spatial.is_empty());
    pages[1].received_at = at("07:59:59")?;
    assert!(matches!(
        plan.evaluate(&pages, at("08:00:00")?),
        Err(InvalidRefresh::WrongScope)
    ));
    Ok(())
}

#[test]
fn missing_page_keeps_uniqueness_open_and_a_second_matching_detection_makes_it_ambiguous()
-> TestResult {
    let plan = selected(NAMED)?;
    let query = first(&plan)?;
    let start = at("07:35:25")?;
    let received = at("08:00:00")?;
    let control = |id: &str| Synthetic {
        start_utc_by_candid: [(id.into(), start)].into(),
        complete_bin_utc: Some(start),
    };
    let answer = |number, state, id: &str| {
        decode(
            &query,
            format!("[{}]", row(id)).as_bytes(),
            received,
            number,
            state,
            Some(&control(id)),
        )
        .map_err(page_error)
    };
    let mut pages = vec![answer(1, More, FIRST)?];
    let partial = plan
        .evaluate(&pages, at("08:00:00")?)
        .map_err(evaluation_error)?;
    assert_eq!(partial.requests[0].next_page, Some(2));
    assert_eq!(partial.attachments[0].state, IncompleteCoverage);
    pages.push(answer(2, Last, SECOND)?);
    pages.reverse();
    let full = plan
        .evaluate(&pages, at("08:00:00")?)
        .map_err(evaluation_error)?;
    assert_eq!(full.attachments[0].state, Ambiguous);
    assert_eq!(full.attachments[0].possible, [FIRST, SECOND].into());
    pages[0] = answer(2, Last, FIRST)?;
    assert_eq!(
        plan.evaluate(&pages, at("08:00:00")?)
            .map_err(evaluation_error)?
            .attachments[0]
            .state,
        Attached
    );
    pages[0] = answer(3, Last, FIRST)?;
    assert!(matches!(
        plan.evaluate(&pages, at("08:00:00")?),
        Err(InvalidRefresh::InconsistentPages)
    ));
    for (state, body) in [
        (Truncated, format!("[{}]", row(FIRST))),
        (Last, format!("[{},{}]", row(FIRST), row("1.0"))),
    ] {
        let incomplete = [decode(
            &query,
            body.as_bytes(),
            at("08:00:00")?,
            1,
            state,
            Some(&control(FIRST)),
        )
        .map_err(page_error)?];
        assert_eq!(
            plan.evaluate(&incomplete, at("08:00:00")?)
                .map_err(evaluation_error)?
                .attachments[0]
                .state,
            IncompleteCoverage
        );
    }
    Ok(())
}

#[test]
fn controlled_matches_use_the_half_open_bin_and_exact_reported_decimal_precision() -> TestResult {
    let plan = selected(&NAMED.replace("19.7", "19.70"))?;
    let query = first(&plan)?;
    for (time, filter, mag, state) in [
        ("07:35:24.500", "1", "20.005", Attached),
        ("07:35:25.500", "1", "20.005", Unresolved),
        ("07:35:25", "1", "20.005000000000000001", Unresolved),
        ("07:35:25", "99", "2.0005e1", UnknownBand),
        ("07:35:25", "2", "20.005", Unresolved),
    ] {
        let control = Synthetic {
            start_utc_by_candid: [(FIRST.into(), at(time)?)].into(),
            complete_bin_utc: Some(at("07:35:25")?),
        };
        let body = format!("[{}]", row(FIRST))
            .replace("19.699455", mag)
            .replace("0.175448", "0.1")
            .replace(r#""i:fid":1"#, &format!(r#""i:fid":{filter}"#));
        let pages = [decode(
            &query,
            body.as_bytes(),
            at("08:00:00")?,
            1,
            Last,
            Some(&control),
        )
        .map_err(page_error)?];
        let view = plan
            .evaluate(&pages, at("08:00:00")?)
            .map_err(evaluation_error)?;
        assert_eq!(view.attachments[0].state, state, "{time} {filter} {mag}");
    }

    let plan = selected(&NAMED.replace("2026-03-22 at 07:35:25", "2017-01-01 at 00:00:00"))?;
    let query = first(&plan)?;
    let body = format!("[{}]", row(FIRST));
    for (time, expected) in [("23:59:59.750", Unresolved), ("23:59:60.500", Attached)] {
        let start = format!("2016-12-31T{time}Z").parse()?;
        let control = Synthetic {
            start_utc_by_candid: [(FIRST.into(), start)].into(),
            complete_bin_utc: Some("2017-01-01T00:00:00Z".parse()?),
        };
        let pages = [decode(
            &query,
            body.as_bytes(),
            at("08:00:00")?,
            1,
            Last,
            Some(&control),
        )
        .map_err(page_error)?];
        let view = plan
            .evaluate(&pages, at("08:00:00")?)
            .map_err(evaluation_error)?;
        assert_eq!(view.attachments[0].state, expected, "{time}");
    }

    for (start, bin) in [
        ("07:35:25-00:00", "07:35:25Z"),
        ("07:35:25Z", "07:35:25.0000000001Z"),
    ] {
        let raw = json!({
            "startUtcByCandid": {FIRST: format!("2026-03-22T{start}")},
            "completeBinUtc": format!("2026-03-22T{bin}"),
        });
        assert!(serde_json::from_value::<Synthetic>(raw).is_err());
    }

    let control = Synthetic {
        complete_bin_utc: Some("2016-12-31T23:59:60Z".parse()?),
        ..Synthetic::default()
    };
    for (fraction, complete) in [("499999999", false), ("500", true)] {
        let received = format!("2016-12-31T23:59:60.{fraction}Z").parse()?;
        let page = decode(&query, b"[]", received, 1, Last, Some(&control));
        assert_eq!(page.is_ok(), complete);
    }
    Ok(())
}

#[test]
fn duplicate_synthetic_start_keys_cannot_replace_the_first_exposure_time() -> TestResult {
    let raw = br#"{"startUtcByCandid":{"101":"2026-03-22T07:35:24Z","\u003101":"2026-03-22T07:35:25Z"},"completeBinUtc":"2026-03-22T07:35:25Z"}"#;
    assert!(serde_json::from_slice::<Synthetic>(raw).is_err());
    let valid =
        br#"{"startUtcByCandid":{"101":"2026-03-22T07:35:24Z","0101":"2026-03-22T07:35:25Z"}}"#;
    let times = serde_json::from_slice::<Synthetic>(valid)?.start_utc_by_candid;
    assert_eq!(times["101"], at("07:35:24")?);
    assert_eq!(times["0101"], at("07:35:25")?);
    Ok(())
}

#[test]
fn changed_scientific_fields_keep_both_rows_and_withhold_a_unique_candidate() -> TestResult {
    let plan = selected(&format!("{POSITION} {NAMED}"))?;
    let pending = plan
        .evaluate(&[], at("08:00:00")?)
        .map_err(evaluation_error)?;
    let history = format!(
        "[{},{}]",
        row(FIRST),
        row(FIRST).replace("19.699455", "19.699456")
    );
    let pages = [
        page(&pending.requests[0].query, CONE)?,
        page(&pending.requests[1].query, history.as_bytes())?,
    ];
    let view = plan
        .evaluate(&pages, at("08:00:00")?)
        .map_err(evaluation_error)?;
    assert_eq!(view.conflicting_candids, [FIRST].into());
    assert_eq!(view.spatial.len(), 2);
    assert!(view.spatial.iter().all(|s| s.inside && !s.candidate));
    assert_eq!(view.attachments[0].state, ConflictingDetection);
    for key in ["i:drb", "i:rb"] {
        let score = |value: &str| row(FIRST).replace('}', &format!(r#","{key}":{value}}}"#));
        for (alternate, conflict) in [("7.25e-1", false), ("0.725000000000000001", true)] {
            let body = format!("[{},{}]", score("0.725"), score(alternate));
            let replies = [
                page(&pending.requests[0].query, CONE)?,
                page(&pending.requests[1].query, body.as_bytes())?,
            ];
            let result = plan
                .evaluate(&replies, at("08:00:00")?)
                .map_err(evaluation_error)?;
            assert_eq!(replies[1].detections[1].metadata[key], alternate);
            assert_eq!(
                result.conflicting_candids.contains(FIRST),
                conflict,
                "{key} {alternate}"
            );
            assert_eq!(result.spatial[0].candidate, !conflict);
        }
    }
    Ok(())
}
