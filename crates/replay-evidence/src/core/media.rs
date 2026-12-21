//! A preview can only accompany its exact eligible ZTF measurement.
use super::correlation::{DetectionKey, Evaluation, MentionState};
use super::{Detection, Mode, UtcTime};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Template,
    Science,
    Difference,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Template, Self::Science, Self::Difference];

    pub fn name(self) -> &'static str {
        match self {
            Self::Template => "Template",
            Self::Science => "Science",
            Self::Difference => "Difference",
        }
    }
}

#[derive(Clone, Copy)]
pub struct ZtfRaster<'a> {
    pub detection: DetectionKey<'a>,
    pub kind: Kind,
    pub received_at: UtcTime,
    pub bytes: &'a [u8],
}

/// One first receipt per scoped byte variant, for both selection and navigation.
pub fn first_releases<'a>(
    releases: &[ZtfRaster<'a>],
    cutoff: UtcTime,
) -> impl Iterator<Item = ZtfRaster<'a>> {
    let mut first = BTreeMap::new();
    for &r in releases.iter().filter(|r| r.received_at <= cutoff) {
        let entry = first.entry((r.detection, r.kind, r.bytes)).or_insert(r);
        entry.received_at = entry.received_at.min(r.received_at);
    }
    first.into_values()
}

pub enum Slot<T> {
    Missing,
    Ambiguous,
    Invalid,
    Image(T),
}

/// Keep ties unresolved, including when one of the possibilities has pixels.
pub fn for_measurement<T>(
    evaluation: &Evaluation<'_>,
    measurement: &Detection,
    lookup: impl FnOnce(DetectionKey<'_>) -> Slot<T>,
) -> Slot<T> {
    // All Case A image releases are scheduled. An archive measurement
    // cannot authorize even the lookup of a matching packet or preview.
    if evaluation.mode != Mode::SyntheticReceived {
        return Slot::Missing;
    }
    let key = DetectionKey {
        object_id: &measurement.object_id,
        candid: &measurement.candid,
    };
    if !evaluation.detections.iter().any(|r| {
        r.key == key
            && r.conflicting_object_ids.is_empty()
            && matches!(r.variants.as_slice(), [only] if only.measurement == measurement)
    }) {
        return Slot::Invalid;
    }
    if evaluation
        .mentions
        .iter()
        .any(|m| m.state == MentionState::Ambiguous && m.matches.contains(&key))
    {
        return Slot::Ambiguous;
    }
    lookup(key)
}

/// Only inspect bytes after limiting the releases to the current prefix.
pub fn select<'a>(
    evaluation: &Evaluation<'_>,
    measurement: &Detection,
    kind: Kind,
    releases: &[ZtfRaster<'a>],
    verify: impl Fn(&[u8], Kind, &Detection) -> bool,
) -> Slot<ZtfRaster<'a>> {
    for_measurement(evaluation, measurement, |key| {
        let mut eligible = first_releases(releases, evaluation.cutoff)
            .filter(|r| r.detection == key && r.kind == kind);
        match (eligible.next(), eligible.next()) {
            (None, _) => Slot::Missing,
            (Some(raster), None) if verify(raster.bytes, kind, measurement) => Slot::Image(raster),
            _ => Slot::Invalid,
        }
    })
}
