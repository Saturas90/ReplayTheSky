use replay_evidence::adapters::{circulars::Circulars, sqlite::SqliteStore};
use replay_evidence::app::{Pipeline, Repository, Retention, Status, StoreError};
use replay_evidence::core::{Delivery, Request, UtcTime};
use serde_json::json;
#[path = "support/database.rs"]
mod database;
use database::{TestResult, with_scratch};

fn at() -> Result<UtcTime, chrono::ParseError> {
    "2026-12-18T12:00:00Z".parse()
}

fn file(body: &str) -> serde_json::Result<Vec<u8>> {
    serde_json::to_vec(&json!({
        "circularId":"00031","subject":"GRB 261216B","format":"text/plain","body":body
    }))
}

#[test]
fn extracted_claims_keep_the_target_but_only_events_set_the_event_key() -> TestResult {
    let extracted = Circulars
        .extract(&Delivery {
            request: Request::Circular("00031".into()),
            received_at: at()?,
            bytes: &file("WXT trigger 001.")?,
        })
        .map_err(|why| format!("control Circular rejected: {why:?}"))?;
    let Some(document) = extracted.document else {
        panic!("missing document for a valid Circular");
    };
    let targets: Vec<_> = document
        .claims
        .iter()
        .map(|claim| {
            (
                claim.interpretation.as_str(),
                claim.event.as_deref(),
                claim.detail["target"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        targets,
        [
            ("event", Some("GRB261216B"), Some("GRB261216B")),
            ("instrument", None, Some("Einstein Probe/WXT")),
            ("trigger-id", None, Some("Einstein Probe/WXT/001")),
        ]
    );
    Ok(())
}

#[test]
fn comparison_and_denial_do_not_transfer_to_another_subject() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let body = "For comparison, ZTFother is a candidate (GCNs 44068, 44075). \
                ZTFone is a candidate, but ZTFtwo is not a candidate. \
                GCN Circ. 44084 quotes GCN 44068. \
                As reported in GCN 44068, 90% confidence was achieved. \
                As reported in GCNs 44068, 44075, 3 sources were detected. \
                GCN Circulars 123, 456 and 789. \
                GCNs 0008, 09 agree with GCN Circ. 10. \
                GCN Circulars 11, 12 and 13 report 50 detections. \
                As reported in GCNs 14, 15, 3 and 4 sources were detected, respectively. \
                As reported in GCN 16, 20 and 30% confidence levels were used. \
                GCNs 18, 19 are consistent. Of the sources in GCNs 21, 22, 5 and 6 agree. \
                GCNs 23, 24 and 90% confidence limits were used. \
                As reported in GCN Circulars 25, 26, 40 and 50% limits were used. \
                GCNs 27, 28 vs. GCN Circ. 29. \
                GCN Circulars 31, 32\nCOMPARED with GCN 33. \
                As reported in GCNs 42, 43, 3 comparison stars were detected. \
                As reported in GCNs 40, 41, 3 similar sources were detected. \
                As reported in GCNs 44, 45, 5 vs. 6 sources were detected. \
                Of the objects in GCNs 46, 47, 7 similar to GCN sources were recovered. \
                Of the teams in GCNs 48, 49, 8 compared GCN 50 with GCN 51. \
                GRB 261216A\nvs. GRB 261216B. GRB 261216C\r\n  versus GRB 261216D. \
                For comparison,\nZTFother is a candidate.\n\n\
                GRB 261216A vs. GRB 261216B. GRB 261216A vs.\nGRB 261216B.\n\n\
                GCN 44068 quotes for comparison:\r\nZTFone is a candidate.\r\n\
                ZTFtwo is a candidate.\r\nEP261216a (GCN 17).\r\n\r\n\
                For comparison, GCN 34 quotes GCN Circ. 35:\n\
                ZTFone is a candidate.\nZTFtwo is a candidate.\n\n\
                For comparison, GCNs 36, 37 quote GCNs 38, 39:\r\n\
                GRB 261216A.\r\n\r\nGCN 08:04:36 UTC. \
                GCN 44068 quotes:\nZTFone is a candidate.\n\
                GCN 44068 quotes:\nZTFone is a candidate.\n\nZTFthree is a candidate.";
        let result = store.import_circular(at()?, &file(body)?, None)?;
        assert_eq!(result.status, Status::Published);
        let view = store.cases(
            result
                .revision
                .as_deref()
                .ok_or("missing published revision")?,
            at()?,
        )?;
        let targets = |kind: &str| {
            view.reports[0]
                .claims
                .iter()
                .filter(|claim| claim.kind == kind)
                .map(|claim| claim.target.as_deref())
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| format!("{kind} claim without a target"))
        };
        assert_eq!(targets("proposed")?, ["ZTFone", "ZTFthree"]);
        assert_eq!(targets("denied")?, ["ZTFtwo"]);
        assert_eq!(
            targets("reference")?,
            [
                "44068", "44075", "44084", "123", "456", "789", "0008", "09", "10", "11", "12",
                "13", "14", "15", "16", "18", "19", "21", "22", "23", "24", "25", "26", "27", "28",
                "29", "31", "32", "33", "42", "43", "40", "41", "44", "45", "46", "47", "48", "49",
                "50", "51", "17", "34", "35", "36", "37", "38", "39"
            ]
        );
        assert_eq!(targets("event")?, ["GRB261216B"]);
        Ok(())
    })
}

// Synthetic names and scopes. A group is mutable enrichment, never the
// subject of a claim or a substitute for missing event evidence.
#[test]
fn exact_scoped_names_and_trigger_digits_remain_distinct() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let body = "GRB261216A. EP261216a. EP261216A. WXT trigger 001. WXT trigger 1. \
        SVOM/ECLAIRs trigger ID 001. Other/WXT trigger 222. Trigger 88. EP 261216a. \
        WXT trigger at 1234. WXT trigger ID 12:30:18 UTC. WXT trigger at 01:23:45 UTC.";
        let result = store.import_circular(at()?, &file(body)?, Some("00031"))?;
        let view = store.cases(
            result
                .revision
                .as_deref()
                .ok_or("missing published revision")?,
            at()?,
        )?;
        let report = &view.reports[0];
        assert_eq!(report.number, "00031");
        let keys = |kind| {
            report
                .claims
                .iter()
                .filter(|r| r.kind == kind)
                .map(|r| r.target.as_deref())
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| format!("{kind} claim without a target"))
        };
        assert_eq!(
            keys("event")?,
            ["GRB261216B", "GRB261216A", "EP261216a", "EP261216A"]
        );
        assert_eq!(
            keys("trigger-id")?,
            [
                "Einstein Probe/WXT/001",
                "Einstein Probe/WXT/1",
                "SVOM/ECLAIRs/001"
            ]
        );
        assert_eq!(
            report
                .claims
                .iter()
                .filter(|r| r.kind == "trigger")
                .map(|r| r.passage.text.as_str())
                .collect::<Vec<_>>(),
            ["WXT trigger at 01:23:45 UTC"]
        );
        Ok(())
    })
}

#[test]
fn original_reporting_clauses_keep_units_uncertainty_and_utf8_context() -> TestResult {
    // Attributed paraphrases, not original publication offsets. Source
    // paragraphs: GCN 44075, FXT ground analysis, and GCN 44084,
    // identification and photometry. Prefix and instrument controls synthetic.
    let body = "Étoile 🔭. FXT located the source at RA 149.9287 deg, Dec +0.4177 deg (J2000), radius about 10 arcsec at 90% confidence. \
        WXT RA 150.1°, Dec -0.5° (J2000), radius 3′. \
        ZTF26aaonmha is a candidate. On 2026-03-22 at 07:35:25 it measured g = 19.7 ± 0.2 mag. \
        The earlier r exposure gave only a limit of 19.6 mag. Rubin warning: possible artefact.";
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let bytes = String::from_utf8(file(body)?)?.replace("±", "\\u00b1");
        let result = store.import_circular(at()?, bytes.as_bytes(), None)?;
        let view = store.cases(
            result
                .revision
                .as_deref()
                .ok_or("missing published revision")?,
            at()?,
        )?;
        let claims = &view.reports[0].claims;
        for claim in claims {
            for span in std::iter::once(&claim.passage).chain(&claim.context) {
                let field = if span.field == "body" {
                    body
                } else {
                    "GRB 261216B"
                };
                assert_eq!(field.get(span.start..span.end), Some(span.text.as_str()));
            }
        }
        let coords: Vec<_> = claims.iter().filter(|r| r.kind == "position").collect();
        assert_eq!(coords.len(), 2);
        assert_eq!(coords[0].passage.start, "Étoile 🔭. ".len());
        assert_eq!(coords[0].target.as_deref(), Some("Einstein Probe/FXT"));
        assert_eq!(
            coords[0]
                .context
                .iter()
                .map(|s| s.text.as_str())
                .collect::<Vec<_>>(),
            [
                "FXT",
                "RA 149.9287 deg, Dec +0.4177 deg",
                "J2000",
                "radius about 10 arcsec at 90% confidence"
            ]
        );
        assert_eq!(
            json!(coords[0].detail),
            json!({
                "raDeg":149.9287,"decDeg":0.4177,"frame":"J2000",
                "radiusArcsec":10.0,"approximate":true,"confidencePercent":90.0
            })
        );
        assert_eq!(json!(coords[1].detail)["radiusArcsec"], 180.0);
        let read = |kind| {
            claims
                .iter()
                .find(|r| r.kind == kind)
                .ok_or_else(|| format!("missing {kind} claim"))
        };
        let measurement = read("measurement")?;
        assert_eq!(measurement.context[0].text, "ZTF26aaonmha");
        assert_eq!(
            measurement.passage.text,
            "On 2026-03-22 at 07:35:25 it measured g = 19.7 ± 0.2 mag"
        );
        assert_eq!(
            json!(measurement.detail),
            json!({
                "band":"g","mag":19.7,"sigmaMag":0.2,"date":"2026-03-22","time":"07:35:25","scale":null
            })
        );
        assert_eq!(
            json!(read("upper-limit")?.detail),
            json!({
                "band":"r","mag":19.6,"sigmaMag":null,"date":null,"time":null,"scale":null
            })
        );
        assert_eq!(read("caution")?.target.as_deref(), Some("Rubin"));
        Ok(())
    })
}

#[test]
fn ambiguity_and_unsupported_measurements_remain_unresolved() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let body = "FXT RA 1 deg, Dec 1 deg, radius 2 pixels. FXT RA 361 deg, Dec 1 deg, radius 2 arcsec. \
        FXT RA 1 deg, Dec 2 deg, radius 180.0000000000000001 deg. \
        FXT RA 1 deg, Dec 2 deg, radius 10800.0000000000000001 arcmin. \
        FXT RA 1 deg, Dec 2 deg, radius 648000.0000000000000001 arcsec. \
        FXT RA 1 deg, Dec 2 deg/s. FXT RA 1 deg, Dec 2 deg (B1950), J2000 unavailable. \
        FXT RA 1 deg, Dec -90.0000000000000001 deg, radius 2 arcsec. WXT radius 1 arcsec FXT. \
        FXT and WXT RA 1 deg, Dec 1 deg, radius 2 arcsec. FXT RA 1 deg, Dec 1 deg, radius 2 arcsec or 8 arcsec. \
        ZTFone and ZTFtwo are candidates. On 2026-03-22 at 07:35:25 it measured g = 19.7 mag. \
        ZTFone is a candidate. ZTFtwo is a candidate. On 2026-03-22 at 07:35:25 it measured g = 19.7 mag. \
        We plan to observe ZTFthree. On 2026-03-22 at 07:35:25 it measured g = 19.7 mag. \
        On 2026-02-29 at 07:35:25 ZTFfour measured g = 19.7 mag. \
        \"Quoted report. ZTFfive is a candidate.\"
        FXT RA 10 deg, Dec 30 deg. Radius 1 arcsec. WXT. \
        FXT RA 1 deg, Dec 2 deg, radius 180.0000 deg.";
        let result = store.import_circular(at()?, &file(body)?, None)?;
        let view = store.cases(
            result
                .revision
                .as_deref()
                .ok_or("missing published revision")?,
            at()?,
        )?;
        let claims = &view.reports[0].claims;
        let positions: Vec<_> = claims.iter().filter(|r| r.kind == "position").collect();
        assert_eq!(positions.len(), 2);
        assert_eq!(json!(positions[1].detail)["radiusArcsec"], 648000.0);
        assert_eq!(
            json!(positions[0].detail)["radiusArcsec"],
            serde_json::Value::Null
        );
        assert_eq!(claims.iter().filter(|r| r.kind == "proposed").count(), 2);
        assert!(
            !claims
                .iter()
                .any(|r| matches!(r.kind, "measurement" | "upper-limit" | "denied"))
        );
        assert!(
            claims
                .iter()
                .any(|r| r.kind == "unresolved" && r.passage.text.contains("pixels"))
        );
        Ok(())
    })
}

#[test]
fn rejected_receipts_are_durable_bounded_and_do_not_advance_the_pointer() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let good = store.import_circular(at()?, &file("Control")?, None)?;
        let oversized = vec![b' '; replay_evidence::app::MAX_DATA_BYTES + 1];
        let repeated = file(&"GCN 1. FXT. ".repeat(600))?;
        let failures: &[(&[u8], Option<&str>, &str)] = &[
            (b"", None, "Empty"),
            (&oversized, None, "TooLarge"),
            (&repeated, None, "TooLarge"),
            (b"[]", None, "InvalidEvidence"),
            (b"{}", Some("1"), "InvalidCircularId"),
            (br#"{"circularId":1e2}"#, None, "InvalidCircularId"),
            (br#"{"circularId":3.0}"#, None, "InvalidCircularId"),
            (
                br#"{"circularId":1,"c\u0069rcularId":"2"}"#,
                None,
                "InvalidEvidence",
            ),
            (
                br#"{"circularId":1,"extra":[{"k":"secret","k":1}]}"#,
                None,
                "InvalidEvidence",
            ),
            (
                br#"{"circularId":1,"extra":"\uD800"}"#,
                None,
                "InvalidEvidence",
            ),
            (
                br#"{"circularId":1,"body":{"secret":"private"}}"#,
                None,
                "InvalidBody",
            ),
            (br#"{"circularId":1,"version":-1}"#, None, "InvalidVersion"),
            (
                br#"{"circularId":1,"editedOn":1,"createdOn":2}"#,
                None,
                "InvalidEditedOn",
            ),
            (
                br#"{"circularId":1,"createdOn":"1774153952742"}"#,
                None,
                "InvalidCreatedOn",
            ),
            (br#"{"circularId":"001"}"#, Some("1"), "WrongIdentity"),
            (
                br#"{"circularId":"../../secret"}"#,
                None,
                "InvalidCircularId",
            ),
            (
                b"{\"circularId\":1,\"secret\":\"\xff\"}",
                None,
                "InvalidEvidence",
            ),
        ];
        let mut receipts = vec![];
        for &(bytes, requested, code) in failures {
            let result = store.import_circular(at()?, bytes, requested)?;
            assert_eq!(result.status, Status::Rejected(code.into()));
            assert!(result.number.is_none() && result.revision.is_none());
            receipts.push((result.receipt, result.status));
        }
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        assert_eq!(store.resume()?, good.revision);
        for (id, status) in receipts {
            assert_eq!(store.status(&id)?, status);
        }
        Ok(())
    })
}

#[test]
fn incomplete_or_unsupported_publications_preserve_only_usable_claims() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let missing = br#"{"circularId":3367316265315015017123456789,"format":"text/plain","subject":"EP260321a","body":"","privateToken":"secret"}"#;
        let first = store.import_circular(at()?, missing, None)?;
        assert_eq!(
            first.number.as_deref(),
            Some("3367316265315015017123456789")
        );
        let html = br#"{"circularId":"00031","format":"text/html","body":"ZTFtest is a candidate.","subject":"<script>inert</script>","eventId":"GRB 261216B","version":"0002"}"#;
        let second = store.import_circular(at()?, html, None)?;
        let view = store.cases(
            second
                .revision
                .as_deref()
                .ok_or("missing published revision")?,
            at()?,
        )?;
        let report = view
            .reports
            .iter()
            .find(|r| Some(r.number.as_str()) == first.number.as_deref())
            .ok_or("missing first report")?;
        assert!(
            report.version.is_none() && report.created_on.is_none() && report.edited_on.is_none()
        );
        assert_eq!(report.claims.len(), 1);
        assert_eq!(report.claims[0].kind, "event");
        let gaps = report.gaps.join(" ");
        for reason in [
            "$.body",
            "$.eventId",
            "$.version",
            "$.createdOn",
            "$.editedOn",
            "unrecognized field",
        ] {
            assert!(gaps.contains(reason));
        }
        assert!(!gaps.contains("secret") && !gaps.contains("privateToken"));
        let other = view
            .reports
            .iter()
            .find(|r| r.number == "00031")
            .ok_or("missing HTML report 00031")?;
        assert_eq!(other.version.as_deref(), Some("0002"));
        assert_eq!(other.subject.as_deref(), Some("<script>inert</script>"));
        assert!(other.claims.is_empty());
        assert!(other.gaps.iter().any(|g| g.contains("$.format")));
        Ok(())
    })
}

#[test]
fn restart_replays_only_the_received_prefix_and_keeps_mismatched_clocks_separate() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let later = at()? + chrono::TimeDelta::milliseconds(1);
        // Synthetic wrappers. Trigger times paraphrase the disagreement in the
        // GCN 44068 and 44075 WXT paragraphs. Provider creation example: 44075.
        let first = br#"{"circularId":99,"version":2,"createdOn":1774153952742,"format":"text/plain","subject":"EP260321a","body":"WXT trigger 12:30:18 UTC."}"#;
        let repeated = br#"{"eventId":"another group","subject":"EP260321a","format":"text/plain","body":"WXT trigger 12:30:18 UTC.","version":"2","createdOn":1774153952742,"circularId":"99"}"#;
        let other = br#"{"subject":"EP260321a","format":"text/plain","body":"WXT trigger 12:23:07 on March 21.","circularId":100}"#;
        let changed = br#"{"circularId":99,"version":2,"createdOn":1774153952742,"format":"text/plain","subject":"EP260321a","body":"WXT trigger 12:30:19 UTC."}"#;
        let first_rev = store
            .import_circular(at()?, first, None)?
            .revision
            .ok_or("no revision for the first report")?;
        let prefix = store.cases(&first_rev, at()?)?;
        assert_eq!(
            prefix.reports[0].created_on,
            Some("2026-03-22T04:32:32.742Z".parse::<UtcTime>()?)
        );
        assert_eq!(prefix.reports[0].version.as_deref(), Some("2"));
        assert!(prefix.reports[0].edited_on.is_none());
        assert!(prefix.trigger_discrepancies.is_empty());
        let again = store
            .import_circular(later, repeated, None)?
            .revision
            .ok_or("no revision for the repeated report")?;
        assert_eq!(store.cases(&again, later)?.reports, prefix.reports);
        let disagreement = store
            .import_circular(later, other, Some("100"))?
            .revision
            .ok_or("no revision for the conflicting report")?;
        let warning = ["EP260321a · Einstein Probe/WXT (reported clocks, scale unknown)"];
        assert_eq!(
            store.cases(&disagreement, later)?.trigger_discrepancies,
            warning
        );
        let rev = store
            .import_circular(later, changed, None)?
            .revision
            .ok_or("no revision for the changed report")?;
        drop(store);
        let mut store = SqliteStore::open(dir, Circulars)?;
        assert_eq!(store.resume()?.as_deref(), Some(rev.as_str()));
        assert_eq!(store.cases(&first_rev, later)?.reports, prefix.reports);
        assert_eq!(store.cases(&rev, at()?)?, prefix);
        let future = store.read(&rev, later)?;
        assert_eq!(
            Circulars.evaluate(&future, at()?)?.evaluation,
            json!(prefix)
        );
        assert!(
            store
                .cases(&rev, at()? - chrono::TimeDelta::nanoseconds(1))?
                .reports
                .is_empty()
        );
        let full = store.cases(&rev, later)?;
        assert_eq!(full.reports.len(), 3);
        let evidence = store.receipt_evidence(&rev, later, &[])?;
        assert_eq!(evidence.circulars().len(), full.reports.len());
        for report in &full.reports {
            let edition = evidence
                .circulars()
                .get(&report.payload_sha256)
                .ok_or("lost variant")?;
            assert!(edition.public_capture.is_none() && edition.release.is_none());
            let first = edition.received().ok_or("missing first receipt")?;
            let expected = report.receipt().ok_or("missing case receipt")?;
            assert_eq!(first.received_at, expected.received_at);
            assert_eq!(first.sha256, expected.sha256);
        }
        assert_eq!(
            store.receipt_evidence(&rev, at()?, &[])?.circulars().len(),
            1
        );
        assert_eq!(full.trigger_discrepancies, warning);
        assert_eq!(
            full.reports.iter().filter(|r| r.has_alternatives).count(),
            2
        );
        assert_eq!(store.published_run(&rev)?, json!(full));
        let expired = "2027-06-28T00:00:00Z".parse()?;
        assert!(store.cases(&rev, expired).is_err());
        assert!(matches!(
            store.receipt_evidence(&rev, expired, &[]),
            Err(StoreError::InvalidRecord)
        ));
        assert!(store.reconciled_cases(&rev, expired).is_err());
        assert_eq!(store.read(&rev, expired)?.len(), future.len());
        let earlier = store
            .import_circular("1971-12-31T23:59:59Z".parse()?, first, None)?
            .revision
            .ok_or("lost raw receipt")?;
        assert!(store.cases(&earlier, later).is_err());
        assert!(matches!(
            store.receipt_evidence(&earlier, later, &[]),
            Err(StoreError::Unavailable)
        ));
        assert_eq!(store.read(&earlier, later)?.len(), future.len() + 1);
        assert_eq!(store.published_run(&rev)?, json!(full));
        assert!(matches!(
            store.cases("missing", at()?),
            Err(replay_evidence::app::StoreError::UnknownRevision)
        ));
        assert!(matches!(
            SqliteStore::open(dir, replay_evidence::app::Frozen),
            Err(replay_evidence::app::StoreError::DifferentProfile)
        ));
        Ok(())
    })
}

#[test]
fn explicitly_scoped_triggers_survive_other_events_in_separate_clauses() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        for (number, subject, body) in [
            (
                1,
                "EP260321a",
                "EP260321a WXT trigger 12:30:18 UTC. GRB 261216B.",
            ),
            (2, "EP260321a", "EP260321a WXT trigger 12:23:07 UTC."),
            (3, "EP260321a", "GRB 261216B WXT trigger 01:00:00 UTC."),
            (4, "GRB 261216C", "WXT trigger 01:00:00 UTC."),
            // Neither a missing nor an ambiguous subject can supply another clock for B or C.
            (5, "No event", "WXT trigger 02:00:00 UTC."),
            (6, "GRB 261216B. GRB 261216C.", "WXT trigger 03:00:00 UTC."),
        ] {
            let report =
                json!({"circularId":number,"format":"text/plain","subject":subject,"body":body});
            let result = store.import_circular(at()?, report.to_string().as_bytes(), None);
            assert_eq!(
                result.map(|import| import.status),
                Ok(Status::Published),
                "Circular {number}"
            );
        }
        let rev = store.latest()?.ok_or("missing latest revision")?;
        assert_eq!(
            store.cases(&rev, at()?)?.trigger_discrepancies,
            ["EP260321a · Einstein Probe/WXT"]
        );
        Ok(())
    })
}

#[test]
fn trigger_day_disagreement_requires_different_reported_components() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        for (number, suffix) in [
            (1, ""),
            (2, " on March 21"),
            (3, " on 2026-03-21"),
            (4, " on 2026-03-22"),
        ] {
            let report = json!({"circularId":number,"format":"text/plain","subject":"EP260321a",
            "body":format!("WXT trigger 12:30:18 UTC{suffix}.")});
            let rev = store
                .import_circular(at()?, report.to_string().as_bytes(), None)?
                .revision
                .ok_or("missing trigger report revision")?;
            let view = store.cases(&rev, at()?)?;
            if number < 4 {
                assert!(view.trigger_discrepancies.is_empty());
            } else {
                assert_eq!(
                    view.trigger_discrepancies,
                    ["EP260321a · Einstein Probe/WXT"]
                );
            }
        }
        Ok(())
    })
}

#[test]
fn repeated_blobs_charge_every_delivery_and_do_not_block_a_smaller_retry() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let mut bytes = file("Single publication")?;
        bytes.resize(5 * 1024 * 1024, b' ');
        let delivery = Delivery {
            received_at: at()?,
            request: Request::Circular("00031".into()),
            bytes: &bytes,
        };
        for i in 0..6 {
            store.capture(&format!("repeat-{i}"), &delivery, Retention::Local)?;
        }
        let base = store
            .resume()?
            .ok_or("no revision after repeated captures")?;
        store.capture("over", &delivery, Retention::Local)?;
        assert_eq!(store.resume()?.as_ref(), Some(&base));
        assert_eq!(
            store.status("over")?,
            Status::Rejected("EvaluationTooLarge".into())
        );
        let exact = store
            .import_circular(at()?, &bytes[..2 * 1024 * 1024], None)?
            .revision
            .ok_or("no revision at the replay limit")?;
        let inputs = store.read(&exact, at()?)?;
        assert_eq!(inputs.len(), 7);
        // A changed file now pushes the pinned set over the replay cap. The
        // size check must fail before reading or hashing that damaged payload.
        let small = inputs
            .iter()
            .find(|i| i.bytes.len() == 2 * 1024 * 1024)
            .ok_or("missing 2 MiB publication at the replay limit")?;
        std::fs::write(
            dir.join("blobs").join(&small.sha256),
            &bytes[..2 * 1024 * 1024 + 1],
        )?;
        assert!(matches!(
            store.read(&exact, at()?),
            Err(StoreError::EvaluationTooLarge)
        ));
        Ok(())
    })
}

#[test]
fn receipt_limit_counts_repetitions_even_for_tiny_publications() -> TestResult {
    with_scratch(|dir| {
        let mut store = SqliteStore::open(dir, Circulars)?;
        let bytes = file("Repeated")?;
        let rev = store
            .import_circular(at()?, &bytes, None)?
            .revision
            .ok_or("no revision for the initial receipt")?;
        // Seed a pinned prefix with identical receipts in one transaction
        // instead of thousands of separate synchronous file publications.
        let db = rusqlite::Connection::open(dir.join("evidence.sqlite3"))?;
        db.execute_batch(
            "BEGIN;
        WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<4095)
        INSERT INTO receipts
        SELECT 'copy-'||i,provider,request,received_at,sha256,retention,state,rejection
        FROM n CROSS JOIN receipts;
        INSERT INTO deliveries SELECT r.operation,d.document,d.version,r.received_at
        FROM receipts r CROSS JOIN deliveries d WHERE r.operation LIKE 'copy-%';
        INSERT INTO contexts SELECT r.operation,c.detail
        FROM receipts r CROSS JOIN contexts c WHERE r.operation LIKE 'copy-%';
        INSERT INTO members SELECT revision,r.operation
        FROM receipts r CROSS JOIN publication WHERE r.operation LIKE 'copy-%';
        COMMIT;",
        )?;
        drop(db);
        assert_eq!(store.read(&rev, at()?)?.len(), 4096);
        let excess = store.import_circular(at()?, &bytes, None)?;
        assert_eq!(excess.status, Status::Rejected("EvaluationTooLarge".into()));
        assert_eq!(store.latest()?.as_ref(), Some(&rev));
        Ok(())
    })
}
