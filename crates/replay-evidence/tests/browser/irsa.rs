use super::{Media, TestResult, array, clocks::reconstructed_at_first_release, read_view};
use replay_evidence::adapters::case_a::{self, irsa::Package};
use replay_evidence::core::correlation::evaluate;
use replay_evidence::core::media::{Kind, Slot};
use replay_evidence::core::{Delivery, Request, UtcTime};
use serde_json::Value;
use std::io::Read;
use std::path::Path;

const EARLY: &str = "3367316265315015017";
const LATE: &str = "3371321755315015006";

fn at(schedule: &[Delivery<'_>], package: &Package, cutoff: i64) -> TestResult<Value> {
    let mut view = read_view(
        schedule,
        Media::Irsa(package),
        Some(&format!("at={cutoff}")),
    )?;
    assert_eq!(view["source"], "rust-irsa");
    assert_eq!(view["revision"], package.revision());
    view.as_object_mut()
        .ok_or("IRSA view must be an object")?
        .remove("revision");
    Ok(view)
}

#[test]
fn unavailable_or_corrupt_irsa_packets_have_due_reasons_and_sources_only() -> TestResult<()> {
    let schedule = case_a::two_epochs();
    let absent = Package::from_archives::<&[u8]>(|_| Err("missing".into()))?;
    let corrupt = Package::from_archives(|_| Ok(&b"untrusted bytes"[..]))?;
    for (day, candid) in [(22, EARLY), (26, LATE)] {
        let due = format!("2026-03-{day}T08:05:00Z")
            .parse::<UtcTime>()?
            .timestamp_millis();
        for cutoff in [due - 1, due] {
            let view = at(&schedule, &absent, cutoff)?;
            assert!(view == at(&schedule, &corrupt, cutoff)?);
            let origin = view["events"][0]["mission"]
                .as_str()
                .ok_or("missing or invalid mission")?;
            assert!(origin.contains("Fink") && !origin.contains("IRSA"));
            let d = array(&view["events"][0], "detections")?
                .iter()
                .find(|row| row["candid"] == candid)
                .ok_or("missing measurement")?;
            let slots = array(d, "cutouts")?;
            assert_eq!(slots.len(), 3);
            for slot in slots {
                assert_eq!(slot["provider"], "ZTF via IRSA");
                assert!(
                    slot["src"].is_null()
                        && slot["receivedAt"].is_null()
                        && slot["provenance"].is_null()
                );
                let url = slot["sourceUrl"]
                    .as_str()
                    .ok_or("missing or invalid sourceUrl")?;
                assert!(url.starts_with("https://irsa.ipac.caltech.edu/"));
                assert_eq!(url.contains(&format!("ztf_202603{day}")), cutoff == due);
                let note = slot["note"].as_str().ok_or("missing or invalid note")?;
                assert!(note.contains("Unverified image"));
                assert_eq!(note.contains("cutoff"), cutoff < due);
            }
        }
    }
    Ok(())
}

#[test]
fn irsa_requires_a_unique_eligible_measurement_and_exact_history_tokens() -> TestResult<()> {
    let package = Package::load()?;
    let mut schedule = case_a::two_epochs();
    let original = std::str::from_utf8(schedule[3].bytes)?;
    let end = "2026-03-26T08:05:00Z"
        .parse::<UtcTime>()?
        .timestamp_millis();
    let check = |rows: &[_], candid: &str, ambiguous| -> TestResult<()> {
        let view = at(rows, &package, end)?;
        let d = array(&view["events"][0], "detections")?
            .iter()
            .find(|r| r["candid"] == candid)
            .ok_or("missing measurement")?;
        assert_eq!(d["inside"], true);
        for slot in array(d, "cutouts")? {
            assert!(slot["src"].is_null() && slot["provenance"].is_null());
            assert!(
                !slot["sourceUrl"]
                    .as_str()
                    .ok_or("missing or invalid sourceUrl")?
                    .contains(".tar.gz")
            );
            assert_eq!(
                slot["note"]
                    .as_str()
                    .ok_or("missing or invalid note")?
                    .contains("ambiguous"),
                ambiguous
            );
        }
        Ok(())
    };
    let adjacent = original.replace(EARLY, "3367316265315015018");
    schedule.push(Delivery {
        received_at: schedule[3].received_at,
        request: Request::History("ZTF26aaonmha".into()),
        bytes: adjacent.as_bytes(),
    });
    check(&schedule, EARLY, true)?;
    schedule.pop();
    let later = std::str::from_utf8(schedule[5].bytes)?;
    let variants = [
        ("2461121.8162615998", "2461121.8162615999"),
        ("07:35:25.002222720", "07:35:25.002222721"),
        (r#""i:fid": 1"#, r#""i:fid": 2"#),
        ("149.9287041", "149.9297041"),
        ("0.4184451", "0.41844510000000001"),
    ]
    .map(|(from, to)| original.replace(from, to));
    for variant in &variants {
        schedule[3].bytes = variant.as_bytes();
        check(&schedule, EARLY, false)?;
    }
    schedule[3].bytes = original.as_bytes();
    for variant in &[
        later.replace("149.9286519", "149.928651900000001"),
        later.replace("0.4184419", "0.4194419"),
    ] {
        schedule[5].bytes = variant.as_bytes();
        check(&schedule, LATE, false)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires both private IRSA archives"]
fn irsa_real_packets_reject_swaps_and_keep_all_earlier_prefixes_cold() -> TestResult<()> {
    let schedule = case_a::two_epochs();
    let manifest: [Value; 2] =
        serde_json::from_str(include_str!("../../../../docs/issues/ISSUE-0014/irsa.json"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or("missing project root")?
        .join(".local/qualification-0014");
    let [first, second] = manifest.each_ref().map(|b| {
        b["uri"]
            .as_str()
            .and_then(|uri| uri.rsplit('/').next())
            .ok_or("missing archive URI")
    });
    let (first, second) = (first?, second?);
    // Bound these independent inputs even if a private file changed on disk.
    let load = |name: &str| -> TestResult<Vec<u8>> {
        let mut bytes = vec![];
        std::fs::File::open(root.join(name))?
            .take(5 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let early = load(first)?;
    let late = load(second)?;
    let full = Package::load()?;
    let swapped = Package::from_archives(|name| {
        Ok(if name == first {
            late.as_slice()
        } else {
            early.as_slice()
        })
    })?;
    let due = [
        super::ms("2026-03-22T08:05:00Z")?,
        super::ms("2026-03-26T08:05:00Z")?,
    ];
    let end = at(&schedule, &full, due[1])?;
    let wrong = at(&schedule, &swapped, due[1])?;
    let prefix = reconstructed_at_first_release()?;
    let evaluation = evaluate(&prefix);
    let detection = evaluation.detections[0].variants[0].measurement;
    let (source, slot) = full.select(&evaluation, detection, Kind::Science);
    assert!(!source.contains(".tar.gz") && matches!(slot, Slot::Missing));
    for policy in [
        "strict&clock=received",
        "strict&clock=public",
        "reconstruction&clock=public",
    ] {
        let query = format!(
            "at={}&set=rust-irsa&revision={}&mode={policy}&axis=knowledge",
            due[1],
            full.revision()
        );
        let historical = read_view(&schedule, Media::Irsa(&full), Some(&query))?;
        assert_eq!(
            array(&historical, "events")?.len(),
            usize::from(policy.starts_with("reconstruction"))
        );
        let body = historical.to_string();
        for token in [
            "data:image",
            ".tar.gz",
            "avro",
            "archiveSha256",
            "IRSA packet",
        ] {
            assert!(!body.contains(token));
        }
    }
    for (index, binding) in manifest.iter().enumerate() {
        let row = &end["events"][0]["detections"][index];
        assert_eq!(row["candid"], binding["candid"]);
        for (i, kind) in ["Template", "Science", "Difference"].iter().enumerate() {
            let slot = &row["cutouts"][i];
            let evidence = &slot["provenance"];
            assert_eq!(slot["kind"], *kind);
            assert!(slot["src"].is_string());
            assert_eq!(slot["sourceUrl"], binding["uri"]);
            assert_eq!(slot["receivedAt"], due[index]);
            assert_eq!(evidence["fetchedAt"], binding["utc"]);
            assert_eq!(evidence.get("availableAt"), Some(&Value::Null));
            assert_eq!(evidence["packetJd"], binding["jd"]);
            assert_eq!(evidence["archiveSha256"], binding["sha256"]);
            for key in [
                "member",
                "memberSha256",
                "pid",
                "fid",
                "programid",
                "jdstartref",
                "jdendref",
            ] {
                assert_eq!(evidence[key], binding[key]);
            }
            assert_eq!(
                evidence["product"],
                binding["products"][format!("cutout{kind}")]
            );
            let rejected = &wrong["events"][0]["detections"][index]["cutouts"][i];
            assert!(rejected["src"].is_null() && rejected["provenance"].is_null());
        }
    }
    // Warm both caches first. Remove or replace all later evidence and files,
    // including the second archive while its measurement is already visible.
    let boundaries = schedule
        .iter()
        .map(|d| d.received_at.timestamp_millis())
        .chain(due);
    for cutoff in boundaries.flat_map(|at| [at - 1, at]) {
        let expected = at(&schedule, &full, cutoff)?;
        let mut rows = schedule.clone();
        for item in &mut rows {
            if item.received_at.timestamp_millis() > cutoff {
                item.request = Request::Circular("99999".into());
                item.bytes = b"invalid future reply";
            }
        }
        for remove in [false, true] {
            if remove {
                rows.retain(|d| d.received_at.timestamp_millis() <= cutoff);
            }
            let variant = Package::from_archives(|name| {
                let (i, input) = if name == first {
                    (0, &early)
                } else {
                    (1, &late)
                };
                if due[i] <= cutoff {
                    Ok(input.as_slice())
                } else if remove {
                    Err("missing".into())
                } else {
                    Ok(&b"invalid future archive"[..])
                }
            })?;
            assert!(
                expected == at(&rows, &variant, cutoff)?,
                "prefix changed at {cutoff}"
            );
        }
    }
    Ok(())
}
