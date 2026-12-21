use super::{Error, Media, TestResult, array, case_a, json, payload, read_view};
use replay_evidence::core::correlation::evaluate;
use replay_evidence::core::media::{self, Kind, Slot};
use replay_evidence::core::time::Tai;
use replay_evidence::core::{Evidence, Mode, Snapshot, UtcTime};
use serde_json::Value;

const PUBLIC: &str = "mode=strict&clock=public";
const LOCAL: &str = "mode=strict&clock=received";
const ARCHIVE: &str = "mode=reconstruction&clock=public";

pub(super) fn reconstructed_at_first_release() -> TestResult<Snapshot> {
    let cutoff = Tai::from_utc("2026-03-22T08:05:00Z".parse()?).ok_or("time")?;
    let archive = case_a::archive::Archive::new(Mode::Reconstruction, true).ok_or("archive")?;
    Ok(archive.prefix(cutoff)?)
}

fn view(policy: &str, query: &str) -> TestResult<Value> {
    let axis = if query.contains("observed=") {
        "observation"
    } else {
        "knowledge"
    };
    read_view(
        &case_a::two_epochs(),
        Media::Synthetic(&case_a::media::releases()),
        Some(&format!(
            "set=rust-two-epochs&revision=s2&{policy}&axis={axis}&{query}"
        )),
    )
}

#[test]
fn strict_clocks_cannot_use_archive_content_or_scheduled_deliveries() -> TestResult<()> {
    let mut notices = Vec::new();
    for (number, published) in [
        ("44068", 1774098103196_i64),
        ("44075", 1774153952742),
        ("44084", 1774220780415),
    ] {
        let before = format!("at={}&ns=999999", published - 1);
        assert_eq!(view(PUBLIC, &before)?["notices"], json!(notices));
        notices.push(json!({"circularId":number,"publishedAt":published}));
        let hit = view(PUBLIC, &format!("at={published}"))?;
        assert_eq!(hit, view(PUBLIC, &format!("{before}&step=next"))?);
        assert_eq!(hit["notices"], json!(notices));
        assert_eq!(hit["events"], json!([]));
        assert_eq!(array(&hit, "milestones")?.len(), notices.len());
        assert_eq!(
            view(ARCHIVE, &before)?["events"][0]["reports"]
                .as_array()
                .map_or(0, Vec::len),
            notices.len() - 1
        );
        assert_eq!(
            view(ARCHIVE, &format!("at={published}"))?["events"][0]["reports"]
                .as_array()
                .ok_or("missing or invalid reports")?
                .len(),
            notices.len()
        );
    }
    let end = 1774569600000_i64;
    for policy in [LOCAL, PUBLIC] {
        for axis in ["", "&observed=latest"] {
            let snapshot = view(policy, &format!("at={end}{axis}"))?;
            assert_eq!(snapshot["events"], json!([]));
            assert_eq!(snapshot["markers"], json!([]));
            for excluded in [
                "ZTF",
                "EP260321a",
                "149.9",
                "png",
                "FXT",
                "candid",
                "sha256",
            ] {
                assert!(!snapshot.to_string().contains(excluded));
            }
            if policy == LOCAL {
                assert_eq!(snapshot["notices"], json!([]));
                assert_eq!(snapshot["milestones"], json!([]));
            }
        }
    }
    let next = view(LOCAL, "at=1774098103196&step=next")?;
    assert_eq!(next["at"], next["end"]);
    assert_eq!(
        view(PUBLIC, "at=1774220780415&step=prev")?["at"],
        1774153952742_i64
    );
    Ok(())
}

#[test]
fn archive_uses_assumed_exposure_ticks_without_simulating_retrievals() -> TestResult<()> {
    let archive = case_a::archive::Archive::new(Mode::Reconstruction, true).ok_or("archive")?;
    for (utc, ns, candid, count) in [
        ("2026-03-22T07:35:25.002Z", 222720, "3367316265315015017", 1),
        ("2026-03-26T07:43:20.003Z", 502720, "3371321755315015006", 2),
    ] {
        let ms = utc.parse::<UtcTime>()?.timestamp_millis();
        let bin = UtcTime::from_timestamp(ms / 1000, 0).ok_or("bin")?;
        for (elapsed, expected) in [
            (ms % 1000 * 1_000_000 + ns, None),
            (499_999_999, None),
            (500_000_000, Some(bin)),
        ] {
            let through = bin + chrono::TimeDelta::nanoseconds(elapsed);
            let prefix = archive.prefix(Tai::from_utc(through).ok_or("time")?)?;
            let Evidence::History(history) = &prefix.entries.last().ok_or("exposure")?.evidence
            else {
                return Err("missing archive exposure".into());
            };
            let evaluation = evaluate(&prefix);
            let coverage = evaluation.histories[0].replies.last().ok_or("coverage")?;
            assert_eq!(
                (history.complete_bin_utc, coverage.complete_bin_utc),
                (expected, expected),
                "coverage at {through}"
            );
        }
        let before = format!("at={ms}&ns={}", ns - 1);
        let earlier = view(ARCHIVE, &before)?;
        assert!(!earlier.to_string().contains(candid));
        let hit = view(ARCHIVE, &format!("at={ms}&ns={ns}"))?;
        assert_eq!(hit, view(ARCHIVE, &format!("{before}&step=next"))?);
        assert_eq!(
            hit,
            view(ARCHIVE, &format!("at={ms}&ns={}&step=prev", ns + 1))?
        );
        assert_eq!(hit["ns"], ns);
        let rows = array(&hit["events"][0], "detections")?;
        assert_eq!(rows.len(), count);
        let row = &rows[count - 1];
        assert_eq!(row["candid"], candid);
        assert_eq!(row["observedNs"], ns);
        assert_eq!(row["availableAt"], Value::Null);
        assert_eq!(row["assessment"], "proposed");
        let cutouts = array(row, "cutouts")?;
        assert_eq!(cutouts.len(), 3);
        for slot in cutouts {
            assert!(
                slot["src"].is_null() && slot["receivedAt"].is_null() && slot["note"].is_string()
            );
        }
        assert!(!hit.to_string().contains("data:image"));
        let fixed = format!("at={ms}&ns={ns}&observed={ms}&observedNs={}", ns - 1);
        let hidden = view(ARCHIVE, &fixed)?;
        assert!(!hidden.to_string().contains(candid));
        let stepped = view(ARCHIVE, &format!("{fixed}&step=next"))?;
        assert_eq!(stepped["events"], hit["events"]);
        assert_eq!(stepped["at"], ms);
        assert_eq!(stepped["ns"], ns);
        assert_eq!(stepped["observedNs"], ns);
    }
    let all = view(ARCHIVE, "at=1774569600000")?;
    let event = &all["events"][0];
    assert_eq!(
        event["reports"][2]["mention"]["candid"],
        "3367316265315015017"
    );
    assert_eq!(event["detections"][0]["assessment"], "supported");
    assert_eq!(event["detections"][1]["assessment"], "proposed");

    // Applying a simulated release list to the same reconstructed measurement
    // must not authorize its pixels, even outside the browser projection.
    let prefix = reconstructed_at_first_release()?;
    let evaluation = evaluate(&prefix);
    let detection = evaluation.detections[0].variants[0].measurement;
    let images = case_a::media::releases();
    assert!(matches!(
        media::select(
            &evaluation,
            detection,
            Kind::Science,
            &images,
            case_a::media::verified
        ),
        Slot::Missing
    ));
    Ok(())
}

#[test]
fn pinned_requests_reject_partial_or_mismatched_clocks_before_projecting() {
    let base =
        "set=rust-pilot&revision=p2&mode=strict&clock=received&axis=knowledge&at=1774220780415";
    for query in [
        base.replace("rust-pilot", "rust-irsa"),
        base.replace("p2", "stale"),
        base.replace("revision=p2&", ""),
        base.replace("mode=strict&", ""),
        base.replace("clock=received&", ""),
        base.replace("axis=knowledge&", ""),
        base.replace("received", "unknown"),
        base.replace("strict", "reconstruction"),
        base.replace("knowledge", "observation"),
        format!("{base}&observed=latest"),
        format!("{base}&clock=public"),
        format!("{base}&ns=1000000"),
        format!("{base}&observedNs=1"),
        format!("{base}&ns=1&ns=2"),
        base.replace("1774220780415", "0"),
    ] {
        assert_eq!(
            payload(&case_a::pilot(), Media::Pilot, Some(&query)),
            Err(Error::BadQuery),
            "{query}"
        );
    }
}
