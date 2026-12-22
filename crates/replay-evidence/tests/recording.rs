use replay_evidence::adapters::recording::{compare, replay};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::process::Command;

type Test = Result<(), Box<dyn std::error::Error>>;

const CONTROL: &[u8] = include_bytes!("../../../fixtures/recording-synthetic.json");
const POLLING: &[u8] = include_bytes!("../../../fixtures/polling-synthetic.json");
const WXT: &str = "gcn.notices.einstein_probe.wxt.alert";
const CIRCULAR: &str = "gcn.circulars";
const AT: &str = "2025-01-02T03:04:01Z";
const SCHEMA: &str =
    "https://gcn.nasa.gov/schema/v4.1.0/gcn/notices/einstein_probe/wxt/alert.schema.json";

fn encode<T: Serialize>(records: &[T]) -> serde_json::Result<Vec<u8>> {
    #[derive(Serialize)]
    struct Recording<'a, T> {
        mode: &'static str,
        records: &'a [T],
    }
    serde_json::to_vec(&Recording {
        mode: "strict-received",
        records,
    })
}

fn real(records: &[Value]) -> Result<Value, Box<dyn std::error::Error>> {
    let bytes = encode(records)?;
    Ok(serde_json::from_slice(&replay(&bytes, None)?)?)
}

fn archive(polls: &[Value]) -> serde_json::Result<Vec<u8>> {
    #[derive(Serialize)]
    struct Archive<'a> {
        mode: &'static str,
        polls: &'a [Value],
    }
    serde_json::to_vec(&Archive {
        mode: "strict-received",
        polls,
    })
}

fn notice(extra: &str) -> String {
    format!(r#"{{"$schema":"{SCHEMA}","instrument":"WXT",{extra}}}"#)
}

#[test]
fn cli_sweeps_the_control_without_erasing_reconnect_history() -> Test {
    let run = Command::new(env!("CARGO_BIN_EXE_recording"))
        .arg("../../fixtures/recording-synthetic.json")
        .output()?;
    assert!(run.status.success() && run.stderr.is_empty());
    let result: Value = serde_json::from_slice(&run.stdout)?;
    assert_eq!(result["mode"], "synthetic-strict-received");
    let batches = result["batches"].as_array().ok_or("missing batches")?;
    let editions = result["editions"].as_array().ok_or("missing editions")?;
    assert_eq!(batches.len(), 7);
    assert_eq!(batches[0]["at"], AT);
    assert_eq!(batches[0]["events"].as_array().map(Vec::len), Some(2));
    assert_eq!(editions.len(), 4);
    assert_eq!(editions[0]["topic"], CIRCULAR);
    assert_eq!(editions[1]["topic"], WXT);
    assert_eq!(editions[0]["id"], "0007000000000000000000003");
    assert_eq!(editions[0]["id"], editions[1]["id"]);
    assert_eq!(editions[1]["source"]["triggerTime"], "2025-01-02T03:00:00Z");
    assert_eq!(
        editions[1]["source"]["position"],
        json!({
            "frame":"ICRS","raDeg":77.25,"decDeg":-23.5,"radiusArcsec":450.0
        })
    );
    assert_eq!(editions[2]["version"], "2");
    assert_eq!(editions[2]["firstAt"], "2025-01-02T03:04:05Z");
    assert_eq!(
        editions
            .iter()
            .map(|e| e["hasAlternatives"].as_bool())
            .collect::<Option<Vec<_>>>(),
        Some(vec![false, true, false, true])
    );
    let event = |index: usize| &batches[index]["events"][0];
    assert_eq!(event(1)["event"], "disconnect");
    assert_eq!(event(2)["event"], "processed");
    assert_eq!(event(2)["delivery"], batches[0]["events"][1]["delivery"]);
    assert_eq!(event(3)["event"], "reconnect");
    assert_eq!(event(4)["gapBefore"], json!({"from":"42","through":"43"}));
    assert_eq!(event(5)["status"], "duplicate");
    assert_eq!(event(5)["edition"], batches[0]["events"][1]["edition"]);
    assert_eq!(event(5)["sha256"], batches[0]["events"][1]["sha256"]);
    assert_eq!(event(6)["gapBefore"], Value::Null);
    Ok(())
}

#[test]
fn cli_compares_first_receipts_and_keeps_each_history_at_the_cutoff() -> Test {
    let run = |cutoff: &str| -> Result<Value, Box<dyn std::error::Error>> {
        let output = Command::new(env!("CARGO_BIN_EXE_recording"))
            .args([
                "--compare",
                "../../fixtures/recording-synthetic.json",
                "../../fixtures/polling-synthetic.json",
                cutoff,
            ])
            .output()?;
        assert!(output.status.success() && output.stderr.is_empty());
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    let before = run("2025-01-02T03:04:05Z")?;
    assert_eq!(before["mode"], "synthetic-strict-received");
    let archive = &before["archive"];
    assert_eq!(archive[0]["status"], "empty");
    assert_eq!(archive[1]["status"], "failed");
    assert_eq!(archive[2]["status"], "partial");
    assert_eq!(archive[3]["messages"].as_array().map(Vec::len), Some(2));
    assert_eq!(archive[3]["hasMore"], true);
    assert_eq!(archive[4]["status"], "pending");
    assert!(archive[4].get("at").is_none());
    assert_eq!(before["recording"][1]["events"][0]["event"], "disconnect");
    assert_eq!(
        before["recording"][4]["events"][0]["gapBefore"],
        json!({"from":"42","through":"43"})
    );
    let unmatched = before["unmatched"].as_array().ok_or("missing unmatched")?;
    assert_eq!(unmatched.len(), 1);
    assert_eq!(unmatched[0]["topic"], CIRCULAR);
    assert_eq!(unmatched[0]["recordingAt"], AT);
    assert_eq!(unmatched[0].get("archiveAt"), Some(&Value::Null));
    let after = run("2025-01-02T03:04:07Z")?;
    for (view, count) in [(&before, 2), (&after, 3)] {
        let latencies = view["latencies"].as_array().ok_or("missing latencies")?;
        assert_eq!(latencies.len(), count);
        for (version, ns) in [("1", "3000000000"), ("2", "-1000000000")] {
            let pair = latencies
                .iter()
                .find(|row| row["topic"] == WXT && row["version"] == version)
                .ok_or("missing WXT pair")?;
            assert_eq!(pair["archiveMinusRecordingNs"], ns);
            assert_eq!(pair["archiveAt"], "2025-01-02T03:04:04Z");
        }
        assert_eq!(view["archive"][1]["status"], "failed");
    }
    assert_eq!(after["unmatched"][0]["topic"], WXT);
    assert_eq!(after["unmatched"][0]["hasAlternatives"], true);
    assert_eq!(after["archive"][4]["status"], "success");
    Ok(())
}

#[test]
fn replacing_or_removing_the_entire_future_preserves_every_cold_prefix() -> Test {
    for s in 0..=7 {
        let cutoff = format!("2025-01-02T03:04:0{s}Z");
        let view = replay(CONTROL, Some(&cutoff))?;
        let comparison = compare(CONTROL, POLLING, Some(&cutoff))?;
        for remove in [false, true] {
            let mut input: Value = serde_json::from_slice(CONTROL)?;
            let records = input["records"].as_array_mut().ok_or("missing records")?;
            for row in records.iter_mut() {
                if row["scheduledAt"].as_str() > Some(&cutoff) {
                    row["payload"] = json!("broken, future bytes");
                    row["partition"] = json!(-10);
                } else if row["processedAt"].as_str() > Some(&cutoff) {
                    row["processedAt"] = if remove {
                        Value::Null
                    } else {
                        json!("2025-02-01T00:00:00Z")
                    };
                }
            }
            if remove {
                records.retain(|row| row["scheduledAt"].as_str() <= Some(&cutoff));
            }
            let recording = serde_json::to_vec(&input)?;
            assert_eq!(view, replay(&recording, Some(&cutoff))?);
            let mut other: Value = serde_json::from_slice(POLLING)?;
            let polls = other["polls"].as_array_mut().ok_or("missing polls")?;
            if remove {
                polls.retain(|p| p["requestedAt"].as_str() <= Some(&cutoff));
            }
            for poll in polls {
                if poll["requestedAt"].as_str() > Some(&cutoff) {
                    poll["topic"] = json!("invalid");
                    poll["result"] = Value::Null;
                } else if poll["result"]["scheduledAt"].as_str() > Some(&cutoff) {
                    if remove {
                        poll.as_object_mut()
                            .ok_or("missing request")?
                            .remove("result");
                    } else {
                        poll["result"] =
                            json!({"scheduledAt":"2026-01-01T00:00:00Z","status":"unknown"});
                    }
                }
            }
            assert_eq!(
                comparison,
                compare(&recording, &serde_json::to_vec(&other)?, Some(&cutoff))?
            );
        }
        let visible: Value = serde_json::from_slice(&view)?;
        assert_eq!(visible["batches"].as_array().map(Vec::len), Some(s));
        if (1..7).contains(&s) {
            assert_eq!(visible["editions"][1]["hasAlternatives"], false);
        }
    }
    // Keep malformed duplicate keys intact. A parsed JSON value loses them.
    let prefix = r#"{"mode":"strict-received","records":[{"receivedAt":"2025-01-02T03:04:01Z","topic":"gcn.circulars","payload":"{\"circularId\":31}"}"#;
    let early = replay(format!("{prefix}]}}").as_bytes(), Some(AT))?;
    let with_later = |extra: &str| {
        format!(
            r#"{prefix},{{"topic":"gcn.circulars","payload":"{{}}",{extra},"receivedAt":"2025-01-02T03:04:02Z"}}]}}"#
        )
    };
    for field in [
        r#""payload":"[]""#,
        r#""\ud801":null"#,
        &format!(r#""{}":null"#, "a".repeat(257)),
    ] {
        let input = with_later(field);
        assert_eq!(early, replay(input.as_bytes(), Some(AT))?);
        assert!(replay(input.as_bytes(), None).is_err());
    }
    for clock in [
        r#""receivedAt":"2025-01-02T03:04:03Z""#,
        r#""received\u0041t":"2025-01-02T03:04:03Z""#,
        r#""scheduledAt":"2025-01-02T03:04:03Z""#,
    ] {
        assert!(replay(with_later(clock).as_bytes(), Some(AT)).is_err());
    }
    let stream = encode::<Value>(&[])?;
    let pending = r#"{"mode":"strict-received","polls":[{"topic":"gcn.circulars","scope":"page","page":1,"requestedAt":"2025-01-02T03:04:01Z""#;
    let selected = compare(&stream, format!("{pending}}}]}}").as_bytes(), Some(AT))?;
    let later = format!(
        r#"{pending},"result":{{"status":"empty","status":"failed","receivedAt":"2025-01-02T03:04:02Z"}}}}]}}"#
    );
    assert_eq!(selected, compare(&stream, later.as_bytes(), Some(AT))?);
    assert!(compare(&stream, later.as_bytes(), None).is_err());
    let ambiguous = format!(r#"{pending},"requested\u0041t":"2025-01-02T03:04:02Z"}}]}}"#);
    assert!(compare(&stream, ambiguous.as_bytes(), Some(AT)).is_err());
    Ok(())
}

#[test]
fn comparison_keeps_versions_and_conflicting_publications_separate_across_the_leap() -> Test {
    let start = "2016-12-31T23:59:58Z";
    let first = "2016-12-31T23:59:59.000000001Z";
    let end = "2017-01-01T00:00:00Z";
    let exact = r#"{"circularId":"003","version":"2","body":"Same","eventId":"A"}"#;
    let other = r#"{"circularId":"003","version":"2","body":"Different"}"#;
    let absent = r#"{"circularId":"003","body":"Same"}"#;
    let stream = encode(&[
        json!({"topic":CIRCULAR,"receivedAt":end,"payload":exact}),
        json!({"topic":CIRCULAR,"receivedAt":first,"brokerAt":start,"processedAt":end,"payload":exact}),
        json!({"topic":CIRCULAR,"receivedAt":first,"payload":absent}),
        json!({"topic":WXT,"receivedAt":start,"payload":exact}),
    ])?;
    let poll = |at: &str, payload: &str| {
        json!({"requestedAt":start,"topic":CIRCULAR,
        "scope":"document","id":"003","result":{"receivedAt":at,"status":"success","payloads":[payload]}})
    };
    let wrapped = r#"{"body":"Same","eventId":"B","circularId":"003","version":2}"#;
    let polls = archive(&[
        poll("2017-01-01T00:01:00Z", exact),
        poll(first, other),
        poll(end, wrapped),
        poll(first, r#"{"circularId":"003","version":"1","body":"Same"}"#),
    ])?;
    let view: Value = serde_json::from_slice(&compare(&stream, &polls, None)?)?;
    let matched = view["latencies"].as_array().ok_or("missing latencies")?;
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0]["version"], "2");
    assert_eq!(matched[0]["hasAlternatives"], true);
    assert_eq!(matched[0]["archiveMinusRecordingNs"], "1999999999");
    assert_eq!(matched[0]["archiveAt"], end);
    assert_eq!(matched[0]["recordingAt"], first);
    let missing = view["unmatched"].as_array().ok_or("missing unmatched")?;
    assert_eq!(missing.len(), 3);
    assert!(
        missing.iter().any(|e| e["version"].is_null()
            && e["recordingAt"] == first
            && e["archiveAt"].is_null())
    );
    assert_eq!(
        missing
            .iter()
            .filter(|e| e["recordingAt"].is_null() && e["archiveAt"] == first)
            .count(),
        2
    );
    assert_eq!(view["recording"][0]["events"][0]["status"], "rejected");
    assert_eq!(
        view["archive"][2]["messages"][0]["sha256"],
        format!("{:x}", Sha256::digest(wrapped.as_bytes()))
    );
    Ok(())
}

#[test]
fn archive_acceptance_requires_the_requested_edition_even_with_a_matching_delivery() -> Test {
    let wxt = notice(r#""id":["003"],"record_number":1"#);
    for (topic, payload) in [
        (CIRCULAR, r#"{"circularId":"003","version":1}"#),
        (WXT, wxt.as_str()),
    ] {
        let stream = encode(&[json!({"topic":topic,"receivedAt":AT,"payload":payload})])?;
        let poll = |id: &str, version: &str, text: &str| {
            json!({
            "topic":topic, "scope":"document", "id":id,"version":version,"requestedAt":AT,
            "result":{"receivedAt":AT,"status":"success","payloads":[text]}})
        };
        let unknown = if topic == WXT {
            notice(r#""id":["003"]"#)
        } else {
            r#"{"circularId":"003"}"#.into()
        };
        let polls = archive(&[
            poll("3", "1", payload),
            poll("003", "01", payload),
            poll("003", "1", &unknown),
            poll("003", "1", "hidden text"),
            poll(
                "003",
                "1",
                if topic == WXT {
                    r#"{"circularId":"003","version":1}"#
                } else {
                    &wxt
                },
            ),
        ])?;
        let view: Value = serde_json::from_slice(&compare(&stream, &polls, None)?)?;
        assert_eq!(view["latencies"], json!([]));
        assert_eq!(view["unmatched"].as_array().map(Vec::len), Some(1));
        let audit = view["archive"].as_array().ok_or("missing audit")?;
        assert_eq!(audit.len(), 5);
        for request in audit {
            let message = &request["messages"][0];
            assert_eq!(message["status"], "rejected");
            assert!(message["reason"].is_string());
        }
        assert!(!view.to_string().contains("hidden text"));
        let valid = archive(&[poll("003", "1", payload)])?;
        let view: Value = serde_json::from_slice(&compare(&stream, &valid, Some(AT))?)?;
        assert_eq!(view["latencies"][0]["archiveMinusRecordingNs"], "0");
    }
    Ok(())
}

#[test]
fn poll_clocks_scope_and_response_shape_fail_closed() -> Test {
    let stream = encode::<Value>(&[])?;
    let page = json!({"topic":CIRCULAR, "scope":"page","page":1,"requestedAt":AT,
        "result":{"receivedAt":AT,"status":"success"}});
    let pages = archive(&[page])?;
    let view: Value = serde_json::from_slice(&compare(&stream, &pages, None)?)?;
    assert_eq!(view["latencies"], json!([]));
    assert_eq!(view["unmatched"], json!([]));
    assert!(compare(CONTROL, &pages, None).is_err());
    assert!(compare(&stream, POLLING, None).is_err());
    let valid = || {
        json!({"topic":CIRCULAR, "scope":"document","id":"1","requestedAt":AT,
        "result":{"receivedAt":AT,"status":"success","payloads":[r#"{"circularId":1}"#]}})
    };
    for (field, value) in [
        ("requestedAt", json!("2025-01-02T03:04:02Z")),
        ("requestedAt", Value::Null),
        ("id", json!("hidden text")),
        ("version", json!(-1)),
        ("topic", json!({"gcn.circulars":null})),
        ("scope", json!("archive")),
        ("result", json!({"scheduledAt":AT,"status":"empty"})),
    ] {
        let mut row = valid();
        row[field] = value;
        assert!(compare(&stream, &archive(&[row])?, None).is_err());
    }
    for (field, value) in [
        ("receivedAt", json!("2025-01-02T03:04:01-00:00")),
        ("receivedAt", Value::Null),
        ("receivedAt", json!("2025-01-02T03:04:01.0000000001Z")),
        ("scheduledAt", json!(AT)),
        ("status", json!("failed")),
        ("status", json!("partial")),
        ("payloads", json!([])),
        ("payloads", json!(["{}", "{}"])),
        ("payloads", json!([{}])),
    ] {
        let mut row = valid();
        row["result"][field] = value;
        assert!(compare(&stream, &archive(&[row])?, None).is_err());
    }
    Ok(())
}

#[test]
fn circulars_use_publication_identity_and_only_their_own_receipts() -> Test {
    let first =
        r#"{"circularId":"00031","id":12,"version":"2","body":"Synthetic","eventId":"Alpha"}"#;
    let wrapped = r#"{"body":"Synthetic","version":2,"circularId":"00031","eventId":"Beta"}"#;
    let records = [
        first,
        wrapped,
        r#"{"circularId":"00031","version":1,"body":"Synthetic"}"#,
        r#"{"circularId":"00031","version":2,"body":"Alternative"}"#,
        r#"{"circularId":"00031","editedOn":1555000000000}"#,
        r#"{"circularId":"00031","editedOn":1555000000001}"#,
        r#"{"circularId":"00031"}"#,
        r#"{"circularId":"00031","instrument":"WXT"}"#,
    ]
    .map(|payload| json!({"receivedAt":AT,"topic":CIRCULAR,"payload":payload}));
    let view = real(&records)?;
    assert_eq!(view["mode"], "strict-received");
    let events = view["batches"][0]["events"]
        .as_array()
        .ok_or("missing events")?;
    let editions = view["editions"].as_array().ok_or("missing editions")?;
    assert_eq!(editions.len(), 6);
    assert_ne!(events[0]["sha256"], events[1]["sha256"]);
    assert_eq!(events[0]["edition"], events[1]["edition"]);
    assert_eq!(events[1]["status"], "duplicate");
    for (extra, plain) in [(0, 1), (7, 6)] {
        let gaps = |i: usize| {
            events[i]["gaps"]
                .as_array()
                .map(Vec::len)
                .ok_or("missing gaps")
        };
        assert_eq!(events[extra]["edition"], events[plain]["edition"]);
        assert_eq!(gaps(extra)?, gaps(plain)? + 1);
    }
    assert_eq!(editions[0]["version"], "2");
    assert_eq!(editions[1]["version"], "1");
    assert_eq!(editions[0]["hasAlternatives"], true);
    assert_eq!(editions[2]["hasAlternatives"], true);
    assert!(
        editions[3..]
            .iter()
            .all(|e| e["hasAlternatives"] == false && e["version"].is_null())
    );
    assert_eq!(editions[3]["firstAt"], AT);
    assert!(events[6]["gaps"].as_array().is_some_and(|g| !g.is_empty()));
    Ok(())
}

#[test]
fn wxt_preserves_tokens_and_unordered_alternatives_without_inventing_defaults() -> Test {
    let a = notice(r#""id":[999999999999999999999999999999999],"ra":360,"dec":90"#);
    let b = notice(r#""dec":90, "ra":360, "id":["999999999999999999999999999999999"]"#);
    let c =
        notice(r#""id":[999999999999999999999999999999999],"ra":359.999999999999999999,"dec":90"#);
    let d = notice(
        r#""id":["0000000000007"],"record_number":999999999999999999999999999999999,
        "image_energy_range":[0.25,8],"net_count_rate":1,"image_snr":2,"additional_info":"hidden text""#,
    );
    let e = notice(r#""id":[8],"image_energy_range":[0.5,0.50000000000000001]"#);
    let records =
        [a, b, c, d, e].map(|payload| json!({"receivedAt":AT,"topic":WXT,"payload":payload}));
    let view = real(&records)?;
    let editions = view["editions"].as_array().ok_or("missing editions")?;
    assert_eq!(editions.len(), 4);
    assert_eq!(editions[3]["id"], "8");
    assert_eq!(editions[0]["id"], "999999999999999999999999999999999");
    assert_eq!(
        editions[0]["source"]["position"],
        json!({"frame":"ICRS","raDeg":0.0,"decDeg":90.0,"radiusArcsec":null})
    );
    assert!(editions[0]["source"]["containmentProbability"].is_null());
    assert!(editions[0]["source"]["triggerTime"].is_null());
    assert!(editions[0]["version"].is_null());
    assert_eq!(editions[0]["hasAlternatives"], true);
    assert_eq!(editions[1]["hasAlternatives"], true);
    assert_eq!(editions[2]["version"], "999999999999999999999999999999999");
    assert!(editions[2]["source"]["position"].is_null());
    assert!(!view.to_string().contains("hidden text"));
    Ok(())
}

#[test]
fn invalid_messages_are_audited_in_place_without_echoing_content() -> Test {
    let invalid = [
        r#""id":[]"#,
        r#""id":["0003",4]"#,
        r#""id":"3""#,
        r#""id":[1.2]"#,
        r#""id":[1e3]"#,
        r#""id":["-5"]"#,
        r#""id":[1],"\u0069d":[2]"#,
        r#""record_number":2"#,
        r#""id":[1],"record_number":1.0"#,
        r#""id":[1],"record_number":"1""#,
        r#""id":[1],"trigger_time":"2025-01-02T03:04:00""#,
        r#""id":[1],"trigger_time":"2025-01-02T03:04:60Z""#,
        r#""id":[1],"mission":"OTHER""#,
        r#""id":[1],"ra":0"#,
        r#""id":[1],"ra":360.00000000000000000001,"dec":0"#,
        r#""id":[1],"ra":0,"dec":-90.00000000000000000001"#,
        r#""id":[1],"ra":0,"dec":0,"ra_dec_error":[1]"#,
        r#""id":[1],"ra":0,"dec":0,"ra_dec_error":0"#,
        r#""id":[1],"ra":0,"dec":0,"ra_dec_error":180.00000000000000001"#,
        r#""id":[1],"ra":0,"dec":0,"ra_dec_error":"2 arcmin""#,
        r#""id":[1],"ra_dec_error":0.1"#,
        r#""id":[1],"ra":1e999,"dec":1"#,
        r#""id":[1],"containment_probability":1.00000000000000001"#,
        r#""id":[1],"image_energy_range":[0.50000000000000001,0.5]"#,
        r#""id":[1],"image_energy_range":[5e-1,0.50]"#,
        r#""id":[1],"circularId":"3""#,
        r#""id":[1],"private-key":"hidden text""#,
    ];
    let mut messages: Vec<_> = invalid
        .into_iter()
        .map(|extra| (WXT, notice(extra)))
        .collect();
    messages.extend([
        (WXT, notice(r#""id":[1]"#).replace("v4.1.0", "v4.2.0")),
        (WXT, notice(r#""id":[1]"#).replace("WXT", "FXT")),
        (WXT, r#"{"instrument":"WXT","id":[1]}"#.into()),
        (WXT, r#"{"circularId":"3"}"#.into()),
        (CIRCULAR, notice(r#""id":[1],"circularId":"3""#)),
        (CIRCULAR, r#"{"circularId":1e3}"#.into()),
        (CIRCULAR, "../hidden text".into()),
    ]);
    let records: Vec<_> = messages.iter().enumerate().map(|(i,(topic,payload))|
        json!({"receivedAt":AT,"topic":topic,"partition":0,"offset":i,"payload":payload})
    ).collect();
    let view = real(&records)?;
    assert_eq!(view["editions"], json!([]));
    let events = view["batches"][0]["events"]
        .as_array()
        .ok_or("missing events")?;
    assert_eq!(events.len(), messages.len());
    for event in events {
        let index = event["offset"]
            .as_str()
            .ok_or("missing offset")?
            .parse::<usize>()?;
        let (topic, payload) = messages.get(index).ok_or("wrong offset")?;
        assert_eq!(event["topic"], *topic);
        assert_eq!(event["status"], "rejected");
        assert!(event["reason"].is_string());
        assert_eq!(
            event["sha256"],
            format!("{:x}", Sha256::digest(payload.as_bytes()))
        );
    }
    assert!(!view.to_string().contains("hidden text"));
    Ok(())
}

#[test]
fn offsets_are_scoped_and_batch_order_and_overlap_do_not_create_gaps() -> Test {
    let rows = [
        (AT,0,Some(12)),(AT,0,Some(10)),(AT,0,Some(11)),
        (AT,1,Some(i64::MAX)),(AT,1,None),(AT,2,Some(0)),
        ("2025-01-02T03:04:02Z",0,Some(9)),
        ("2025-01-02T03:04:02Z",1,Some(i64::MAX)),
        ("2025-01-02T03:04:03Z",0,Some(13)),
    ].map(|(at,p,o)| json!({"receivedAt":at,"topic":CIRCULAR,"partition":p,"offset":o,"payload":"broken"}));
    let view = real(&rows)?;
    let batches = view["batches"].as_array().ok_or("missing batches")?;
    for batch in batches {
        let events = batch["events"].as_array().ok_or("missing events")?;
        assert!(events.iter().all(|e| e["gapBefore"].is_null()));
    }
    assert_eq!(batches[0]["events"][3]["offset"], Value::Null);
    assert_eq!(batches[0]["events"][4]["offset"], i64::MAX.to_string());
    assert_eq!(batches[1]["events"][0]["overlap"], true);
    for (after, expected) in [
        (&[40, 44, 45, 40, 44, 45][..], &[("41", "43")][..]),
        (&[40, 41, 42, 43, 44, 45], &[]),
        (
            &[40, i64::MAX],
            &[("46", "9223372036854775806"), ("41", "44")],
        ),
    ] {
        let mut rows = vec![
            json!({"receivedAt":AT,"topic":CIRCULAR,"partition":0,"offset":45,"payload":"{}"}),
            json!({"receivedAt":"2025-01-02T03:04:02Z","topic":CIRCULAR,"partition":0,"event":"disconnect"}),
            json!({"receivedAt":"2025-01-02T03:04:03Z","topic":CIRCULAR,"partition":0,"event":"reconnect"}),
        ];
        rows.extend(after.iter().enumerate().map(|(i, offset)| {
            json!({
                "receivedAt":format!("2025-01-02T03:04:{:02}Z",i+4),
                "topic":CIRCULAR,"partition":0,"offset":offset,"payload":"{}"
            })
        }));
        let view = real(&rows)?;
        let mut observed = vec![];
        for batch in view["batches"].as_array().ok_or("missing batches")? {
            let event = &batch["events"][0];
            let more = event["additionalGapsBefore"]
                .as_array()
                .into_iter()
                .flatten();
            for gap in std::iter::once(&event["gapBefore"])
                .chain(more)
                .filter(|g| !g.is_null())
            {
                observed.push((
                    gap["from"].as_str().ok_or("missing start")?,
                    gap["through"].as_str().ok_or("missing end")?,
                ));
            }
        }
        assert_eq!(observed, expected);
    }
    Ok(())
}

#[test]
fn only_an_exact_local_receipt_can_date_archive_bytes() -> Test {
    let message = json!({"topic":CIRCULAR,"payload":r#"{"circularId":3,"createdOn":1555000000000}"#,
        "brokerAt": AT,"processedAt":"2025-01-03T00:00:00Z"});
    let mut row = message;
    for invalid in [
        Value::Null,
        json!("2025-01-02T03:04:01-00:00"),
        json!("2025-01-02T03:04:01.0000000001Z"),
        json!("2025-01-02T03:04:01"),
        json!("2040-01-01T00:00:00Z"),
    ] {
        row["receivedAt"] = invalid;
        assert!(real(std::slice::from_ref(&row)).is_err());
    }
    row["receivedAt"] = json!("2025-01-02T04:04:01.000001+01:00");
    let bytes = encode(&[row])?;
    let before: Value = serde_json::from_slice(&replay(&bytes, Some(AT))?)?;
    assert_eq!(before["editions"], json!([]));
    assert_eq!(before["batches"], json!([]));
    let at = "2025-01-02T03:04:01.000001Z";
    let view: Value = serde_json::from_slice(&replay(&bytes, Some(at))?)?;
    assert_eq!(view["editions"][0]["firstAt"], at);
    assert_eq!(view["batches"][0]["events"][0]["brokerAt"], AT);
    assert!(!view.to_string().contains("2025-01-03"));
    assert!(replay(&bytes, Some("2025-01-02T03:04:01.0000000009Z")).is_err());
    Ok(())
}

#[test]
fn invalid_envelopes_fail_closed_without_exposing_paths_or_secrets() -> Test {
    for row in [
        json!({"topic":WXT,"scheduledAt":AT,"payload":"{}"}),
        json!({"topic":WXT,"receivedAt":AT,"scheduledAt":AT,"payload":"{}"}),
        json!({"topic":"unknown","receivedAt":AT,"payload":"{}"}),
        json!({"topic":{"gcn.circulars":null},"receivedAt":AT,"payload":"{}"}),
        json!({"topic":WXT,"receivedAt":AT,"offset":3,"payload":"{}"}),
        json!({"topic":WXT,"receivedAt":AT,"partition":0,"offset":-1,"payload":"{}"}),
        json!({"topic":WXT,"receivedAt":AT,"partition":-1,"payload":"{}"}),
        json!({"topic":WXT,"receivedAt":AT,"payloadPath":"../hidden text"}),
        json!({"topic":WXT,"receivedAt":AT,"event":"reconnect","payload":"{}"}),
        json!({"topic":WXT,"receivedAt":AT,"payload":{} }),
        json!({"topic":WXT,"receivedAt":AT,"processedAt":"2024-01-01T00:00:00Z","payload":"{}"}),
    ] {
        let Err(error) = real(&[row]) else {
            panic!("accepted invalid envelope")
        };
        assert!(!error.to_string().contains("hidden text"));
    }
    let run = Command::new(env!("CARGO_BIN_EXE_recording"))
        .arg("missing/hidden text")
        .output()?;
    assert!(!run.status.success() && run.stdout.is_empty());
    assert!(!String::from_utf8(run.stderr)?.contains("hidden text"));
    Ok(())
}

#[test]
fn input_and_diagnostic_amplification_have_independent_budgets() -> Test {
    let mut bytes = br#"{"mode":"strict-received","records":[]}"#.to_vec();
    bytes.resize(replay_evidence::adapters::recording::MAX_BYTES + 1, b' ');
    assert!(replay(&bytes, None).is_err());
    let stream = encode::<Value>(&[])?;
    let mut large = archive(&[])?;
    large.resize(replay_evidence::adapters::recording::MAX_BYTES + 1, b' ');
    assert!(compare(&stream, &large, None).is_err());
    let batch = |at: &str, n: usize| {
        json!({"topic":WXT,"scope":"archive","requestedAt":AT,
        "result":{"receivedAt":at,"status":"success","payloads":vec!["{}";n]}})
    };
    let polls = archive(&[batch(AT, 4096), batch("2025-01-02T03:04:02Z", 1)])?;
    assert!(compare(&stream, &polls, Some(AT)).is_ok());
    assert!(compare(&stream, &polls, None).is_err());
    let mut report = json!({"circularId":7});
    for i in 0..250 {
        report[i.to_string()] = json!(0);
    }
    let row = json!({"topic":CIRCULAR, "receivedAt":AT, "payload":report.to_string()});
    let rows = std::iter::repeat_n(&row, 660).collect::<Vec<_>>();
    let bytes = encode(&rows)?;
    assert!(bytes.len() < replay_evidence::adapters::recording::MAX_BYTES);
    assert!(replay(&bytes, None).is_err());
    Ok(())
}
