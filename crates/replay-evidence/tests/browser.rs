#[path = "browser/clocks.rs"]
mod clocks;
#[path = "browser/irsa.rs"]
mod irsa;
#[path = "browser/overview.rs"]
mod overview;
#[path = "browser/prefixes.rs"]
mod prefixes;
#[path = "../examples/support/mod.rs"]
pub mod support;
#[path = "../examples/browser/view.rs"]
mod view;

use replay_evidence::adapters::case_a;
use replay_evidence::core::{Delivery, Request, UtcTime};
use serde_json::{Value, json};
use view::{Error, Media, payload};

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

fn ms(utc: &str) -> TestResult<i64> {
    Ok(utc.parse::<UtcTime>()?.timestamp_millis())
}

fn array<'a>(parent: &'a Value, field: &str) -> TestResult<&'a [Value]> {
    parent[field]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing or invalid {field} array").into())
}

fn read_view(
    schedule: &[Delivery<'_>],
    media: Media<'_>,
    query: Option<&str>,
) -> TestResult<Value> {
    let bytes = payload(schedule, media, query)
        .map_err(|error| format!("rendering {query:?} failed with {error:?}"))?;
    Ok(serde_json::from_slice(&bytes)?)
}

#[test]
fn overview_keeps_each_case_and_its_own_geometry_at_the_same_cutoff() -> TestResult<()> {
    let view: Value = serde_json::from_str(&overview::controls()?)?;
    let events = array(&view, "events")?;
    assert_eq!(events.len(), 8);
    let case = |name: &str| {
        events
            .iter()
            .find(|e| e["name"] == name)
            .ok_or_else(|| format!("missing case {name}"))
    };
    for (name, x, y) in [
        ("Centre", 360., 180.),
        ("EP260321a", 420.1426, 179.1646),
        ("North", 112.52514, 16.44232),
        ("Wrap A", 0.002, 244.),
        ("Wrap B", 719.998, 244.),
    ] {
        let p = &case(name)?["position"]["overview"];
        assert!(
            (p["x"].as_f64().ok_or("missing or invalid x")? - x).abs() < 0.001,
            "{name}"
        );
        assert!(
            (p["y"].as_f64().ok_or("missing or invalid y")? - y).abs() < 0.001,
            "{name}"
        );
    }
    let ep = case("EP260321a")?;
    assert_eq!(array(ep, "reports")?.len(), 2);
    assert_eq!(array(ep, "detections")?.len(), 1);
    assert_eq!(array(ep, "directions")?.len(), 2);
    assert!(case("Unlocated")?["unmappedReason"].is_string());
    assert!(case("Old frame")?["unmappedReason"].is_string());
    assert_eq!(case("Old frame")?["directions"], json!([]));
    let rivals = array(case("Rivals")?, "directions")?;
    assert_eq!(rivals.len(), 3);
    assert_ne!(rivals[0]["ordinal"], rivals[1]["ordinal"]);
    assert!(case("Rivals")?["position"].is_null());
    for other in events.iter().filter(|e| *e != ep) {
        assert_eq!(array(other, "reports")?.len(), 1);
        assert_eq!(other["detections"], json!([]));
    }
    Ok(())
}

#[test]
fn ztf_without_a_package_stays_image_free_and_steps_between_measurements() -> TestResult<()> {
    let schedule = case_a::ui_demo();
    let read = |query: Option<&str>| read_view(&schedule, Media::Ztf(None), query);
    let at = schedule[3].received_at.timestamp_millis();
    let initial = read(None)?;
    assert_eq!(initial["at"], ms("2026-03-22T08:01:00Z")?);
    assert_eq!(initial["start"], ms("2026-03-21T08:00:00Z")?);
    assert_eq!(initial["windowEnd"], ms("2026-03-22T14:00:00Z")?);
    assert_eq!(initial["end"], ms("2026-03-26T08:00:00Z")?);
    assert_eq!(array(&initial, "markers")?.len(), 8);
    assert_eq!(initial["events"][0]["position"]["instrument"], "EP/FXT");
    let alert = ms("2026-03-21T13:02:00Z")?;
    let before = read(Some(&format!("at={}", alert - 1)))?;
    assert_eq!(before["events"], json!([]));
    assert_eq!(before["milestones"], json!([]));
    assert_eq!(before["markers"], initial["markers"]);
    assert_eq!(read(Some("at=0&step=next"))?["at"], alert);
    let refinement = ms("2026-03-22T04:35:00Z")?;
    let old = read(Some(&format!("at={}", refinement - 1)))?;
    assert_eq!(old["events"][0]["position"]["raDeg"], 149.926);
    assert_eq!(old["events"][0]["position"]["radiusArcsec"], 20.0);
    let refined = read(Some(&format!("at={refinement}")))?;
    assert_eq!(refined["events"][0]["position"]["raDeg"], 149.9287);
    assert_eq!(refined["events"][0]["position"]["radiusArcsec"], 10.0);
    assert_eq!(read(Some(&format!("at={at}&step=prev")))?, refined);
    let all = read(Some("at=9007199254740991"))?;
    assert_eq!(all["at"], initial["end"]);
    assert_eq!(
        all["milestones"],
        json!([
            {"label":"First alert","at":alert},
            {"label":"Position refined","at":ms("2026-03-22T04:35:00Z")?},
            {"label":"Optical candidate","at":at},
            {"label":"Follow-up report","at":ms("2026-03-22T23:10:00Z")?},
            {"label":"New observation","at":ms("2026-03-26T08:00:00Z")?}
        ])
    );
    assert_eq!(
        array(&initial, "milestones")?,
        array(&all, "milestones")?
            .get(..3)
            .ok_or("expected three initial milestones")?
    );
    let before_hit = read(Some(&format!("at={}", at - 1)))?.to_string();
    for hidden in ["ZTF", "3367316265315015017", "Optical candidate"] {
        assert!(
            !before_hit.contains(hidden),
            "premature disclosure of {hidden}"
        );
    }
    let hit = read(Some(&format!("at={at}")))?;
    assert_eq!(hit["source"], "rust-ztf");
    let event = &hit["events"][0];
    assert!(
        event["mission"]
            .as_str()
            .ok_or("missing or invalid mission")?
            .contains("ZTF via Fink")
    );
    assert_eq!(array(event, "detections")?.len(), 1);
    let first = &event["detections"][0];
    assert_eq!(first["candid"], "3367316265315015017");
    assert_eq!(first["inside"], true);
    assert!(
        (first["separation"]
            .as_f64()
            .ok_or("missing or invalid separation")?
            - 2.6824)
            .abs()
            < 0.01
    );
    for slot in event["detections"][0]["cutouts"]
        .as_array()
        .ok_or("missing or invalid cutouts")?
    {
        assert!(slot["src"].is_null() && slot["receivedAt"].is_null());
        assert!(
            slot["note"]
                .as_str()
                .ok_or("missing or invalid note")?
                .contains("No local ZTF via Fink preview")
        );
    }
    let next = read(Some(&format!("at={at}&step=next")))?;
    let followup = ms("2026-03-22T23:10:00Z")?;
    assert_eq!(next["at"], followup);
    let pending = read(Some(&format!("at={}", followup - 1)))?;
    assert_eq!(array(&pending["events"][0], "reports")?.len(), 2);
    assert_eq!(array(&next["events"][0], "detections")?.len(), 1);
    let last = read(Some(&format!("at={followup}&step=next")))?;
    assert_eq!(last, all);
    let event = &last["events"][0];
    assert_eq!(event["reports"][2]["mention"]["candid"], first["candid"]);
    assert_eq!(array(event, "detections")?.len(), 2);
    assert_eq!(event["detections"][0]["candid"], first["candid"]);
    assert_eq!(event["detections"][1]["candid"], "3371321755315015006");
    assert_eq!(read(Some(&format!("at={}&step=prev", at + 1)))?, hit);
    Ok(())
}

#[test]
#[ignore = "requires the private two-epoch .local/demo package"]
fn ztf_browser_delivers_only_the_due_original_pngs_and_a_single_step_per_epoch() -> TestResult<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::path::Path;

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or("missing repository root")?
        .join(".local/demo");
    let package =
        case_a::ztf::Package::load(&root).ok_or("missing or invalid local ZTF demo package")?;
    let schedule = case_a::ui_demo();
    let read = |query: String| read_view(&schedule, Media::Ztf(Some(&package)), Some(&query));
    let mut previous: &[Value] = &[];
    let mut view;
    for (index, candid) in [(3, "3367316265315015017"), (5, "3371321755315015006")] {
        let at = schedule[index].received_at.timestamp_millis();
        let before = read(format!("at={}", at - 1))?;
        assert!(!before.to_string().contains(candid));
        let earlier = array(&before["events"][0], "detections")?;
        assert_eq!(earlier.len(), previous.len());
        for (old, current) in previous.iter().zip(earlier) {
            assert!(current["cutouts"] == old["cutouts"]);
        }
        view = read(format!("at={}&step=next", at - 1))?;
        assert_eq!(view["at"], at);
        assert_eq!(
            array(&view, "milestones")?
                .iter()
                .filter(|m| m["at"] == at)
                .count(),
            1
        );
        let detections = array(&view["events"][0], "detections")?;
        let detection = detections.last().ok_or("no detection at release")?;
        assert_eq!(detection["candid"], candid);
        for (i, kind) in ["Template", "Science", "Difference"].iter().enumerate() {
            let slot = &detection["cutouts"][i];
            assert_eq!(slot["kind"], *kind);
            assert_eq!(slot["receivedAt"], at);
            assert!(
                slot["note"]
                    .as_str()
                    .ok_or("missing or invalid note")?
                    .contains("ZTF via Fink")
            );
            let encoded = slot["src"]
                .as_str()
                .and_then(|src| src.strip_prefix("data:image/png;base64,"))
                .ok_or_else(|| format!("missing inline PNG for {candid} {kind}"))?;
            let file = std::fs::read(root.join(format!("cutouts/{candid}_{kind}.png")))?;
            assert!(STANDARD.decode(encoded)? == file);
        }
        // The second measurement is the demo endpoint. Clamp before stepping.
        let back = read(format!("at={}&step=prev", at + 1))?;
        if at == view["end"].as_i64().ok_or("missing end timestamp")? {
            assert_eq!(back["at"], schedule[4].received_at.timestamp_millis());
            assert!(!back.to_string().contains(candid));
        } else {
            assert!(back == view);
        }
        previous = detections;
    }
    Ok(())
}

#[test]
fn future_replacement_and_removal_leave_identical_browser_payloads() -> TestResult<()> {
    for [full, replaced, removed] in prefixes::controls(false)?
        .into_iter()
        .chain(prefixes::controls(true)?)
    {
        assert_eq!(full, replaced);
        assert_eq!(full, removed);
    }

    // The default preview uses its own schedule, ordering and milestone labels.
    // A valid revision of the second observation must change only later views.
    let mut revised = case_a::ui_demo();
    let original = payload(&revised, Media::Ztf(None), None)
        .map_err(|error| format!("rendering original preview failed with {error:?}"))?;
    let second = revised.last_mut().ok_or("empty preview schedule")?;
    let revised_bytes = std::str::from_utf8(second.bytes)?
        .replace("3371321755315015006", "9007199254740993")
        .replace("17.624", "14.2");
    second.bytes = revised_bytes.as_bytes();
    second.received_at -= chrono::TimeDelta::minutes(1);
    let updated = payload(&revised, Media::Ztf(None), None)
        .map_err(|error| format!("rendering revised preview failed with {error:?}"))?;
    assert_eq!(original, updated);
    let end = Some("at=9007199254740991");
    let updated_view = read_view(&revised, Media::Ztf(None), end)?;
    assert_eq!(
        updated_view["events"][0]["detections"][1]["candid"],
        "9007199254740993"
    );
    assert_eq!(updated_view["events"][0]["detections"][1]["mag"], 14.2);
    Ok(())
}

#[test]
fn adjacent_numeric_circular_ids_survive_through_report_links() -> TestResult<()> {
    let schedule = case_a::ui_demo();
    let ids = ["3367316265315015017", "3367316265315015018"];
    let rename = |i: usize| -> TestResult<String> {
        let Request::Circular(old) = &schedule[i].request else {
            unreachable!()
        };
        Ok(std::str::from_utf8(schedule[i].bytes)?.replace(old, ids[i]))
    };
    let renamed = [rename(0)?, rename(1)?];
    let rows = [0, 1].map(|i| Delivery {
        bytes: renamed[i].as_bytes(),
        request: Request::Circular(ids[i].into()),
        received_at: schedule[i].received_at,
    });
    let view = read_view(&rows, Media::Ztf(None), None)?;
    let reports = &view["events"][0]["reports"];
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(reports[i]["circularId"], *id);
        assert_eq!(
            reports[i]["url"],
            format!("https://gcn.nasa.gov/circulars/{id}")
        );
    }
    Ok(())
}

#[test]
fn exact_time_and_strict_steps_respect_the_clock_and_synthetic_receipts() -> TestResult<()> {
    let schedule = case_a::pilot();
    let read = |args: &str| read_view(&schedule, Media::Pilot, Some(args));
    let at = ms("2026-03-22T08:00:00Z")?;
    let before = read(&format!("at={}", at - 1))?;
    assert!(array(&before["events"][0], "detections")?.is_empty());
    let hit = read(&format!("at={at}"))?;
    assert_eq!(hit, read(&format!("step=next&at={}", at - 1))?);
    let detection = &hit["events"][0]["detections"][0];
    assert_eq!(detection["assessment"], "proposed");
    assert_eq!(detection["availableAt"], at);
    assert_eq!(detection["observedAt"], ms("2026-03-22T07:35:25.002Z")?);
    assert_eq!(detection["candid"], "3367316265315015017");
    assert!(
        (detection["separation"]
            .as_f64()
            .ok_or("missing or invalid separation")?
            - 2.6824)
            .abs()
            < 0.01
    );
    for (i, kind) in ["Template", "Science", "Difference"].iter().enumerate() {
        let slot = &detection["cutouts"][i];
        assert_eq!(slot["kind"], *kind);
        assert_eq!(
            slot["sourceUrl"],
            format!(
                "https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTF26aaonmha&candid=3367316265315015017&kind={kind}"
            )
        );
        assert_eq!(slot["src"], Value::Null);
        assert_eq!(slot.get("receivedAt"), Some(&Value::Null));
        let note = slot["note"].as_str().ok_or("missing or invalid note")?;
        assert!(note.contains(["reference", "exposure", "subtraction"][i]));
        assert!(
            hit["events"][0]["reports"][1]["label"]
                .as_str()
                .ok_or("missing or invalid label")?
                .contains(note)
        );
    }
    let start = read("at=0&step=prev")?;
    assert_eq!(start["source"], "rust-pilot");
    assert_eq!(start["at"], start["start"]);
    assert_eq!(start["events"], serde_json::json!([]));
    let end = read("at=9007199254740991&step=next")?;
    assert_eq!(end["at"], end["end"]);
    assert_eq!(end["events"][0]["detections"][0]["assessment"], "supported");
    assert_eq!(
        end["events"][0]["reports"][2]["mention"]["candid"],
        detection["candid"]
    );
    Ok(())
}

#[test]
fn observation_steps_filter_exposures_without_advancing_delivery_or_changing_support()
-> TestResult<()> {
    let schedule = case_a::two_epochs();
    let images = case_a::media::releases();
    let read = |query: String| read_view(&schedule, Media::Synthetic(&images), Some(&query));
    let at = ms("2026-03-26T08:05:00Z")?;
    let first = ms("2026-03-22T07:35:25.002Z")?;
    let last = ms("2026-03-26T07:43:20.003Z")?;
    let full = read(format!("at={at}&observed=latest"))?;
    assert_eq!(full["observed"], last);
    assert_eq!(array(&full["events"][0], "detections")?.len(), 2);
    let earlier = read(format!("at={at}&observed={last}&step=prev"))?;
    assert_eq!(earlier["at"], at);
    assert_eq!(earlier["observed"], first);
    assert_eq!(
        earlier["events"][0]["detections"],
        json!([full["events"][0]["detections"][0]])
    );
    assert_eq!(
        earlier["events"][0]["detections"][0]["assessment"],
        "supported"
    );
    assert!(!earlier.to_string().contains("3371321755315015006"));
    // The integer milliseconds alone precede the exact exposure by 222720 ns.
    assert_eq!(
        earlier,
        read(format!("observed={first}&at={at}&step=next"))?
    );
    assert_eq!(
        full,
        read(format!(
            "set=rust-two-epochs&revision=s2&mode=synthetic&clock=received&axis=observation&observed={first}&observedNs=222720&at={at}&step=next"
        ))?
    );
    let before = read(format!("at={at}&observed={}", first - 1))?;
    assert_eq!(before["events"][0]["detections"], json!([]));
    assert_eq!(before["milestones"], json!([]));
    let pending = ms("2026-03-22T07:59:00Z")?;
    let unseen = read(format!("at={pending}&observed={last}&step=next"))?;
    assert_eq!(unseen["at"], pending);
    assert_eq!(unseen["observed"], pending);
    assert_eq!(unseen["milestones"], json!([]));
    assert!(!unseen.to_string().contains("ZTF26aaonmha"));
    for query in [
        "observed=latest",
        "at=1&observed=1&observed=2",
        "at=1&observed=x",
        "at=1&observed=latest&step=next",
    ] {
        assert_eq!(
            payload(&schedule, Media::Synthetic(&images), Some(query)),
            Err(Error::BadQuery)
        );
    }
    Ok(())
}

#[test]
fn test_images_require_one_exact_release_and_the_original_exposure() -> TestResult<()> {
    let schedule = case_a::two_epochs();
    let mut images = case_a::media::releases();
    let end = images
        .last()
        .ok_or("no image releases")?
        .received_at
        .timestamp_millis();
    let view = |rows: &[Delivery<'_>], images: &[_]| -> TestResult<Value> {
        Ok(serde_json::from_str(&prefixes::at(
            rows,
            Some(images),
            end,
        )?)?)
    };
    let normal = view(&schedule, &images)?;
    assert_eq!(normal["source"], "rust-two-epochs");
    let rows = &normal["events"][0]["detections"];
    assert_eq!(rows[0]["assessment"], "supported");
    assert_eq!(rows[1]["assessment"], "proposed");
    assert_eq!(rows[1]["cutouts"][0]["receivedAt"], end);

    // A preview received before its observation cannot disclose that observation.
    let original_time = images[1].received_at;
    let measurement = schedule[3].received_at.timestamp_millis();
    let before = prefixes::at(&schedule, Some(&images), measurement - 1)?;
    images[1].received_at = schedule[3].received_at - chrono::TimeDelta::minutes(5);
    assert_eq!(
        prefixes::at(&schedule, Some(&images), measurement - 1)?,
        before
    );
    let hit: Value = serde_json::from_str(&prefixes::at(&schedule, Some(&images), measurement)?)?;
    let science = &hit["events"][0]["detections"][0]["cutouts"][1];
    assert_eq!(science["receivedAt"], measurement - 300_000);
    assert_eq!(science["src"], rows[0]["cutouts"][1]["src"]);
    assert!(science["src"].is_string());

    // A single late image must have its own receipt, even within one exposure.
    images[1].received_at = original_time + chrono::TimeDelta::minutes(1);
    let first = images[0].received_at.timestamp_millis();
    let partial: Value = serde_json::from_str(&prefixes::at(&schedule, Some(&images), first)?)?;
    let slots = &partial["events"][0]["detections"][0]["cutouts"];
    assert_eq!(slots[0]["receivedAt"], first);
    assert!(
        slots[0]["note"]
            .as_str()
            .ok_or("missing or invalid note")?
            .contains("Synthetic")
    );
    assert_eq!(slots[1].get("receivedAt"), Some(&Value::Null));
    assert!(slots[1]["src"].is_null());
    assert!(
        slots[1]["note"]
            .as_str()
            .ok_or("missing or invalid note")?
            .contains("cutoff")
    );
    let due = first + 60_000;
    let step = |at, direction| {
        let query = format!("at={at}&step={direction}");
        read_view(&schedule, Media::Synthetic(&images), Some(&query))
    };
    let delivered = step(first, "next")?;
    assert_eq!(delivered["at"], due);
    assert_eq!(
        delivered["events"][0]["detections"][0]["cutouts"][1]["src"],
        science["src"]
    );
    assert_eq!(step(due, "prev")?, partial);
    assert_eq!(
        view(&schedule, &images)?["events"][0]["detections"][0]["cutouts"][1]["receivedAt"],
        first + 60_000
    );
    images[1].received_at = original_time;
    images.reverse();
    assert_eq!(view(&schedule, &images)?, normal);
    let affected = |v: Value| -> TestResult<Vec<bool>> {
        let rows = &v["events"][0]["detections"];
        assert_eq!(rows[1], normal["events"][0]["detections"][1]);
        Ok(array(&rows[0], "cutouts")?
            .iter()
            .map(|s| s["src"].is_string())
            .collect::<Vec<_>>())
    };
    let template = images.pop().ok_or("missing release template")?;
    let mut wrong = template;
    wrong.detection.object_id = "ZTFother";
    images.push(wrong);
    assert_eq!(affected(view(&schedule, &images)?)?, [false, true, true]);
    images.pop();
    images.extend([template, template]);
    assert!(
        view(&schedule, &images)? == normal,
        "Identical copies must coalesce"
    );
    images.pop();
    let mut retry = template;
    retry.received_at += chrono::TimeDelta::minutes(1);
    images.insert(0, retry);
    assert!(
        view(&schedule, &images)? == normal,
        "A later retry must preserve the first receipt and milestones"
    );
    let release_at = template.received_at.timestamp_millis();
    let retry_at = retry.received_at.timestamp_millis();
    let report_at = schedule[4].received_at.timestamp_millis();
    let step = |images: &[_], at, direction| {
        let query = format!("at={at}&step={direction}");
        read_view(&schedule, Media::Synthetic(images), Some(&query))
    };
    assert_eq!(step(&images, release_at, "next")?["at"], report_at);
    assert_eq!(step(&images, report_at, "prev")?["at"], release_at);
    images[0].bytes = b"different response";
    assert_eq!(
        prefixes::at(&schedule, Some(&images), retry_at - 1)?,
        prefixes::at(&schedule, Some(&images[1..]), retry_at - 1)?,
    );
    let conflict = step(&images, release_at, "next")?;
    assert_eq!(conflict["at"], retry_at);
    assert!(conflict["events"][0]["detections"][0]["cutouts"][0]["src"].is_null());
    let invalid = &conflict["events"][0]["detections"][0]["cutouts"][0];
    assert_eq!(invalid.get("receivedAt"), Some(&Value::Null));
    assert!(
        invalid["note"]
            .as_str()
            .ok_or("missing or invalid note")?
            .contains("binding")
    );
    assert_eq!(affected(view(&schedule, &images)?)?, [false, true, true]);
    images.remove(0);
    let original = std::str::from_utf8(schedule[3].bytes)?;
    let variants = [
        ("2461121.8162615998", "2461121.8162615999"),
        ("07:35:25.002222720", "07:35:25.002222721"),
        (r#""i:fid": 1"#, r#""i:fid": 2"#),
    ]
    .map(|(from, to)| original.replace(from, to));
    let mut changed = schedule;
    for row in &variants {
        changed[3].bytes = row.as_bytes();
        assert_eq!(affected(view(&changed, &images)?)?, [false; 3]);
    }
    Ok(())
}

#[test]
fn unsafe_literal_frame_and_source_query_values_fail_closed() -> TestResult<()> {
    let mut schedule = case_a::pilot();
    let mut report: Value = serde_json::from_slice(schedule[0].bytes)?;
    report["positions"][0]["frame"] = Value::from("<img>");
    let bytes = serde_json::to_vec(&report)?;
    schedule[0].bytes = &bytes;
    assert_eq!(
        payload(&schedule, Media::Pilot, None),
        Err(Error::InvalidFixture)
    );

    let mut schedule = case_a::pilot();
    let unsafe_id = "ZTF26aaonmha&extra=1";
    let replaced = |text: &str| text.replace("ZTF26aaonmha", unsafe_id);
    let cone = replaced(std::str::from_utf8(schedule[2].bytes)?);
    let history = replaced(std::str::from_utf8(schedule[3].bytes)?);
    schedule[2].bytes = cone.as_bytes();
    schedule[3].bytes = history.as_bytes();
    schedule[3].request = Request::History(unsafe_id.into());
    let query = format!("at={}", schedule[3].received_at.timestamp_millis());
    assert_eq!(
        payload(&schedule, Media::Pilot, Some(&query)),
        Err(Error::InvalidFixture)
    );
    Ok(())
}

#[test]
fn only_the_supported_view_query_is_accepted() {
    for args in [
        "at=-1",
        "at=1.5",
        "at=+1",
        "at=",
        "at=9007199254740992",
        "step=last",
        "at=1&at=2",
        "step=next&step=next",
        "at=1&extra=x",
    ] {
        assert_eq!(
            payload(&case_a::pilot(), Media::Pilot, Some(args)),
            Err(Error::BadQuery),
            "{args}"
        );
    }
}

#[test]
fn field_layers_keep_their_own_origins_inside_each_knowledge_prefix() -> TestResult<()> {
    let deliveries = case_a::pilot();
    for (cutoff, expected) in [(0, vec![180., 20.]), (1, vec![180., 20., 10.])] {
        let view: Value = serde_json::from_str(&prefixes::at(
            &deliveries,
            None,
            deliveries[cutoff].received_at.timestamp_millis(),
        )?)?;
        let layers = array(&view["events"][0], "fieldLayers")?;
        assert_eq!(
            layers
                .iter()
                .map(|p| p["radiusArcsec"].as_f64())
                .collect::<Option<Vec<_>>>()
                .ok_or("field layer without numeric radiusArcsec")?,
            expected,
        );
        assert_ne!(layers[0]["raDeg"], layers[1]["raDeg"]);
        if cutoff == 1 {
            assert_ne!(layers[1]["raDeg"], layers[2]["raDeg"]);
            assert_eq!(layers[2]["refines"], "GCN/44068/FXT");
        }
    }
    let view: Value = serde_json::from_str(&overview::field_controls()?)?;
    let event = &view["events"][0];
    assert_eq!(event["name"], "Case B control");
    let layers = array(event, "fieldLayers")?;
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0]["circularId"], "81001");
    assert_eq!(layers[1]["circularId"], "81002");
    assert_ne!(layers[0]["circle"]["base"], layers[1]["circle"]["base"]);
    Ok(())
}
