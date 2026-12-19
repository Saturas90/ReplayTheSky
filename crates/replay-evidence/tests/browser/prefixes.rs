//! Identical inputs to the Rust serialization checks and cold Chromium runs.
use crate::view::{Media, payload};
use replay_evidence::adapters::case_a;
use replay_evidence::core::media::ZtfRaster;
use replay_evidence::core::{Delivery, Request};
use std::collections::BTreeSet;
use std::error::Error;

pub fn at(
    schedule: &[Delivery<'_>],
    images: Option<&[ZtfRaster<'_>]>,
    cutoff: i64,
) -> Result<String, Box<dyn Error>> {
    let bytes = payload(
        schedule,
        images.map_or(Media::Pilot, Media::Synthetic),
        Some(&format!("at={cutoff}")),
    )
    .map_err(|error| format!("rendering prefix at {cutoff} failed with {error:?}"))?;
    Ok(String::from_utf8(bytes)?)
}

pub fn controls(two_epochs: bool) -> Result<Vec<[String; 3]>, Box<dyn Error>> {
    let (schedule, images) = if two_epochs {
        (case_a::two_epochs(), Some(case_a::media::releases()))
    } else {
        (case_a::pilot(), None)
    };
    let boundaries: BTreeSet<_> = schedule
        .iter()
        .map(|item| item.received_at.timestamp_millis())
        .chain(
            images
                .iter()
                .flatten()
                .map(|r| r.received_at.timestamp_millis()),
        )
        .collect();
    let mut cases = Vec::new();
    for boundary in boundaries {
        for cutoff in [boundary - 1, boundary] {
            let mut changed = schedule.clone();
            for item in &mut changed {
                if item.received_at.timestamp_millis() > cutoff {
                    item.request = Request::Circular("99999".into());
                    item.bytes = b"invalid future reply";
                }
            }
            let mut changed_images = images.clone();
            for image in changed_images.iter_mut().flatten() {
                if image.received_at.timestamp_millis() > cutoff {
                    image.detection.candid = "99999";
                    image.bytes = b"invalid future PNG";
                }
            }
            let replaced = at(&changed, changed_images.as_deref(), cutoff)?;
            changed.retain(|d| d.received_at.timestamp_millis() <= cutoff);
            if let Some(releases) = &mut changed_images {
                releases.retain(|r| r.received_at.timestamp_millis() <= cutoff);
            }
            cases.push([
                at(&schedule, images.as_deref(), cutoff)?,
                replaced,
                at(&changed, changed_images.as_deref(), cutoff)?,
            ]);
        }
    }
    Ok(cases)
}
