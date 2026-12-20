//! Offline check for the two pinned IRSA quadrant archives in Case A.
#![forbid(unsafe_code)]

use apache_avro::{Reader, from_value, types::Value};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::SystemTime;

#[path = "qualify_ztf/image.rs"]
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
        "../../../docs/issues/ISSUE-0014/irsa.json"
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

fn check_identity(object: &str, candid: i64, row: &Candidate, binding: &Binding) -> Result<()> {
    if object != binding.object_id
        || candid != binding.candid.parse::<i64>()?
        || row.candid != candid
        || row.pid != binding.pid.parse::<i64>()?
        || row.jd != binding.jd.parse::<f64>()?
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
    previews: BTreeMap<&'static str, image::Preview>,
}

fn local_metadata(path: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
        return Err("unexpected Windows reparse point".into());
    }
    Ok(meta)
}

fn qualify(dir: &Path, binding: Binding) -> Result<Qualified> {
    let (_, name) = binding.uri.rsplit_once('/').ok_or("missing archive name")?;
    let path = dir.join(name);
    if !local_metadata(&path)?.is_file() {
        return Err("expected a local archive file".into());
    }
    let record = packet(File::open(path)?, &binding)?;
    let alert: Alert<'_> = from_value(&record).map_err(|_| "invalid ZTF alert")?;
    check_identity(alert.object_id, alert.candid, &alert.candidate, &binding)?;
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
    Ok(Qualified { binding, previews })
}

fn main() -> Result<()> {
    if std::env::args_os().nth(1).is_some() {
        return Err("this offline check takes no arguments".into());
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or("missing project root")?;
    let local = root.join(".local");
    let dir = local.join("qualification-0014");
    if !local_metadata(&local)?.is_dir() || !local_metadata(&dir)?.is_dir() {
        return Err("expected local qualification directories".into());
    }
    let [early, late] = expected()?;
    let verified = [qualify(&dir, early)?, qualify(&dir, late)?];
    let report = serde_json::json!({
        "source": "ZTF via IRSA",
        "availableAt": null,
        "band": "g",
        "native": "image/fits, 63 x 63, BITPIX -32, big-endian DN in stored order",
        "invalidMask": "SHA-256 of one byte per sample, 1 for non-finite, 0 otherwise",
        "preview": "image/png, first FITS row at top, axis 1 increases right, no sky rotation",
        "stretch": "Linear 8-bit grey per image, clip to finite 1st and 99th percentiles (floor ranks), round to nearest, transparent invalid samples",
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
    writeln!(
        std::io::stdout().lock(),
        "Verified both IRSA trios in {folder}"
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_changed_archive_and_stop_after_the_first_excess_byte() -> Result<()> {
        use apache_avro::{Schema, Writer};
        use flate2::{Compression, write::GzEncoder};

        let [mut binding, _] = expected()?;
        let mut writer = Writer::new(&Schema::Long, Vec::new())?;
        writer.append_value(42_i64)?;
        let avro = writer.into_inner()?;
        binding.member = "synthetic.avro".into();
        binding.member_size = avro.len();
        binding.member_sha256 = sha256(&avro);
        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        let mut header = tar::Header::new_gnu();
        header.set_size(avro.len() as u64);
        archive.append_data(&mut header, &binding.member, avro.as_slice())?;
        let mut gzip = archive.into_inner()?.finish()?;
        binding.size = gzip.len();
        binding.sha256 = sha256(&gzip);
        assert_eq!(packet(gzip.as_slice(), &binding)?, Value::Long(42));

        let mut oversized = gzip.as_slice().chain(&[1, 2][..]);
        assert!(packet(&mut oversized, &binding).is_err());
        assert_eq!(oversized.into_inner().1, &[2]);

        // Changing gzip MTIME preserves the size and the entire decoded packet.
        gzip[4] ^= 1;
        assert!(packet(gzip.as_slice(), &binding).is_err());
        Ok(())
    }

    #[test]
    fn reject_other_epoch_and_one_unit_changes_to_either_candid() -> Result<()> {
        let [early, late] = expected()?;
        let id = 3_367_316_265_315_015_017;
        let mut row = Candidate {
            candid: id,
            pid: early.pid.parse()?,
            jd: early.jd.parse()?,
            fid: 1,
            programid: 1,
            jdstartref: early.jdstartref,
            jdendref: early.jdendref,
        };
        let object = "ZTF26aaonmha";
        check_identity(object, id, &row, &early)?;
        assert!(check_identity("ZTF26aaonmhb", id, &row, &early).is_err());
        assert!(check_identity(object, id, &row, &late).is_err());
        assert!(check_identity(object, id + 1, &row, &early).is_err());
        row.candid += 1;
        assert!(check_identity(object, id, &row, &early).is_err());
        assert!(check_identity(object, id + 1, &row, &early).is_err());
        Ok(())
    }
}
