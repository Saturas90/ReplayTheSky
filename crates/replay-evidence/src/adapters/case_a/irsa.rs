//! Offline qualification and frozen Case A replay of two direct IRSA packets.

use super::media::{FIRST, OBJECT, SECOND, matches_exposure};
use crate::core::correlation::Evaluation;
use crate::core::media::{Kind, Slot, for_measurement};
use crate::core::{Angle, Detection, UtcTime};
use apache_avro::{Reader, from_value, types::Value};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::hash::{BuildHasher, RandomState};
use std::io::{Read, Write};
use std::path::Path;
use std::time::SystemTime;

#[cfg(test)]
mod tests;

mod image;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

// Embed the independent measurements. Nothing beside an archive can change its expected digest.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Binding {
    utc: String,
    uri: String,
    sha256: String,
    size: usize,
    member: String,
    member_size: usize,
    member_sha256: String,
    object_id: String,
    candid: String,
    pid: String,
    jd: String,
    fid: i32,
    programid: i32,
    jdstartref: f64,
    jdendref: f64,
    products: BTreeMap<String, Product>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Product {
    file: String,
    gzip_sha256: String,
    fits_sha256: String,
    pixels_sha256: String,
    invalid: usize,
    invalid_mask: String,
}

fn expected() -> Result<[Binding; 2]> {
    Ok(serde_json::from_str(include_str!(
        "../../../../../docs/issues/ISSUE-0014/irsa.json"
    ))?)
}

// Required fields only. Serde rejects missing or repeated fields and null cutouts.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Alert<'a> {
    object_id: &'a str,
    candid: i64,
    candidate: Candidate,
    cutout_science: Cutout<'a>,
    cutout_template: Cutout<'a>,
    cutout_difference: Cutout<'a>,
}

#[derive(Deserialize)]
struct Candidate {
    candid: i64,
    pid: i64,
    jd: f64,
    ra: f64,
    dec: f64,
    fid: i32,
    programid: i32,
    jdstartref: f64,
    jdendref: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cutout<'a> {
    file_name: &'a str,
    #[serde(with = "apache_avro::serde::slice")]
    stamp_data: &'a [u8],
}

// Compare the Avro doubles to the frozen positions, but preserve their decimal
// values for matching history rows that could round to the same doubles.
fn frozen_position(candid: &str) -> Result<(Angle, Angle)> {
    let (ra, dec) = match candid {
        FIRST => ("149.9287041", "0.4184451"),
        SECOND => ("149.9286519", "0.4184419"),
        _ => return Err("unknown Case A position".into()),
    };
    Ok((Angle::right_ascension(ra)?, Angle::declination(dec)?))
}

fn check_identity(object: &str, candid: i64, row: &Candidate, binding: &Binding) -> Result<()> {
    let (ra, dec) = frozen_position(&binding.candid)?;
    if object != binding.object_id
        || candid != binding.candid.parse::<i64>()?
        || row.candid != candid
        || row.pid != binding.pid.parse::<i64>()?
        || row.jd != binding.jd.parse::<f64>()?
        || row.ra != ra.value()
        || row.dec != dec.value()
        || row.fid != binding.fid
        || row.programid != binding.programid
        || row.jdstartref != binding.jdstartref
        || row.jdendref != binding.jdendref
    {
        return Err("wrong ZTF detection, exposure, reference or programme".into());
    }
    Ok(())
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn bounded(reader: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err("input exceeds its byte limit".into());
    }
    Ok(bytes)
}

fn packet(reader: impl Read, binding: &Binding) -> Result<Value> {
    let gzip = bounded(reader, binding.size)?;
    if gzip.len() != binding.size || sha256(&gzip) != binding.sha256 {
        return Err("unrecognised IRSA archive".into());
    }
    let bytes = bounded(GzDecoder::new(gzip.as_slice()), 5 * 1024 * 1024)?;
    let mut archive = tar::Archive::new(bytes.as_slice());
    let mut member = None;
    for entry in archive.entries()? {
        let entry = entry?;
        if entry.path_bytes() != binding.member.as_bytes() {
            continue;
        }
        if member.is_some() || !entry.header().entry_type().is_file() {
            return Err("duplicate or non-file alert member".into());
        }
        member = Some(bounded(entry, binding.member_size)?);
    }
    let avro = member.ok_or("missing alert member")?;
    if avro.len() != binding.member_size || sha256(&avro) != binding.member_sha256 {
        return Err("unrecognised Avro packet".into());
    }
    let mut alerts = Reader::new(avro.as_slice()).map_err(|_| "invalid Avro container")?;
    let alert = alerts
        .next()
        .ok_or("missing alert")?
        .map_err(|_| "invalid Avro record")?;
    if alerts.next().is_some() {
        return Err("unexpected data after the alert".into());
    }
    Ok(alert)
}

#[derive(Serialize)]
struct Qualified {
    #[serde(flatten)]
    binding: Binding,
    previews: Previews,
}

fn local_metadata(path: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
        return Err("unexpected Windows reparse point".into());
    }
    Ok(meta)
}

fn archive_name(binding: &Binding) -> Result<&str> {
    let (_, name) = binding.uri.rsplit_once('/').ok_or("missing archive name")?;
    Ok(name)
}

fn open_archive(dir: &Path, name: &str) -> Result<File> {
    let path = dir.join(name);
    if !local_metadata(&path)?.is_file() {
        return Err("expected a local archive file".into());
    }
    Ok(File::open(path)?)
}

type Previews = BTreeMap<&'static str, image::Preview>;

fn verify(reader: impl Read, binding: &Binding) -> Result<Previews> {
    let record = packet(reader, binding)?;
    let alert: Alert<'_> = from_value(&record).map_err(|_| "invalid ZTF alert")?;
    check_identity(alert.object_id, alert.candid, &alert.candidate, binding)?;
    let mut previews = BTreeMap::new();
    for (field, stamp) in [
        ("cutoutScience", alert.cutout_science),
        ("cutoutTemplate", alert.cutout_template),
        ("cutoutDifference", alert.cutout_difference),
    ] {
        let product = binding
            .products
            .get(field)
            .ok_or("missing cutout binding")?;
        let file = format!("{}-{field}.png", binding.candid);
        let preview = image::verify(stamp, product, file)
            .map_err(|err| format!("{field} failed verification ({err})"))?;
        previews.insert(field, preview);
    }
    Ok(previews)
}

fn directory() -> Result<std::path::PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or("missing project root")?;
    let local = root.join(".local");
    let dir = local.join("qualification-0014");
    if !local_metadata(&local)?.is_dir() || !local_metadata(&dir)?.is_dir() {
        return Err("expected local qualification directories".into());
    }
    Ok(dir)
}

const NATIVE: &str = "image/fits, 63 x 63, BITPIX -32, big-endian DN in stored order";
const RENDER: &str = "image/png, first FITS row at top, axis 1 increases right, no sky rotation";
const STRETCH: &str = "Linear 8-bit grey per image, clip to finite 1st and 99th percentiles (floor ranks), round to nearest, transparent invalid samples";

struct Epoch {
    binding: Binding,
    position: (Angle, Angle),
    at: UtcTime,
    previews: Option<Previews>,
}

/// One immutable revision per server process. A failure only affects that
/// archive, and is itself visible only from its simulated delivery onwards.
pub struct Package {
    epochs: [Epoch; 2],
    revision: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Image<'a> {
    #[serde(skip)]
    pub png: &'a [u8],
    #[serde(skip)]
    pub received_at: UtcTime,
    fetched_at: &'a str,
    available_at: Option<UtcTime>,
    archive_sha256: &'a str,
    member: &'a str,
    member_sha256: &'a str,
    pid: &'a str,
    packet_jd: &'a str,
    measurement_jd: &'a str,
    fid: i32,
    programid: i32,
    jdstartref: f64,
    jdendref: f64,
    product: &'a Product,
    preview: &'a image::Preview,
    native: &'static str,
    render: &'static str,
    stretch: &'static str,
}

impl Package {
    pub fn load() -> Result<Self> {
        Self::from_archives(|name| open_archive(&directory()?, name))
    }

    /// Use the embedded basenames, identity and digest pins even with another
    /// offline reader. Missing or rejected bytes never enter the cache.
    pub fn from_archives<R: Read>(open: impl Fn(&str) -> Result<R>) -> Result<Self> {
        let [first, second] = expected()?;
        // The Avro double and the frozen response have different spellings.
        // Pin both independently instead of rounding the history token to f64.
        let epoch = |binding: Binding, candid: &str, jd: &str, at: &str| -> Result<_> {
            if binding.object_id != OBJECT
                || binding.candid != candid
                || binding.jd != jd
                || binding.fid != 1
                || binding.programid != 1
            {
                return Err("invalid IRSA Case A binding".into());
            }
            let previews = open(archive_name(&binding)?)
                .and_then(|reader| verify(reader, &binding))
                .ok();
            Ok(Epoch {
                position: frozen_position(candid)?,
                binding,
                at: at.parse()?,
                previews,
            })
        };
        Ok(Self {
            epochs: [
                epoch(first, FIRST, "2461121.8162616", "2026-03-22T08:05:00Z")?,
                epoch(second, SECOND, "2461125.8217593", "2026-03-26T08:05:00Z")?,
            ],
            // Neither filenames nor the outcome of future checks enter links.
            revision: format!("i-{:016x}", RandomState::new().hash_one(())),
        })
    }

    pub fn revision(&self) -> &str {
        &self.revision
    }

    pub fn changes(&self, cutoff: UtcTime) -> impl Iterator<Item = UtcTime> {
        self.epochs
            .iter()
            .map(|epoch| epoch.at)
            .filter(move |&at| at <= cutoff)
    }

    pub fn select<'a>(
        &'a self,
        evaluation: &Evaluation<'_>,
        d: &'a Detection,
        kind: Kind,
    ) -> (&'a str, Slot<Image<'a>>) {
        // Before delivery even the filename of the quadrant archive is hidden.
        let mut source = "https://irsa.ipac.caltech.edu/onlinehelp/ztf/ztf/overview.html";
        let slot = for_measurement(evaluation, d, |key| {
            if !matches_exposure(d) || d.filter_id != 1 {
                return Slot::Invalid;
            }
            let Some(epoch) = self.epochs.iter().find(|e| {
                e.at <= evaluation.cutoff
                    && e.binding.object_id == key.object_id
                    && e.binding.candid == key.candid
            }) else {
                return Slot::Missing;
            };
            if d.ra_deg != epoch.position.0 || d.dec_deg != epoch.position.1 {
                return Slot::Invalid;
            }
            let b = &epoch.binding;
            source = &b.uri;
            let field = match kind {
                Kind::Template => "cutoutTemplate",
                Kind::Science => "cutoutScience",
                Kind::Difference => "cutoutDifference",
            };
            let Some(preview) = epoch.previews.as_ref().and_then(|p| p.get(field)) else {
                return Slot::Invalid;
            };
            let Some(product) = b.products.get(field) else {
                return Slot::Invalid;
            };
            Slot::Image(Image {
                png: &preview.png,
                received_at: epoch.at,
                fetched_at: &b.utc,
                available_at: None,
                archive_sha256: &b.sha256,
                member: &b.member,
                member_sha256: &b.member_sha256,
                pid: &b.pid,
                packet_jd: &b.jd,
                measurement_jd: &d.jd,
                fid: b.fid,
                programid: b.programid,
                jdstartref: b.jdstartref,
                jdendref: b.jdendref,
                product,
                preview,
                native: NATIVE,
                render: RENDER,
                stretch: STRETCH,
            })
        });
        (source, slot)
    }
}

/// The explicit offline qualification command writes private previews only after
/// both archives pass the same checks as the replay.
pub fn write_report() -> Result<String> {
    let dir = directory()?;
    let qualify = |binding| -> Result<_> {
        let previews = verify(open_archive(&dir, archive_name(&binding)?)?, &binding)?;
        Ok(Qualified { binding, previews })
    };
    let [early, late] = expected()?;
    let verified = [qualify(early)?, qualify(late)?];
    let report = serde_json::json!({
        "source": "ZTF via IRSA",
        "availableAt": null,
        "band": "g",
        "native": NATIVE,
        "invalidMask": "SHA-256 of one byte per sample, 1 for non-finite, 0 otherwise",
        "preview": RENDER,
        "stretch": STRETCH,
        "verified": verified,
    });
    let run = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos();
    let folder = format!("verified-{run}");
    let target = dir.join(&folder);
    fs::create_dir(&target)?;
    for item in &verified {
        for preview in item.previews.values() {
            File::create_new(target.join(&preview.file))?.write_all(&preview.png)?;
        }
    }
    let mut file = File::create_new(target.join("report.json"))?;
    serde_json::to_writer_pretty(&mut file, &report)?;
    Ok(folder)
}
