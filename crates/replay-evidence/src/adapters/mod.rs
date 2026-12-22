//! Local evidence adapters. The normalized fixture reader remains separate
//! from original Circular JSON and never parses a provider response.
pub mod case_a;
pub mod circulars;
pub mod fink;
mod frozen;
mod https;
mod json;
pub mod recording;
pub mod sqlite;

use crate::core::*;
use serde::{Deserialize, Deserializer, de::Error};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};

// Derived Serde structs also accept positional sequences. Require named
// fields at every object boundary without passing numbers through Value.
struct Object<T>(T);

impl<'de, T: serde::de::DeserializeOwned> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = <&RawValue>::deserialize(d)?.get();
        if !raw.starts_with('{') {
            return Err(D::Error::custom("expected a JSON object"));
        }
        // Nested objects are separate raw documents. Preserve both the field
        // inside this object and the outer array index on a decoding failure.
        serde_path_to_error::deserialize(&mut serde_json::Deserializer::from_str(raw))
            .map(Object)
            .map_err(D::Error::custom)
    }
}

fn token<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let raw = <&RawValue>::deserialize(d)?.get();
    if raw.starts_with('"') {
        serde_json::from_str(raw).map_err(D::Error::custom)
    } else {
        Ok(raw.to_owned())
    }
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

fn decimal_id<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let value = token(d)?;
    if !digits(&value) {
        return Err(D::Error::custom("expected decimal ID digits"));
    }
    Ok(value)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdRow {
    #[serde(rename = "i:candid", deserialize_with = "decimal_id")]
    candid: String,
}

/// Read a projection containing only candidate IDs. The input must be raw JSON.
///
/// A numeric object model cannot be used in place of the provider bytes.
/// ```compile_fail
/// use replay_evidence::adapters::decode_candids;
/// let parsed = serde_json::json!([{"i:candid": 3367316265315015017_u64}]);
/// let _ = decode_candids(&parsed);
/// ```
pub fn decode_candids(bytes: &[u8]) -> serde_json::Result<Vec<String>> {
    let rows: Vec<Object<IdRow>> = serde_json::from_slice(bytes)?;
    Ok(rows.into_iter().map(|Object(row)| row.candid).collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReportInput {
    #[serde(deserialize_with = "decimal_id")]
    circular_id: String,
    published_at: UtcTime,
    trigger_at: Option<UtcTime>,
    event: String,
    paragraph: String,
    paraphrase: String,
    positions: Vec<Object<PositionInput>>,
    mention: Option<Object<MentionInput>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PositionInput {
    instrument: String,
    frame: String,
    shape: String,
    stationary: bool,
    #[serde(deserialize_with = "right_ascension")]
    ra_deg: Angle,
    #[serde(deserialize_with = "declination")]
    dec_deg: Angle,
    radius_arcsec: Option<Box<RawValue>>,
    confidence: f64,
    approximate: bool,
    refines: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ConeInput {
    origin: String,
    #[serde(deserialize_with = "right_ascension")]
    ra_deg: Angle,
    #[serde(deserialize_with = "declination")]
    dec_deg: Angle,
    radius_arcsec: Box<RawValue>,
    objects: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct MentionInput {
    object_id: String,
    rounded_utc: time::ExactUtc,
    band: String,
    mag: f64,
    sigma_mag: f64,
    limit: Object<UpperLimit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct HistoryInput {
    object_id: String,
    complete_bin_utc: Option<time::ExactUtc>,
    rows: Vec<Object<RawDetection>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDetection {
    #[serde(rename = "i:objectId")]
    object_id: String,
    #[serde(rename = "i:candid", deserialize_with = "decimal_id")]
    candid: String,
    #[serde(rename = "i:jd", deserialize_with = "token")]
    jd: String,
    #[serde(rename = "i:ra", deserialize_with = "right_ascension")]
    ra: Angle,
    #[serde(rename = "i:dec", deserialize_with = "declination")]
    dec: Angle,
    #[serde(rename = "i:fid")]
    fid: u32,
    #[serde(rename = "i:magpsf")]
    mag: f64,
    #[serde(rename = "i:sigmapsf")]
    sigma: Option<f64>,
    #[serde(rename = "i:isdiffpos")]
    positive: Option<bool>,
    #[serde(rename = "assumedUtc")]
    assumed_utc: time::ExactUtc,
}

fn validate(condition: bool, path: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("invalid or inconsistent {path}"))
    }
}

fn right_ascension<'de, D: Deserializer<'de>>(d: D) -> Result<Angle, D::Error> {
    Angle::right_ascension(<&RawValue>::deserialize(d)?.get()).map_err(D::Error::custom)
}

fn declination<'de, D: Deserializer<'de>>(d: D) -> Result<Angle, D::Error> {
    Angle::declination(<&RawValue>::deserialize(d)?.get()).map_err(D::Error::custom)
}

fn circular(input: ReportInput, requested: &str, received: UtcTime) -> Result<Circular, String> {
    validate(input.circular_id == requested, "circularId")?;
    validate(input.published_at <= received, "publishedAt")?;
    validate(
        !input.event.trim().is_empty()
            && !input.paraphrase.trim().is_empty()
            && !input.paragraph.trim().is_empty(),
        "report attribution",
    )?;
    let mut positions = Vec::with_capacity(input.positions.len());
    for (index, Object(p)) in input.positions.into_iter().enumerate() {
        let check = |ok, field| validate(ok, &format!("positions[{index}].{field}"));
        let radius_arcsec = p
            .radius_arcsec
            .as_ref()
            .map(|raw| Angle::positive_arcseconds(raw.get()))
            .transpose()
            .map_err(|reason| format!("positions[{index}].radiusArcsec: {reason}"))?;
        check((0.0..=1.0).contains(&p.confidence), "confidence")?;
        check(!p.instrument.trim().is_empty(), "instrument")?;
        check(!p.frame.trim().is_empty(), "frame")?;
        positions.push(Position {
            instrument: p.instrument,
            frame: p.frame,
            shape: p.shape,
            stationary: p.stationary,
            ra_deg: p.ra_deg,
            dec_deg: p.dec_deg,
            radius_arcsec,
            confidence: p.confidence,
            approximate: p.approximate,
            refines: p.refines,
        });
    }
    let mention = input.mention.map(|Object(m)| Mention {
        object_id: m.object_id,
        rounded_utc: m.rounded_utc.0,
        band: m.band,
        mag: m.mag,
        sigma_mag: m.sigma_mag,
        limit: m.limit.0,
    });
    if let Some(m) = &mention {
        validate(
            !m.object_id.trim().is_empty() && !m.band.is_empty() && m.sigma_mag >= 0.0,
            "mention",
        )?;
        validate(
            time::Tai::whole_second(m.rounded_utc).is_some(),
            "roundedUtc",
        )?;
    }
    Ok(Circular {
        number: input.circular_id,
        version: None,
        published_at: input.published_at,
        trigger_at: input.trigger_at,
        event: input.event,
        paragraph: input.paragraph,
        paraphrase: input.paraphrase,
        positions,
        mention,
    })
}

fn ztf_band(filter: u32) -> Option<&'static str> {
    match filter {
        1 => Some("g"),
        2 => Some("r"),
        3 => Some("i"),
        _ => None,
    }
}

fn detection(row: RawDetection, requested: &str, received: UtcTime) -> Result<Detection, String> {
    validate(row.object_id == requested, "i:objectId")?;
    validate(
        row.jd
            .split_once('.')
            .is_some_and(|(day, fraction)| digits(day) && digits(fraction)),
        "i:jd",
    )?;
    let time::ExactUtc(assumed_utc) = row.assumed_utc;
    validate(assumed_utc <= received, "assumedUtc")?;
    validate(row.sigma.is_none_or(|s| s >= 0.0), "i:sigmapsf")?;
    Ok(Detection {
        object_id: row.object_id,
        candid: row.candid,
        jd: row.jd,
        observed_at: assumed_utc,
        time_basis: TimeBasis::AssumedUtcForFixture,
        available_at: None,
        ra_deg: row.ra,
        dec_deg: row.dec,
        filter_id: row.fid,
        band: ztf_band(row.fid),
        mag: row.mag,
        sigma_mag: row.sigma,
        positive_difference: row.positive,
    })
}

fn parse<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice::<Object<T>>(bytes)
        .map(|Object(value)| value)
        .map_err(|e| format!("invalid fixture: {e}"))
}

fn decode(delivery: BorrowedDelivery<'_>, retries: Vec<UtcTime>) -> Result<Receipt, String> {
    decode_entry(
        delivery.request.clone(),
        delivery.bytes,
        delivery.received_at,
        retries,
        None,
    )
}

fn decode_entry(
    request: Request,
    bytes: &[u8],
    at: UtcTime,
    retries: Vec<UtcTime>,
    archive_cutoff: Option<UtcTime>,
) -> Result<Receipt, String> {
    let evidence = decode_evidence(&request, bytes, at, archive_cutoff)?;
    Ok(Receipt {
        request,
        received_at: at,
        sha256: format!("{:x}", Sha256::digest(bytes)),
        bytes: bytes.to_vec(),
        evidence,
        retries,
    })
}

fn decode_evidence(
    request: &Request,
    bytes: &[u8],
    at: UtcTime,
    archive_cutoff: Option<UtcTime>,
) -> Result<Evidence, String> {
    Ok(match request {
        Request::Circular(number) => {
            Evidence::Circular(Box::new(circular(parse(bytes)?, number, at)?))
        }
        Request::Cone(origin) => {
            let reply: ConeInput = parse(bytes)?;
            validate(!origin.is_empty() && reply.origin == *origin, "cone origin")?;
            let radius_arcsec = Angle::positive_arcseconds(reply.radius_arcsec.get())
                .map_err(|reason| format!("radiusArcsec: {reason}"))?;
            validate(
                reply.objects.iter().all(|id| !id.trim().is_empty()),
                "cone objects",
            )?;
            Evidence::Cone(ConeReply {
                origin: reply.origin,
                ra_deg: reply.ra_deg,
                dec_deg: reply.dec_deg,
                radius_arcsec,
                objects: reply.objects,
            })
        }
        Request::History(object) => {
            let reply: HistoryInput = parse(bytes)?;
            validate(
                !object.trim().is_empty() && reply.object_id == *object,
                "history objectId",
            )?;
            let marker = reply.complete_bin_utc.map(|bin| bin.0);
            let complete_bin_utc = if let Some(cutoff) = archive_cutoff {
                // A reconstructed row can precede the end of its rounded bin.
                marker.filter(|&bin| time::complete_bin(bin, cutoff))
            } else {
                validate(
                    marker.is_none_or(|bin| time::complete_bin(bin, at)),
                    "completeBinUtc",
                )?;
                marker
            };
            let rows = reply
                .rows
                .into_iter()
                .enumerate()
                .map(|(index, Object(row))| {
                    detection(row, object, at).map_err(|e| format!("rows[{index}]: {e}"))
                })
                .collect::<Result<_, _>>()?;
            Evidence::History(History {
                object_id: reply.object_id,
                complete_bin_utc,
                rows,
            })
        }
    })
}

pub fn snapshot(schedule: &[Delivery<'_>], cutoff: UtcTime) -> Result<Snapshot, String> {
    snapshot_from(
        schedule.iter().map(|d| BorrowedDelivery {
            received_at: d.received_at,
            request: &d.request,
            bytes: d.bytes,
        }),
        cutoff,
    )
}

fn snapshot_from<'a>(
    schedule: impl Iterator<Item = BorrowedDelivery<'a>>,
    cutoff: UtcTime,
) -> Result<Snapshot, String> {
    let entries = prefix(schedule, cutoff)
        .into_iter()
        .map(|(delivery, retries)| decode(delivery, retries))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Snapshot {
        mode: Mode::SyntheticReceived,
        cutoff,
        conflicting_wxt_triggers: trigger_conflicts(&entries),
        entries,
    })
}
