//! Offline test input for tests/browser.mjs. Only the test runner receives these views.
#[path = "../tests/browser/overview.rs"]
mod overview;
#[path = "../tests/browser/prefixes.rs"]
mod prefixes;
#[path = "browser/view.rs"]
pub mod view;

use replay_evidence::adapters::case_a;
use replay_evidence::core::{Delivery, Request};
use std::error::Error;

fn media_controls() -> Result<serde_json::Value, Box<dyn Error>> {
    let schedule = case_a::two_epochs();
    let [_, _, _, first, report, ..] = schedule.as_slice() else {
        return Err("media controls require the first history and follow-up report".into());
    };
    let images: [_; 6] = case_a::media::releases()
        .try_into()
        .map_err(|_| "media controls require two image trios")?;
    let report = report.received_at.timestamp_millis();
    let end = images[5].received_at.timestamp_millis();
    // Both ID1 integers enter the reader as unquoted raw history tokens.
    let adjacent = std::str::from_utf8(first.bytes)
        .map_err(|error| format!("invalid UTF-8 in the first history fixture: {error}"))?
        .replace("3367316265315015017", "3367316265315015018");
    let red = adjacent
        .replace(r#""i:fid": 1"#, r#""i:fid": 2"#)
        .replace("19.699455", "18.5");
    let failures = [
        (0, images[3].bytes),
        (1, &b"invalid PNG"[..]),
        (2, images[0].bytes),
    ]
    .into_iter()
    .map(|(index, bytes)| {
        let mut failed = images;
        failed[index].bytes = bytes;
        prefixes::at(&schedule, Some(&failed), report)
    })
    .collect::<Result<Vec<_>, _>>()?;
    // Both alternatives add the same request to the original schedule.
    let extra = Delivery {
        bytes: adjacent.as_bytes(),
        ..first.clone()
    };
    let mut extended = schedule;
    let extra_index = extended.len();
    extended.push(extra);
    let ambiguous = prefixes::at(&extended, Some(&images), report)?;
    extended[extra_index].bytes = red.as_bytes();
    let bands = prefixes::at(&extended, Some(&images), end)?;
    Ok(serde_json::json!({"ambiguous": ambiguous, "bands": bands, "failures": failures}))
}

fn main() -> Result<(), Box<dyn Error>> {
    // Apply the correlation test's A6 control to raw fixture bytes and request scopes.
    let rename = |s: &str| {
        s.replace("ZTF26aaonmha", "ZTFcontrol")
            .replace("3367316265315015017", r#""0000123""#)
            .replace("44075", "75757")
            .replace("44084", "84848")
            .replace("0.4184451", "0.419")
    };
    let pilot = case_a::pilot();
    let bytes: Vec<_> = pilot
        .iter()
        .map(|d| {
            std::str::from_utf8(d.bytes)
                .map(rename)
                .map_err(|error| format!("invalid UTF-8 in fixture {:?}: {error}", d.request))
        })
        .collect::<Result<_, _>>()?;
    let mut ordered: Vec<_> = pilot
        .iter()
        .zip(&bytes)
        .map(|(item, text)| Delivery {
            received_at: item.received_at,
            bytes: text.as_bytes(),
            request: match &item.request {
                Request::Circular(id) => Request::Circular(rename(id)),
                Request::Cone(id) => Request::Cone(rename(id)),
                Request::History(id) => Request::History(rename(id)),
            },
        })
        .collect();
    let [_, refinement, detection, _, report, ..] = ordered.as_slice() else {
        return Err("A6 controls require the refinement, detection and follow-up report".into());
    };
    let cutoffs = [refinement, detection, report].map(|d| d.received_at.timestamp_millis());
    let forward = cutoffs
        .into_iter()
        .map(|at| prefixes::at(&ordered, None, at))
        .collect::<Result<Vec<_>, _>>()?;
    ordered.reverse();
    let a6: Vec<_> = forward
        .into_iter()
        .zip(cutoffs)
        .map(|(first, at)| prefixes::at(&ordered, None, at).map(|second| [first, second]))
        .collect::<Result<_, _>>()?;
    serde_json::to_writer(
        std::io::stdout().lock(),
        &serde_json::json!({
            "overview": overview::controls()?, "time1": prefixes::controls(false)?, "a6": a6,
            "imageTime1": prefixes::controls(true)?, "media": media_controls()?,
            "field": overview::field_controls()?,
        }),
    )?;
    Ok(())
}
