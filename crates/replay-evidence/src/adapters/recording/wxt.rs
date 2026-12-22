//! The EP/WXT alert v4.1.0 profile. Exact decimal tokens and decoded
//! strings feed the edition digest, independent of object layout.
use super::json;
use crate::app::{Rejection, bounded_decimal_id, recording::Edition};
use crate::core::{
    Angle, decimal,
    time::{Format, Rounding, Time},
};
use serde::Serialize;
use serde_json::{json, value::RawValue};
use sha2::{Digest, Sha256};

const SCHEMA: &str =
    "https://gcn.nasa.gov/schema/v4.1.0/gcn/notices/einstein_probe/wxt/alert.schema.json";

#[derive(Default, Serialize)]
struct Notice<'a> {
    schema: String,
    instrument: String,
    mission: Option<String>,
    id: String,
    record_number: Option<&'a str>,
    trigger_time: Option<String>,
    ra: Option<&'a str>,
    dec: Option<&'a str>,
    radius: Option<&'a str>,
    containment: Option<&'a str>,
    systematic: Option<bool>,
    image_energy_range: Option<[&'a str; 2]>,
    net_count_rate: Option<&'a str>,
    image_snr: Option<&'a str>,
    additional_info: Option<String>,
}

fn number(raw: &str) -> Result<f64, &'static str> {
    raw.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && (*n != 0.0 || decimal::equivalent(raw, "0")))
        .ok_or("Invalid WXT number")
}

fn string(raw: &str) -> Result<String, &'static str> {
    serde_json::from_str(raw).map_err(|_| "Invalid WXT string")
}

pub(super) fn has_identity(members: &[(String, &RawValue)]) -> bool {
    members
        .iter()
        .any(|(key, value)| key == "id" && value.get().starts_with('['))
        && members.iter().any(|(key, value)| match key.as_str() {
            "$schema" => string(value.get()).is_ok_and(|s| s == SCHEMA),
            "instrument" => string(value.get()).is_ok_and(|s| s == "WXT"),
            _ => false,
        })
}

pub(super) fn decode(members: json::Fields<'_>) -> Result<Edition, &'static str> {
    let mut notice = Notice::default();
    for (name, value) in members {
        let raw = value.get();
        match name.as_str() {
            "$schema" => notice.schema = string(raw)?,
            "instrument" => notice.instrument = string(raw)?,
            "mission" => notice.mission = Some(string(raw)?),
            "id" => {
                let [token]: [&RawValue; 1] =
                    serde_json::from_str(raw).map_err(|_| "Invalid $.id")?;
                notice.id = json::id(token.get(), Rejection::InvalidEvidence)
                    .map_err(|_| "Invalid $.id")?;
            }
            "record_number" if bounded_decimal_id(raw) => notice.record_number = Some(raw),
            "record_number" => return Err("Invalid $.record_number"),
            "trigger_time" => {
                let time = string(raw)?;
                Time::parse(&time, Format::Utc, Rounding::Exact).ok_or("Invalid $.trigger_time")?;
                notice.trigger_time = Some(time);
            }
            "ra" => notice.ra = Some(raw),
            "dec" => notice.dec = Some(raw),
            "ra_dec_error" => notice.radius = Some(raw),
            "containment_probability" => notice.containment = Some(raw),
            "systematic_included" => {
                notice.systematic =
                    Some(serde_json::from_str(raw).map_err(|_| "Invalid $.systematic_included")?);
            }
            "image_energy_range" => {
                let [lo, hi]: [&RawValue; 2] =
                    serde_json::from_str(raw).map_err(|_| "Invalid $.image_energy_range")?;
                number(lo.get())?;
                number(hi.get())?;
                if !decimal::increasing_nonnegative(lo.get(), hi.get()) {
                    return Err("Invalid $.image_energy_range");
                }
                notice.image_energy_range = Some([lo.get(), hi.get()]);
            }
            "net_count_rate" | "image_snr" => {
                number(raw)?;
                if name == "image_snr" {
                    notice.image_snr = Some(raw);
                } else {
                    notice.net_count_rate = Some(raw);
                }
            }
            "additional_info" => notice.additional_info = Some(string(raw)?),
            _ => return Err("Unsupported WXT field"),
        }
    }
    if notice.schema != SCHEMA
        || notice.instrument != "WXT"
        || notice
            .mission
            .as_deref()
            .is_some_and(|m| !matches!(m, "Einstein Probe" | "EP"))
    {
        return Err("Unsupported WXT schema or reporter");
    }
    if notice.id.is_empty() {
        return Err("Missing $.id");
    }
    let position = match (notice.ra, notice.dec, notice.radius) {
        (None, None, None) => None,
        (Some(ra), Some(dec), radius) => {
            number(ra)?;
            number(dec)?;
            let ra = Angle::right_ascension(ra)?;
            let dec = Angle::declination(dec)?;
            let radius = radius
                .map(|raw| {
                    let value = number(raw)?;
                    if value <= 0.0 || decimal::magnitude(raw, 180).is_gt() {
                        return Err("Invalid $.ra_dec_error");
                    }
                    Ok(value * 3600.0)
                })
                .transpose()?;
            Some(json!({"frame":"ICRS","raDeg":ra,"decDeg":dec,"radiusArcsec":radius}))
        }
        _ => return Err("Incomplete WXT localization"),
    };
    let containment = notice
        .containment
        .map(|raw| {
            let value = number(raw)?;
            if value < 0.0 || decimal::magnitude(raw, 1).is_gt() {
                return Err("Invalid $.containment_probability");
            }
            Ok(value)
        })
        .transpose()?;
    let payload = serde_json::to_vec(&notice).map_err(|_| "Invalid WXT payload")?;
    let mut source = json!({
        "schema":SCHEMA, "containmentProbability":containment, "systematicIncluded":notice.systematic,
    });
    source["triggerTime"] = notice.trigger_time.into();
    source["position"] = position.into();
    Ok(Edition {
        id: notice.id,
        version: notice.record_number.map(String::from),
        edited_on: None,
        payload_sha256: format!("{:x}", Sha256::digest(payload)),
        source,
        gaps: vec![],
    })
}
