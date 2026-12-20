//! Private Case A previews. The hashes identify the six local Fink PNGs,
//! not an independent match against alert packets or sky coordinates.
use super::media::{FIRST, OBJECT, SECOND, matches_exposure};
use super::{FIRST_RECEIPT, SECOND_RECEIPT};
use crate::adapters::{Object, declination, parse, right_ascension};
use crate::core::correlation::{DetectionKey, Evaluation};
use crate::core::media::{Kind, Slot, ZtfRaster, for_measurement};
use crate::core::{Angle, Detection, UtcTime};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{File, symlink_metadata};
use std::io::Read;
use std::path::{Component, Path};
use std::sync::LazyLock;

#[cfg(test)]
mod tests;

const EVENT_NAME: &str = "EP260321a";

// Independently pin each receipt, candid and PNG in Kind::ALL order.
const EXPECTED: [(&str, &str, [&str; 3]); 2] = [
    (
        FIRST,
        FIRST_RECEIPT,
        [
            "b6d7a6d913624ccf44eb40789cf48f1ffbaa1d1f80cd6c1a1610ee2995ba18d5",
            "1444cd6824791ef320efac9302aab98a746b74c9aae0caadb5046d51f3a150d4",
            "ddf83435c32022161b0c57350ba6530b91230f027cc3c8071e72f5d8f9ba7875",
        ],
    ),
    (
        SECOND,
        SECOND_RECEIPT,
        [
            "f7aa246578cb5d1dfd9fe683e7083e77525a4d0a2c50602393ca3d2968a6caac",
            "c6578442d1c6e2d3bc7078f1c9b78f332bac6b3299b917fb5677dbd3c088fb45",
            "a827e02869279d01f8aaf85e63099b5b17d768b8b654d9e718364f99ba0bb4e7",
        ],
    ),
];

pub fn history_url(object: &str) -> String {
    format!(
        "https://api.ztf.fink-portal.org/api/v1/objects?objectId={object}&columns=i:candid,i:jd,i:fid,i:magpsf,i:sigmapsf,i:ra,i:dec&output-format=json"
    )
}

pub fn cutout_url(object: &str, candid: &str, kind: Kind) -> String {
    format!(
        "https://api.ztf.fink-portal.org/api/v1/cutouts?objectId={object}&candid={candid}&kind={}",
        kind.name()
    )
}

// Only the caller's absolute local directory and reconstructed names are used.
// Check every component, including Windows junctions, before opening a file.
fn read(path: &Path, limit: u64) -> Option<Vec<u8>> {
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return None;
    }
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)))
    {
        return None;
    }
    let mut current = std::path::PathBuf::new();
    for part in path.components() {
        current.push(part);
        if matches!(part, Component::Prefix(_) | Component::RootDir) {
            continue;
        }
        let meta = symlink_metadata(&current).ok()?;
        #[cfg(windows)]
        if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
            return None;
        }
        if current == path {
            if !meta.is_file() || meta.len() > limit {
                return None;
            }
        } else if !meta.is_dir() {
            return None;
        }
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format_version: u32,
    mode: String,
    event: Object<Event>,
    entries: Vec<Box<RawValue>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    name: String,
    known_from: UtcTime,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    provider: String,
    object_id: String,
    candid: String,
    url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    kind: String,
    source: Object<Source>,
    available_at: UtcTime,
    observed_at: String,
    time_precision: String,
    band: String,
    #[serde(deserialize_with = "right_ascension")]
    ra_deg: Angle,
    #[serde(deserialize_with = "declination")]
    dec_deg: Angle,
    mag: f64,
    mag_error: f64,
    cutouts: Vec<Box<RawValue>>,
}

impl Row {
    fn matches(&self, d: &Detection) -> bool {
        self.source.0.provider == "ZTF via Fink"
            && self.source.0.object_id == OBJECT
            && self.source.0.url == history_url(OBJECT)
            && self.time_precision == "nearest second"
            && self.observed_at == d.observed_at.format("%Y-%m-%dT%H:%M:%SZ").to_string()
            && self.band == "g"
            && self.ra_deg == d.ra_deg
            && self.dec_deg == d.dec_deg
            && self.mag == d.mag
            && Some(self.mag_error) == d.sigma_mag
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stamp {
    kind: String,
    available_at: UtcTime,
    path: String,
    source_url: String,
    sha256: String,
}

struct Claim {
    at: UtcTime,
    row: usize,
    valid: bool,
}

struct Frame {
    detection: DetectionKey<'static>,
    kind: Kind,
    claims: Vec<Claim>,
    png: Option<Vec<u8>>,
}

/// Fictional map controls are independent of evidence, receipts and image slots.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleMarker {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    ra_deg: f64,
    dec_deg: f64,
    synthetic: bool,
}

fn decode_samples(bytes: &[u8]) -> Option<Vec<SampleMarker>> {
    #[derive(Deserialize)]
    struct Layer {
        synthetic: bool,
        markers: Vec<Object<SampleMarker>>,
    }

    let layer: Layer = parse(bytes).ok()?;
    if !layer.synthetic || layer.markers.len() > 1000 {
        return None;
    }
    // Both samples and the event use their names as map selection keys.
    let mut markers: Vec<_> = layer
        .markers
        .into_iter()
        .map(|Object(marker)| marker)
        .collect();
    let mut ids = HashSet::from([EVENT_NAME]);
    for marker in &mut markers {
        let trimmed = marker.id.trim();
        if trimmed.len() != marker.id.len() {
            marker.id = trimmed.to_owned();
        }
        if !marker.synthetic
            || !matches!(marker.kind.as_str(), "X-ray" | "Gamma-ray" | "Optical")
            || !(0.0..360.0).contains(&marker.ra_deg)
            || !(-90.0..=90.0).contains(&marker.dec_deg)
            || marker.id.is_empty()
            || marker.id.encode_utf16().count() > 128
            || marker.id.chars().any(char::is_control)
            || !ids.insert(marker.id.as_str())
        {
            return None;
        }
    }
    Some(markers)
}

/// Only an absent package uses the embedded demo's sample layer.
pub fn sample_markers(package: Option<&Package>) -> &[SampleMarker] {
    static EMBEDDED: LazyLock<Vec<SampleMarker>> = LazyLock::new(|| {
        decode_samples(include_bytes!(
            "../../../../../fixtures/ui/sample-markers.json"
        ))
        .expect("valid synthetic map fixture")
    });
    match package {
        Some(package) => &package.markers,
        None => &EMBEDDED,
    }
}

/// Keep package metadata and bytes private. Only select exposes a due preview.
pub struct Package {
    rows: Vec<Row>,
    frames: Vec<Frame>,
    markers: Vec<SampleMarker>,
}

impl Package {
    pub fn load(root: &Path) -> Option<Self> {
        let bytes = read(&root.join("replay.json"), 256 * 1024)?;
        Self::decode(&bytes, |name, limit| read(&root.join(name), limit))
    }

    fn decode(bytes: &[u8], read_file: impl Fn(&str, u64) -> Option<Vec<u8>>) -> Option<Self> {
        let manifest: Manifest = parse(bytes).ok()?;
        let event = manifest.event.0;
        if manifest.format_version != 1 || manifest.mode != "demo" || event.name != EVENT_NAME {
            return None;
        }
        // Decode rows and stamps separately so one malformed record cannot
        // discard a different kind or an earlier exposure.
        let rows: Vec<Row> = manifest
            .entries
            .iter()
            .filter_map(|raw| parse::<Row>(raw.get().as_bytes()).ok())
            .filter(|row| row.kind == "detection")
            .collect();
        let mut frames = Vec::new();
        for (candid, receipt, digests) in EXPECTED {
            let earliest = event
                .known_from
                .max(receipt.parse().expect("fixed Case A receipt"));
            for (kind, digest) in Kind::ALL.into_iter().zip(digests) {
                let name = format!("cutouts/{candid}_{}.png", kind.name());
                let mut claims = Vec::new();
                for (index, row) in rows
                    .iter()
                    .enumerate()
                    .filter(|(_, row)| row.source.0.candid == candid)
                {
                    for stamp in row
                        .cutouts
                        .iter()
                        .filter_map(|raw| parse::<Stamp>(raw.get().as_bytes()).ok())
                        .filter(|stamp| stamp.kind == kind.name())
                    {
                        let at = earliest.max(row.available_at).max(stamp.available_at);
                        if at.timestamp_subsec_nanos().is_multiple_of(1_000_000) {
                            claims.push(Claim {
                                at,
                                row: index,
                                valid: stamp.path == name
                                    && stamp.source_url == cutout_url(OBJECT, candid, kind)
                                    && stamp.sha256 == digest,
                            });
                        }
                    }
                }
                claims.sort_by_key(|claim| claim.at);
                // A second eligible claim makes the slot ambiguous from then on.
                claims.truncate(2);
                let png = claims
                    .first()
                    .filter(|claim| claim.valid)
                    .and_then(|_| read_file(&name, 64 * 1024))
                    .filter(|png| format!("{:x}", Sha256::digest(png)) == digest);
                frames.push(Frame {
                    detection: DetectionKey {
                        object_id: OBJECT,
                        candid,
                    },
                    kind,
                    claims,
                    png,
                });
            }
        }
        let markers = read_file("sample-markers.json", 5 * 1024 * 1024)
            .and_then(|bytes| decode_samples(&bytes))
            .unwrap_or_default();
        Some(Self {
            rows,
            frames,
            markers,
        })
    }

    pub fn changes(&self, cutoff: UtcTime) -> impl Iterator<Item = UtcTime> {
        self.frames
            .iter()
            .flat_map(|frame| &frame.claims)
            .map(|claim| claim.at)
            .filter(move |&at| at <= cutoff)
    }

    pub fn select(
        &self,
        evaluation: &Evaluation<'_>,
        d: &Detection,
        kind: Kind,
    ) -> Slot<ZtfRaster<'_>> {
        for_measurement(evaluation, d, |key| {
            let Some(frame) = self
                .frames
                .iter()
                .find(|f| f.detection == key && f.kind == kind)
            else {
                return Slot::Missing;
            };
            let mut due = frame
                .claims
                .iter()
                .filter(|claim| claim.at <= evaluation.cutoff);
            let Some(first) = due.next() else {
                return Slot::Missing;
            };
            if due.next().is_some() {
                return Slot::Ambiguous;
            }
            match &frame.png {
                Some(bytes) if matches_exposure(d) && self.rows[first.row].matches(d) => {
                    Slot::Image(ZtfRaster {
                        detection: frame.detection,
                        kind,
                        received_at: first.at,
                        bytes,
                    })
                }
                _ => Slot::Invalid,
            }
        })
    }
}
