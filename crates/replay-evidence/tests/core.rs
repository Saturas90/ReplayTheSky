use chrono::TimeDelta;
use replay_evidence::adapters::{case_a, decode_candids, snapshot};
use replay_evidence::core::{Evidence, Request, UtcTime};
use sha2::{Digest, Sha256};

fn at(s: &str) -> Result<UtcTime, String> {
    s.parse()
        .map_err(|error| format!("invalid fixture time {s}: {error}"))
}

#[test]
fn raw_projection_preserves_id1_including_the_wire_boundary()
-> Result<(), Box<dyn std::error::Error>> {
    let expected = ["3367316265315015017", "3367316265315015018"];
    let ids =
        decode_candids(br#"[{"i:candid":3367316265315015017},{"i:candid":3367316265315015018}]"#)?;
    assert_eq!(ids, expected);
    assert_eq!(
        serde_json::to_string(&ids)?,
        r#"["3367316265315015017","3367316265315015018"]"#
    );
    let more =
        decode_candids(br#"[{"i:candid":"00017"},{"i:candid":999999999999999999999999999999}]"#)?;
    assert_eq!(more, ["00017", "999999999999999999999999999999"]);
    let mut history = case_a::pilot().remove(3);
    let original = std::str::from_utf8(history.bytes)?;
    let (header, rest) = original
        .split_once('[')
        .ok_or("missing history row array")?;
    let (row, tail) = rest
        .rsplit_once(']')
        .ok_or("unterminated history row array")?;
    let adjacent = row.replace(expected[0], expected[1]);
    let pair = format!("{header}[{row},{adjacent}]{tail}");
    history.bytes = pair.as_bytes();
    let at = history.received_at;
    let output = serde_json::to_value(snapshot(&[history], at)?)?;
    let rows = &output["entries"][0]["evidence"]["history"]["rows"];
    for (index, id) in expected.iter().enumerate() {
        assert_eq!(rows[index]["candid"].as_str(), Some(*id));
    }
    assert!(decode_candids(b"[[17]]").is_err());
    for bad in [
        "1.0",
        "1e2",
        "-1",
        "-0",
        "null",
        "true",
        r#"" 42""#,
        r#""²""#,
        r#""""#,
        r#"1,"i:\u0063andid":2"#,
    ] {
        let wire = format!(r#"[{{"i:candid":{bad}}}]"#);
        assert!(decode_candids(wire.as_bytes()).is_err(), "{bad}");
    }
    Ok(())
}

#[test]
fn received_clocks_are_inclusive_and_preserve_both_centres()
-> Result<(), Box<dyn std::error::Error>> {
    let schedule = case_a::pilot();
    let before = snapshot(&schedule, at("2026-03-22T04:34:00Z")?)?;
    assert_eq!(before.entries.len(), 1);
    let first = &before.entries[0];
    assert_eq!(first.received_at, at("2026-03-21T13:05:00Z")?);
    let Evidence::Circular(initial) = &first.evidence else {
        panic!()
    };
    assert_eq!(initial.number, "44068");
    assert_eq!(initial.published_at, at("2026-03-21T13:01:43.196Z")?);
    assert_eq!(initial.version, None);
    assert_eq!(initial.positions.len(), 2);
    assert_eq!(
        initial.positions[0]
            .radius_arcsec
            .as_ref()
            .map(|radius| radius.value()),
        Some(180.)
    );
    assert_eq!(
        initial.positions[1]
            .radius_arcsec
            .as_ref()
            .map(|radius| radius.value()),
        Some(20.)
    );
    assert_eq!(initial.positions[1].ra_deg.value(), 149.926);
    let after = snapshot(&schedule, at("2026-03-22T04:35:00Z")?)?;
    assert_eq!(after.entries.len(), 2);
    assert_eq!(&after.entries[0], first);
    let Evidence::Circular(refined) = &after.entries[1].evidence else {
        panic!()
    };
    assert_eq!(refined.number, "44075");
    let p = &refined.positions[0];
    assert_eq!(
        (
            p.ra_deg.value(),
            p.dec_deg.value(),
            p.radius_arcsec.as_ref().map(|radius| radius.value())
        ),
        (149.9287, 0.4177, Some(10.))
    );
    assert!(p.approximate);
    assert!(refined.paraphrase.contains("149.9287"));
    assert_eq!(initial.trigger_at, Some(at("2026-03-21T12:30:18Z")?));
    assert_eq!(refined.trigger_at, Some(at("2026-03-21T12:23:07Z")?));
    assert!(before.conflicting_wxt_triggers.is_empty());
    assert_eq!(after.conflicting_wxt_triggers, ["EP260321a"]);
    assert!(!serde_json::to_string(&after)?.contains("ZTF26aaonmha"));
    Ok(())
}

#[test]
fn every_prefix_is_independent_of_future_bytes_requests_and_ingestion_order() -> Result<(), String>
{
    let schedule = case_a::two_epochs();
    let expected_schedule = [
        ("2026-03-21T13:05:00Z", Request::Circular("44068".into())),
        ("2026-03-22T04:35:00Z", Request::Circular("44075".into())),
        (
            "2026-03-22T08:00:00Z",
            Request::Cone("GCN/44075/FXT".into()),
        ),
        (
            "2026-03-22T08:00:00Z",
            Request::History("ZTF26aaonmha".into()),
        ),
        ("2026-03-22T23:10:00Z", Request::Circular("44084".into())),
        (
            "2026-03-26T08:00:00Z",
            Request::History("ZTF26aaonmha".into()),
        ),
    ];
    let end = at("2026-03-26T08:00:00Z")?;
    for (input, count) in [(&case_a::pilot(), 5), (&schedule, 6)] {
        let actual = snapshot(input, end)?;
        let expected = &expected_schedule[..count];
        assert_eq!(actual.entries.len(), expected.len());
        for (entry, (instant, request)) in actual.entries.iter().zip(expected) {
            assert_eq!(entry.received_at, at(instant)?);
            assert_eq!(&entry.request, request);
        }
    }
    for boundary in &schedule {
        for t in [
            boundary.received_at - TimeDelta::nanoseconds(1),
            boundary.received_at,
        ] {
            let prefix = &schedule[..schedule.partition_point(|item| item.received_at <= t)];
            let expected = snapshot(prefix, t)?;
            assert_eq!(expected.entries.len(), prefix.len());
            assert_eq!(snapshot(&schedule, t)?, expected);
            let mut altered = schedule.clone();
            for item in &mut altered {
                if item.received_at > t {
                    item.request = Request::History("future".into());
                    item.bytes = b"{broken";
                }
            }
            altered.reverse();
            altered.extend_from_slice(prefix);
            assert_eq!(snapshot(&altered, t)?, expected);
            // Reuse the two copies already in the reordered schedule for the retry.
            let mut repeated = altered;
            repeated.retain(|item| item.received_at <= t);
            let retries = repeated
                .get_mut(..prefix.len())
                .ok_or("retry schedule lost an eligible delivery")?;
            retries.reverse();
            for item in retries {
                item.received_at = t;
            }
            assert_eq!(snapshot(&repeated, t)?, expected);
        }
    }
    Ok(())
}

#[test]
fn frozen_photometry_retains_raw_provenance_and_unknown_availability() -> Result<(), String> {
    use replay_evidence::core::time::{Format, Rounding, Scale, Tai, Time, VERSION};

    let t = at("2026-03-26T08:00:00Z")?;
    let pilot = snapshot(&case_a::pilot(), t)?;
    let full = case_a::two_epochs();
    let extended = snapshot(&full, t)?;
    assert_eq!(pilot.entries.len(), 5);
    assert_eq!(extended.entries.len(), 6);
    let mut rows = Vec::new();
    for entry in &extended.entries {
        let Evidence::History(history) = &entry.evidence else {
            continue;
        };
        let raw = full
            .iter()
            .find(|r| r.received_at == entry.received_at && r.request == entry.request)
            .ok_or("history has no matching raw delivery")?;
        assert_eq!(entry.bytes, raw.bytes);
        assert_eq!(entry.sha256, format!("{:x}", Sha256::digest(raw.bytes)));
        assert_eq!(history.rows.len(), 1);
        let row = &history.rows[0];
        assert_eq!(row.available_at, None);
        assert_eq!(row.object_id, "ZTF26aaonmha");
        assert!(entry.received_at > row.observed_at);
        let format = Format::Jd(Scale::Utc);
        let source = Time::parse(&row.jd, format, Rounding::Exact)
            .ok_or("invalid Julian date in history")?;
        assert_eq!(source.raw, row.jd);
        assert_eq!(
            source.fraction,
            row.jd
                .split_once('.')
                .ok_or("missing fractional Julian date")?
                .1
        );
        assert_eq!(source.format, format);
        assert_eq!(source.rounding, Rounding::Exact);
        assert_eq!(source.version, VERSION);
        assert_eq!(Some(source.earliest), Tai::from_utc(row.observed_at));
        assert_eq!(source.latest, source.earliest);
        rows.push((row.candid.as_str(), row.jd.as_str(), row.observed_at));
    }
    assert_eq!(
        rows,
        [
            (
                "3367316265315015017",
                "2461121.8162615998",
                at("2026-03-22T07:35:25.002222720Z")?
            ),
            (
                "3371321755315015006",
                "2461125.8217592998",
                at("2026-03-26T07:43:20.003502720Z")?
            ),
        ]
    );
    let Some(Evidence::Circular(report)) = pilot.entries.last().map(|entry| &entry.evidence) else {
        return Err("expected final pilot entry to be a circular".into());
    };
    let mention = report
        .mention
        .as_ref()
        .ok_or("missing object mention in final report")?;
    assert_eq!(mention.object_id, "ZTF26aaonmha");
    assert_eq!(mention.limit.band, "r");
    assert_eq!(mention.limit.mag, 19.6);
    Ok(())
}

#[test]
fn mismatches_and_invalid_source_rows_are_rejected_at_their_boundary()
-> Result<(), Box<dyn std::error::Error>> {
    let mut cone = case_a::pilot()
        .into_iter()
        .find(|r| matches!(r.request, Request::Cone(_)))
        .ok_or("missing cone fixture")?;
    cone.bytes = br#"["GCN/44075/FXT",149.9287,0.4177,10,[]]"#;
    assert!(snapshot(std::slice::from_ref(&cone), cone.received_at).is_err());
    for mut item in case_a::pilot() {
        item.request = match item.request {
            Request::Circular(_) => Request::Circular("999".into()),
            Request::Cone(_) => Request::Cone("GCN/other/FXT".into()),
            Request::History(_) => Request::History("ZTFother".into()),
        };
        assert!(snapshot(std::slice::from_ref(&item), item.received_at).is_err());
    }
    let mut schedule = case_a::pilot();
    let mut report = schedule.remove(0);
    let original = std::str::from_utf8(report.bytes)?;
    let bad_reports = [
        ("2026-03-21T13:01", "2026-02-31T13:01"),
        ("44068", r#"44068,"circularId":44068"#),
        ("44068", r#"44068,"url":"javascript:alert(1)""#),
    ]
    .map(|(from, to)| (to, original.replacen(from, to, 1)));
    for (to, bad) in &bad_reports {
        report.bytes = bad.as_bytes();
        assert!(
            snapshot(std::slice::from_ref(&report), report.received_at).is_err(),
            "{to}"
        );
    }
    let item = schedule
        .iter_mut()
        .find(|r| matches!(r.request, Request::History(_)))
        .ok_or("missing history fixture")?;
    let history = std::str::from_utf8(item.bytes)?;
    let bad_detections = [
        ("0.4184451", "91", "i:dec"),
        ("0.4184451", "-90.000000000000001", "i:dec"),
        ("3367316265315015017", "1e3", "i:candid"),
        ("25.002222720Z", "25.0022227201Z", "assumedUtc"),
        ("25.002222720Z", "25.002222720-00:00", "assumedUtc"),
        ("19.699455", r#"1,"i:magpsf":2"#, "i:magpsf"),
    ]
    .map(|(from, to, field)| (field, history.replace(from, to)));
    for (field, bad) in &bad_detections {
        item.bytes = bad.as_bytes();
        let error = snapshot(std::slice::from_ref(item), item.received_at)
            .err()
            .ok_or("malformed detection was accepted")?;
        assert!(
            error.contains("rows[0]") && error.contains(field),
            "{error}"
        );
    }
    let position = &mut schedule[0];
    let position_bytes = std::str::from_utf8(position.bytes)?;
    let bad_positions = [
        ("shape", r#""shape": "circle","#),
        ("stationary", r#""stationary": true,"#),
    ]
    .map(|(missing, field)| (missing, position_bytes.replace(field, "")));
    for (missing, bad) in &bad_positions {
        position.bytes = bad.as_bytes();
        let error = snapshot(std::slice::from_ref(position), position.received_at)
            .err()
            .ok_or("missing position field was accepted")?;
        assert!(
            error.contains("positions[0]") && error.contains(&format!("missing field `{missing}`")),
            "{error}"
        );
    }
    let bad = original.replace("149.926,", r#""360","#);
    report.bytes = bad.as_bytes();
    let error = snapshot(std::slice::from_ref(&report), report.received_at)
        .err()
        .ok_or("invalid right ascension was accepted")?;
    assert!(
        error.contains("positions[1]") && error.contains("raDeg"),
        "{error}"
    );
    Ok(())
}

#[test]
fn coordinate_limits_are_checked_before_projection_into_binary_degrees() -> Result<(), String> {
    let schedule = case_a::pilot();
    for source in &schedule[1..=2] {
        let decode = |ra: &str, dec: &str| {
            let wire = String::from_utf8_lossy(source.bytes)
                .replace(r#""raDeg": 149.9287"#, &format!(r#""raDeg": {ra}"#))
                .replace(r#""decDeg": 0.4177"#, &format!(r#""decDeg": {dec}"#));
            let mut item = source.clone();
            item.bytes = wire.as_bytes();
            snapshot(&[item], source.received_at)
        };
        for (ra, dec) in [
            ("360.00000000000001", "0"),
            ("-1e-500", "0"),
            ("0", "90.000000000000001"),
            ("0", "-90000000000000001e-15"),
            (r#""360""#, "0"),
        ] {
            assert!(decode(ra, dec).is_err(), "{ra}, {dec}");
        }
        for (ra, expected) in [
            ("36e1", 0.0),
            ("-0e500", 0.0),
            ("359.9999999999999999", 360.0_f64.next_down()),
        ] {
            let result = decode(ra, "-90")?;
            let coords = match &result.entries[0].evidence {
                Evidence::Circular(c) => (
                    c.positions[0].ra_deg.value(),
                    c.positions[0].dec_deg.value(),
                ),
                Evidence::Cone(c) => (c.ra_deg.value(), c.dec_deg.value()),
                _ => unreachable!(),
            };
            assert_eq!(coords, (expected, -90.0));
        }
    }
    Ok(())
}
