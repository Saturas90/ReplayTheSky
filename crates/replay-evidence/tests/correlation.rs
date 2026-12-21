#[path = "../examples/support/mod.rs"]
mod support;

use chrono::TimeDelta;
use replay_evidence::adapters::{case_a, snapshot};
use replay_evidence::core::correlation::{Assessment, MentionState, evaluate};
use replay_evidence::core::{Delivery, Request, UtcTime};

fn at(s: &str) -> Result<UtcTime, String> {
    s.parse()
        .map_err(|error| format!("invalid fixture time {s}: {error}"))
}

#[test]
fn same_bin_and_photometry_do_not_collapse_two_distinct_detections()
-> Result<(), Box<dyn std::error::Error>> {
    let mut input = case_a::pilot();
    let mut report = input.remove(4);
    let mut history = input.remove(3);
    let mut bytes: serde_json::Value = serde_json::from_slice(history.bytes)?;
    let mut other = bytes["rows"][0].clone();
    other["i:candid"] = serde_json::json!("777");
    bytes["rows"]
        .as_array_mut()
        .ok_or("missing history rows")?
        .push(other);
    let wire = serde_json::to_vec(&bytes)?;
    history.bytes = &wire;
    let cutoff = report.received_at;
    report.received_at -= TimeDelta::seconds(1);
    history.received_at = cutoff;
    let evidence = snapshot(&[report, history], cutoff)?;
    let result = evaluate(&evidence);
    assert_eq!(result.mentions[0].state, MentionState::Ambiguous);
    assert_eq!(result.mentions[0].matches.len(), 2);
    assert!(result.candidates.is_empty());
    Ok(())
}

const REPORT: &str = "2026-03-22T23:10:00Z";
const ANSWER: &str = "2026-03-22T08:00:00Z";
const OBJECT: &str = "ZTF26aaonmha";
const FIRST: &str = "3367316265315015017";

fn assert_pilot_paths(
    input: &[Delivery<'_>],
    object: &str,
    candid: &str,
    report_id: &str,
    expected_distance: f64,
) -> Result<(), String> {
    use replay_evidence::core::correlation::{ConeStatus, HistoryCause, PhysicalIdentity, Timing};
    let evidence = snapshot(input, at(ANSWER)? - TimeDelta::nanoseconds(1))?;
    let before = evaluate(&evidence);
    let search = before
        .cones
        .iter()
        .find(|cone| cone.position.approximate)
        .ok_or("missing approximate cone")?;
    assert!(matches!(&search.status, ConeStatus::Search { replies, .. } if replies.is_empty()));
    assert!(before.candidates.is_empty());

    let evidence = snapshot(input, at(ANSWER)?)?;
    let first = evaluate(&evidence);
    let [proposal] = first.candidates.as_slice() else {
        panic!("{first:?}")
    };
    assert_eq!(proposal.assessment, Assessment::Proposed);
    assert_eq!(proposal.detection.candid, candid);
    assert_eq!(proposal.detection.object_id, object);
    assert_eq!(proposal.timing, Some(Timing::AfterAllTriggers));
    assert!(proposal.explicit_reports.is_empty());
    assert_eq!(proposal.physical_identity, PhysicalIdentity::Open);
    let [reason] = proposal.spatial.as_slice() else {
        panic!("{proposal:?}")
    };
    assert!(reason.inside_reported_circle);
    assert!((reason.separation_arcsec - expected_distance).abs() < 0.01);
    assert_eq!(reason.history_replies.len(), 1);
    assert!(proposal.limits.contains(&"optical-error-unknown"));

    let evidence = snapshot(input, at(REPORT)?)?;
    let later = evaluate(&evidence);
    let [supported] = later.candidates.as_slice() else {
        panic!("{later:?}")
    };
    assert_eq!(supported.assessment, Assessment::Supported);
    assert_eq!(supported.physical_identity, PhysicalIdentity::Open);
    assert_eq!(supported.spatial, proposal.spatial);
    assert_eq!(supported.explicit_reports.len(), 1);
    assert_eq!(
        supported.explicit_reports[0].request,
        &Request::Circular(report_id.into())
    );
    assert_eq!(later.mentions[0].state, MentionState::Attached);
    assert_eq!(later.histories[0].object_id, object);
    assert_eq!(later.histories[0].causes.len(), 2);
    assert!(
        later.histories[0]
            .causes
            .iter()
            .any(|cause| matches!(cause, HistoryCause::Cone { .. }))
    );
    assert!(
        later.histories[0]
            .causes
            .iter()
            .any(|cause| matches!(cause, HistoryCause::Named { .. }))
    );
    assert_eq!(later.detections.len(), 1);
    Ok(())
}

#[test]
fn announcement_and_measurement_supply_separate_reasons_with_renamed_and_shifted_inputs()
-> Result<(), Box<dyn std::error::Error>> {
    let source = case_a::pilot();
    assert_pilot_paths(&source, OBJECT, FIRST, "44084", 2.6824)?;

    let renamed = |value: &str| {
        value
            .replace(OBJECT, "ZTFcontrol")
            .replace(FIRST, r#""0000123""#)
            .replace("44075", "75757")
            .replace("44084", "84848")
    };
    let bytes: Vec<_> = source
        .iter()
        .map(|d| {
            Ok(renamed(std::str::from_utf8(d.bytes)?)
                .replace("0.4184451", "0.419")
                .replace("149.9287", "149.92870000000000001")
                .replace(
                    r#""radiusArcsec": 10"#,
                    r#""radiusArcsec": 10.0000000000000001"#,
                ))
        })
        .collect::<Result<_, std::str::Utf8Error>>()?;
    let mut renamed_schedule: Vec<_> = source
        .iter()
        .zip(&bytes)
        .map(|(old, bytes)| {
            let request = match &old.request {
                Request::Circular(id) => Request::Circular(renamed(id)),
                Request::Cone(id) => Request::Cone(renamed(id)),
                Request::History(id) => Request::History(renamed(id)),
            };
            Delivery {
                request,
                bytes: bytes.as_bytes(),
                received_at: old.received_at,
            }
        })
        .collect();
    renamed_schedule.reverse();
    // The RA offset contributes less than 0.001 arcsec to this near-meridian case.
    assert_pilot_paths(&renamed_schedule, "ZTFcontrol", "0000123", "84848", 4.68)?;
    let mut normalized = snapshot(&renamed_schedule, at(REPORT)?)?;
    let expected = serde_json::to_value(evaluate(&normalized))?;
    let mut output = Vec::new();
    support::cli::run(
        [REPORT, "--candidates"].into_iter().map(str::to_owned),
        |_| renamed_schedule,
        &mut output,
    )?;
    let wire: serde_json::Value = serde_json::from_slice(&output)?;
    assert_eq!(wire["evaluation"], expected);
    let refined = wire["evaluation"]["cones"]
        .as_array()
        .ok_or("expected cone array in evaluation")?
        .iter()
        .find(|cone| cone["origin"] == "GCN/75757/FXT")
        .ok_or("missing renamed FXT search")?;
    let scope = &refined["status"]["search"];
    assert_eq!(
        scope["centreDegDecimal"],
        serde_json::json!(["149.92870000000000001", "0.4177"])
    );
    assert_eq!(scope["radiusArcsecDecimal"], "10.0000000000000001");
    assert_eq!(wire["snapshot"], serde_json::to_value(&normalized)?);
    normalized.entries.reverse();
    assert_eq!(serde_json::to_value(evaluate(&normalized))?, expected);
    Ok(())
}

#[test]
fn named_path_checks_the_full_half_open_bin_and_scoped_history()
-> Result<(), Box<dyn std::error::Error>> {
    let mut source = case_a::pilot();
    let report = source.remove(4);
    let mut history = source[3].clone();
    history.received_at = at(REPORT)? + TimeDelta::seconds(1);
    let pending_input = [report, history];
    let evidence = snapshot(&pending_input, at(REPORT)?)?;
    let [mut report, mut history] = pending_input;
    let pending = evaluate(&evidence);
    assert!(pending.cones.is_empty());
    assert!(pending.candidates.is_empty());
    assert_eq!(pending.histories.len(), 1);
    assert_eq!(pending.histories[0].object_id, OBJECT);
    assert!(pending.histories[0].replies.is_empty());

    // Each variant owns the same request keys for the duration of snapshot().
    // Move them back before the temporary response bytes go out of scope.
    for (time, complete, filter, mag, state) in [
        ("07:35:24.500", true, 1, 19.699, MentionState::Attached),
        (
            "07:35:24.499999999",
            true,
            1,
            19.699,
            MentionState::Unresolved,
        ),
        (
            "07:35:25.499999999",
            true,
            1,
            19.699,
            MentionState::Attached,
        ),
        ("07:35:25.500", true, 1, 19.699, MentionState::Unresolved),
        (
            "07:35:25.000",
            false,
            1,
            19.699,
            MentionState::IncompleteCoverage,
        ),
        ("07:35:25.000", true, 99, 19.699, MentionState::UnknownBand),
        ("07:35:25.000", true, 2, 19.699, MentionState::Unresolved),
        ("07:35:25.000", true, 1, 17.200, MentionState::Unresolved),
        ("07:35:25.000", true, 1, 20.05, MentionState::Attached),
        (
            "07:35:25.000",
            true,
            1,
            20.050000000000004,
            MentionState::Unresolved,
        ),
    ] {
        let mut bytes: serde_json::Value = serde_json::from_slice(source[3].bytes)?;
        bytes["rows"][0]["assumedUtc"] = serde_json::json!(format!("2026-03-22T{time}Z"));
        bytes["rows"][0]["i:fid"] = serde_json::json!(filter);
        bytes["rows"][0]["i:magpsf"] = serde_json::json!(mag);
        bytes["rows"][0]["i:sigmapsf"] = serde_json::json!(0.1);
        if !complete {
            // Complete coverage of a different rounded second proves nothing here.
            bytes["completeBinUtc"] = serde_json::json!("2026-03-22T07:35:24Z");
        }
        let bytes = serde_json::to_vec(&bytes)?;
        let input = [
            Delivery {
                bytes: report.bytes,
                ..report
            },
            Delivery {
                bytes: &bytes,
                ..history
            },
        ];
        let evidence = snapshot(&input, history.received_at)?;
        [report.request, history.request] = input.map(|entry| entry.request);
        let result = evaluate(&evidence);
        assert_eq!(result.mentions[0].state, state, "{time}");
        if state == MentionState::Attached {
            assert_eq!(result.mentions[0].matches[0].candid, FIRST);
            assert_eq!(result.candidates[0].assessment, Assessment::Supported);
            assert!(result.candidates[0].spatial.is_empty());
        } else {
            assert!(result.candidates.is_empty());
        }
    }

    // The last ordinary second lies outside the midnight bin on a leap day.
    let midnight = "2017-01-01T00:00:00Z";
    let leap = "2016-12-31T23:59:60Z";
    for (bin, time, state) in [
        (midnight, "23:59:59.750", MentionState::Unresolved),
        (midnight, "23:59:60.499999999", MentionState::Unresolved),
        (midnight, "23:59:60.500", MentionState::Attached),
        (leap, "23:59:59.500", MentionState::Attached),
        (leap, "23:59:60.500", MentionState::Unresolved),
    ] {
        let shifted = std::str::from_utf8(report.bytes)?.replace("2026-03-22T07:35:25Z", bin);
        let mut bytes: serde_json::Value = serde_json::from_slice(history.bytes)?;
        bytes["completeBinUtc"] = serde_json::json!(bin);
        bytes["rows"][0]["assumedUtc"] = serde_json::json!(format!("2016-12-31T{time}Z"));
        let bytes = serde_json::to_vec(&bytes)?;
        let input = [
            Delivery {
                bytes: shifted.as_bytes(),
                ..report
            },
            Delivery {
                bytes: &bytes,
                ..history
            },
        ];
        let evidence = snapshot(&input, history.received_at)?;
        [report.request, history.request] = input.map(|entry| entry.request);
        assert_eq!(evaluate(&evidence).mentions[0].state, state, "{time}");
    }

    // A reply captured before any valid request cause cannot later answer it.
    let retry = Delivery {
        received_at: history.received_at + TimeDelta::seconds(1),
        ..history.clone()
    };
    let retried = [report, source.remove(3), history, retry];
    let early = snapshot(&retried, at(REPORT)?)?;
    let early = evaluate(&early);
    assert_eq!(early.mentions[0].state, MentionState::Unresolved);
    assert!(early.detections.is_empty());
    let evidence = snapshot(&retried, retried[3].received_at)?;
    let attached = evaluate(&evidence);
    assert_eq!(attached.mentions[0].state, MentionState::Attached);
    let [reply] = attached.histories[0].replies.as_slice() else {
        panic!("{attached:?}")
    };
    assert_eq!(reply.source.received_at, retried[2].received_at);
    assert_eq!(attached.detections[0].variants[0].sources.len(), 1);

    // An empty complete reply cannot establish uniqueness for a row that
    // appears only in a different, incomplete reply.
    let complete_empty =
        br#"{"objectId":"ZTF26aaonmha","completeBinUtc":"2026-03-22T07:35:25Z","rows":[]}"#;
    let [report, _, history, retry] = retried;
    let mut partial: serde_json::Value = serde_json::from_slice(history.bytes)?;
    partial["completeBinUtc"] = serde_json::Value::Null;
    let partial = serde_json::to_vec(&partial)?;
    let cutoff = history.received_at;
    let input = [
        report,
        Delivery {
            bytes: complete_empty,
            received_at: cutoff,
            ..retry
        },
        Delivery {
            bytes: &partial,
            ..history
        },
    ];
    let evidence = snapshot(&input, cutoff)?;
    let result = evaluate(&evidence);
    assert_eq!(result.mentions[0].state, MentionState::IncompleteCoverage);
    assert!(result.candidates.is_empty());
    Ok(())
}

#[test]
fn expands_every_scoped_cone_object_and_ignores_out_of_scope_replies()
-> Result<(), Box<dyn std::error::Error>> {
    let mut input = case_a::pilot();
    let report = input.remove(4);
    let combo = std::str::from_utf8(input[2].bytes)?.replace(
        r#"["ZTF26aaonmha"]"#,
        r#"["ZTFcontrol","ZTF26aaonmha","ZTFcontrol"]"#,
    );
    let conflicting = std::str::from_utf8(input[3].bytes)?.replace(OBJECT, "ZTFcontrol");
    let second = conflicting.replace(FIRST, "777");
    input[2].bytes = combo.as_bytes();
    input.push(Delivery {
        bytes: second.as_bytes(),
        request: Request::History("ZTFcontrol".into()),
        received_at: at(ANSWER)?,
    });
    let evidence = snapshot(&input, at(ANSWER)?)?;
    let result = evaluate(&evidence);
    assert_eq!(result.histories.len(), 2);
    assert_eq!(result.candidates.len(), 2);
    assert_eq!(result.candidates[0].detection.object_id, OBJECT);
    assert_eq!(result.candidates[1].detection.object_id, "ZTFcontrol");
    assert!(
        result
            .candidates
            .iter()
            .all(|c| c.assessment == Assessment::Proposed)
    );

    let mut disputed = input;
    disputed[4].bytes = conflicting.as_bytes();
    disputed.push(report);
    let evidence = snapshot(&disputed, at(REPORT)?)?;
    let result = evaluate(&evidence);
    assert_eq!(result.mentions[0].state, MentionState::ConflictingDetection);
    assert_eq!(result.detections[0].conflicting_object_ids, ["ZTFcontrol"]);
    assert_eq!(result.detections[1].conflicting_object_ids, [OBJECT]);
    assert_eq!(result.candidates.len(), 2);
    assert!(result.candidates.iter().all(|c| {
        c.assessment == Assessment::Disputed
            && c.explicit_reports.is_empty()
            && c.opposing_evidence
                .contains(&"conflicting-detection-object")
    }));

    // The positions differ in the source and collapse to the same binary RA.
    let shifted =
        std::str::from_utf8(disputed[3].bytes)?.replace("149.9287041", "149.92870410000000001");
    disputed[4].bytes = second.as_bytes();
    disputed.insert(
        5,
        Delivery {
            bytes: shifted.as_bytes(),
            ..disputed[3].clone()
        },
    );
    let evidence = snapshot(&disputed, at(REPORT)?)?;
    let result = evaluate(&evidence);
    assert_eq!(result.detections[0].variants.len(), 2);
    assert_eq!(result.mentions[0].state, MentionState::ConflictingDetection);
    assert_eq!(result.candidates[0].assessment, Assessment::Proposed);
    let shifted_candidate = result
        .candidates
        .iter()
        .find(|c| c.detection.object_id == OBJECT)
        .ok_or("missing shifted candidate")?;
    assert_eq!(shifted_candidate.assessment, Assessment::Disputed);
    assert!(shifted_candidate.explicit_reports.is_empty());

    // Same request token with the wrong centre or radius is a different search.
    let mismatches = [
        ("149.9287", "149.9288"),
        ("149.9287", "149.92870000000000001"),
        ("0.4177", "0.417700000000000001"),
        ("\"radiusArcsec\": 10", "\"radiusArcsec\": 11"),
        (
            "\"radiusArcsec\": 10",
            "\"radiusArcsec\": 10.0000000000000001",
        ),
    ]
    .map(|(from, to)| combo.replace(from, to));
    let mut input = disputed;
    input.truncate(5);
    for wrong in &mismatches {
        input[2].bytes = wrong.as_bytes();
        let evidence = snapshot(&input, at(ANSWER)?)?;
        let result = evaluate(&evidence);
        assert!(result.histories.is_empty());
        assert!(result.detections.is_empty());
        assert!(result.candidates.is_empty());
    }
    Ok(())
}

#[test]
fn all_derived_outputs_respect_the_received_prefix() -> Result<(), String> {
    let input = case_a::two_epochs();
    for change in &input {
        for cutoff in [
            change.received_at - TimeDelta::nanoseconds(1),
            change.received_at,
        ] {
            let mut altered = input.clone();
            for delivery in &mut altered {
                if delivery.received_at > cutoff {
                    delivery.request = Request::Circular("999".into());
                    delivery.bytes = b"invalid future bytes";
                }
            }
            altered.reverse();
            let cold = snapshot(&input, cutoff)?;
            let expected = evaluate(&cold);
            let changed = snapshot(&altered, cutoff)?;
            assert_eq!(evaluate(&changed), expected);
            altered.reverse();
            altered.retain(|d| d.received_at <= cutoff);
            let removed = snapshot(&altered, cutoff)?;
            assert_eq!(evaluate(&removed), expected);
        }
    }
    Ok(())
}

#[test]
fn cone_requests_require_a_supported_localization_and_respect_the_exact_radius_cap()
-> Result<(), Box<dyn std::error::Error>> {
    use replay_evidence::core::correlation::ConeStatus;

    let mut source = case_a::pilot();
    let mut initial = source.remove(0);
    let marker = r#""instrument": "FXT""#;
    let (before, fxt) = std::str::from_utf8(initial.bytes)?
        .split_once(marker)
        .ok_or("missing FXT marker")?;
    for &(ref wire, to, reason) in &[
        (r#""radiusArcsec": 20"#, r#""radiusArcsec": 20"#, None),
        (
            r#""radiusArcsec": 20"#,
            r#""radiusArcsec": 20.000000000000001"#,
            Some("The radius exceeds 20 arcsec"),
        ),
        (
            r#""radiusArcsec": 20"#,
            r#""radiusArcsec": null"#,
            Some("The radius is unknown"),
        ),
        (
            r#""shape": "circle""#,
            r#""shape": "polygon""#,
            Some("Only a circle is supported"),
        ),
        (
            r#""stationary": true"#,
            r#""stationary": false"#,
            Some("Only stationary targets are supported"),
        ),
        (
            r#""shape": "circle""#,
            r#""shape": "probability-map""#,
            Some("Only a circle is supported"),
        ),
    ]
    .map(|(from, to, reason)| {
        (
            format!("{before}{marker}{}", fxt.replace(from, to)),
            to,
            reason,
        )
    }) {
        initial.bytes = wire.as_bytes();
        let evidence = snapshot(std::slice::from_ref(&initial), initial.received_at)?;
        let evaluation = evaluate(&evidence);
        let wxt = evaluation
            .cones
            .iter()
            .find(|cone| cone.position.instrument == "WXT")
            .ok_or("missing WXT position")?;
        assert!(matches!(
            wxt.status,
            ConeStatus::Deferred("The radius exceeds 20 arcsec")
        ));
        let fxt = evaluation
            .cones
            .iter()
            .find(|cone| cone.position.instrument == "FXT")
            .ok_or("missing FXT position")?;
        match reason {
            Some(expected) => assert!(
                matches!(fxt.status, ConeStatus::Deferred(actual) if expected == actual),
                "{to}: {:?}",
                fxt.status
            ),
            None => assert!(matches!(
                fxt.status,
                ConeStatus::Search {
                    radius_arcsec: 20.0,
                    ..
                }
            )),
        }
    }

    let wire = std::str::from_utf8(source[0].bytes)?
        .replace(r#""frame": "J2000""#, r#""frame": "unrecognized""#);
    let mut report = source.remove(0);
    report.bytes = wire.as_bytes();
    let evidence = snapshot(std::slice::from_ref(&report), report.received_at)?;
    let result = evaluate(&evidence);
    assert!(matches!(
        result.cones[0].status,
        ConeStatus::Deferred("Only the J2000 frame is supported")
    ));
    Ok(())
}

#[test]
fn spherical_comparisons_cover_the_seam_poles_and_near_antipodes()
-> Result<(), Box<dyn std::error::Error>> {
    let source = case_a::pilot();
    // Equatorial arcs and meridional arcs to a pole have independent
    // expectations from their degree intervals alone.
    let cases = [
        ("359.999", "0", "0.001", "0", "10", 7.2, true),
        ("0", "0", "0", "0.001", "3.6", 3.6, true),
        ("0", "0", "0", "0.001", "3.5999999999", 3.6, false),
        ("360", "90", "359", "90", "10", 0.0, true),
        ("149", "90", "359", "89.999", "3.6", 3.6, true),
        (
            "149",
            "90",
            "359",
            "89.9989999999999999999",
            "3.6",
            3.6,
            false,
        ),
        (
            "149",
            "-90",
            "359",
            "-89.999",
            "3.5999999999999999999",
            3.6,
            false,
        ),
        ("0", "0", "179.9999998", "0", "10", 647_999.999_28, false),
        ("0", "0", "0.01", "0", "10", 36.0, false),
    ];
    let compare = |ra: &str,
                   dec: &str,
                   object_ra: &str,
                   object_dec: &str,
                   radius: &str|
     -> Result<_, Box<dyn std::error::Error>> {
        let position_bytes = |s: &str| s.replace("149.9287", ra).replace("0.4177", dec);
        let report = position_bytes(std::str::from_utf8(source[1].bytes)?).replace(
            r#""radiusArcsec": 10"#,
            &format!(r#""radiusArcsec": {radius}"#),
        );
        let mut reply = position_bytes(std::str::from_utf8(source[2].bytes)?).replace(
            r#""radiusArcsec": 10"#,
            &format!(r#""radiusArcsec": {radius}"#),
        );
        if radius == "10" {
            reply = reply.replace(r#""radiusArcsec": 10"#, r#""radiusArcsec": 100e-1"#);
        }
        if ra == "360" {
            reply = reply.replace(r#""raDeg": 360"#, r#""raDeg": 0.0"#);
        }
        let history = std::str::from_utf8(source[3].bytes)?
            .replace("149.9287041", object_ra)
            .replace("0.4184451", object_dec);
        let input = [
            Delivery {
                bytes: report.as_bytes(),
                ..source[1].clone()
            },
            Delivery {
                bytes: reply.as_bytes(),
                ..source[2].clone()
            },
            Delivery {
                bytes: history.as_bytes(),
                ..source[3].clone()
            },
        ];
        let evidence = snapshot(&input, at(ANSWER)?)?;
        let evaluation = evaluate(&evidence);
        let comparison = &evaluation.candidates[0].spatial[0];
        Ok((
            comparison.separation_arcsec,
            comparison.inside_reported_circle,
        ))
    };
    for (ra, dec, object_ra, object_dec, radius, expected, inside) in cases {
        let (distance, contained) = compare(ra, dec, object_ra, object_dec, radius)?;
        assert!(
            (distance - expected).abs() < 1e-6,
            "{ra}, {dec} to {object_ra}, {object_dec}: {distance}"
        );
        assert_eq!(contained, inside);
    }

    // Sample the meridian at the refined FXT centre from 1 to 19,999,999 microarcseconds.
    // A tolerance for the independent distance oracle must never widen the circle.
    for i in 0..=100 {
        let micro_arcsec = 1 + i * 19_999_998 / 100;
        let offset = f64::from(micro_arcsec) / 1_000_000.0;
        let dec = (0.4177 + offset / 3600.0).to_string();
        let check =
            |radius: f64| compare("149.9287", "0.4177", "149.9287", &dec, &radius.to_string());
        let (distance, _) = check(20.0)?;
        assert!((distance - offset).abs() < 1e-6, "offset {micro_arcsec}");
        assert_eq!(check(distance)?, (distance, true), "offset {micro_arcsec}");
        assert_eq!(
            check(distance.next_down())?,
            (distance, false),
            "offset {micro_arcsec}"
        );
    }
    Ok(())
}
