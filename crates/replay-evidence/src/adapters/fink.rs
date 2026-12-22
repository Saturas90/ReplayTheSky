//! Fink REST arrays. A cone row supplies an object name only. The history
//! decoder requires the requested identity on every individual measurement.
mod https;
pub use https::FinkHttps;

use super::{
    circulars::{Reconciled, ztf_object},
    digits, json, ztf_band,
};
use crate::app::{MAX_DATA_BYTES, Rejection, StoreError};
use crate::core::{
    Angle, UtcTime, decimal,
    lookup::{
        Circle, ConeRow, Description, Lookup, Measurement, ObjectId, Origin, Page, PageState, Plan,
        Quarantine, Scope, Synthetic,
    },
    reconciliation::{Anchor, Status},
    reports::Detail,
    time,
};
use chrono::NaiveDateTime;
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

// gcn-text-1 supplies signed decimal notation without an exponent. Coalesce
// equal parameters without passing precise coordinates through binary64.
fn canonical(token: &str) -> String {
    let unsigned = token.trim_start_matches('-');
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let mut result = String::new();
    if token.starts_with('-') && !(whole.is_empty() && fraction.is_empty()) {
        result.push('-');
    }
    result.push_str(if whole.is_empty() { "0" } else { whole });
    if !fraction.is_empty() {
        result.push('.');
        result.push_str(fraction);
    }
    result
}

/// Select by the same exact receipt digest used by the pinned workspace link.
/// A report's other editions and the rest of the revision never donate seeds.
pub fn plan(view: &Reconciled, report_sha256: &str) -> crate::app::Result<Plan> {
    let cutoff = time::Tai::from_utc(view.cases.cutoff).ok_or(StoreError::InvalidRecord)?;
    let analysis = &view.reconciliation;
    let (index, report) = view
        .cases
        .reports
        .iter()
        .enumerate()
        .find(|(_, report)| {
            report.receipt().is_some_and(|receipt| {
                receipt.sha256 == report_sha256
                    && time::Tai::from_utc(receipt.received_at).is_some_and(|t| t <= cutoff)
            })
        })
        .filter(|(i, _)| analysis.versions.get(*i) == Some(&Status::Current))
        .ok_or(StoreError::InvalidOperation)?;
    let mut plan = Plan {
        scope: Scope {
            policy: analysis.search_policy,
            report: index,
            report_sha256: report_sha256.into(),
            report_cutoff: view.cases.cutoff,
        },
        seeds: BTreeMap::new(),
        descriptions: vec![],
    };
    for work in &analysis.work {
        if work.origin.report != index || work.deferred.is_some() {
            continue;
        }
        let radius = work
            .radius_arcsec_decimal
            .as_deref()
            .ok_or(StoreError::InvalidRecord)?;
        let [ra, dec] = work.centre_deg_decimal.each_ref();
        if Angle::right_ascension(ra).is_err()
            || Angle::declination(dec).is_err()
            || Angle::positive_arcseconds(radius).is_err()
            || decimal::magnitude(radius, 20).is_gt()
        {
            return Err(StoreError::InvalidRecord);
        }
        let query = Lookup::Cone(Circle {
            centre_deg: [canonical(ra), canonical(dec)],
            radius_arcsec: canonical(radius),
        });
        plan.seeds
            .entry(query)
            .or_default()
            .push(Origin::Position(work.origin));
    }
    for (claim, reading) in report.claims.iter().enumerate() {
        if !matches!(reading.kind, "proposed" | "measurement" | "upper-limit") {
            continue;
        }
        let object = reading
            .target
            .as_deref()
            .filter(|s| ztf_object(s))
            .ok_or(StoreError::InvalidRecord)?;
        let anchor = Anchor {
            report: index,
            claim,
        };
        plan.seeds
            .entry(Lookup::History(ObjectId(object.into())))
            .or_default()
            .push(Origin::Named(anchor));
        if reading.kind == "measurement"
            && let Detail::Photometry {
                band,
                date,
                time,
                scale,
                ..
            } = &reading.detail
        {
            let utc = match (date, time, scale) {
                (Some(day), Some(clock), Some("UTC")) => {
                    NaiveDateTime::parse_from_str(&format!("{day} {clock}"), "%Y-%m-%d %H:%M:%S")
                        .ok()
                        .map(|t| t.and_utc())
                }
                _ => None,
            };
            // Recover precision only from the accepted gcn-text-1 clause.
            let (_, magnitude) = reading
                .passage
                .text
                .split_once('=')
                .ok_or(StoreError::InvalidRecord)?;
            let photometry = magnitude
                .trim()
                .strip_suffix("mag")
                .ok_or(StoreError::InvalidRecord)?;
            let mut values = photometry
                .split('±')
                .map(|s| s.trim().trim_start_matches('+'));
            let mag = values.next().ok_or(StoreError::InvalidRecord)?;
            let places = mag.split_once('.').map_or(0, |(_, tail)| tail.len());
            plan.descriptions.push(Description {
                anchor,
                object: ObjectId(object.into()),
                utc,
                band: band.clone(),
                mag: mag.into(),
                sigma_mag: values.next().map(str::to_owned),
                rounding: format!("5e-{}", places + 1),
            });
        }
    }
    Ok(plan)
}

type Problem = (&'static str, &'static str);
type Record<'a> = BTreeMap<String, &'a RawValue>;

fn required<'a>(fields: &Record<'a>, name: &'static str) -> Result<&'a str, Problem> {
    fields
        .get(name)
        .map(|v| v.get())
        .filter(|v| *v != "null")
        .ok_or((name, "Missing field"))
}

fn decimal_token<'a>(fields: &Record<'a>, name: &'static str) -> Result<&'a str, Problem> {
    let token = required(fields, name)?;
    if token.len() > 64
        || !token.parse::<f64>().is_ok_and(f64::is_finite)
        || !decimal::supported_precision(token)
    {
        return Err((name, "Invalid decimal"));
    }
    Ok(token)
}

fn coordinates(fields: &Record<'_>) -> Result<[Angle; 2], Problem> {
    let ra = decimal_token(fields, "i:ra")?;
    let dec = decimal_token(fields, "i:dec")?;
    if decimal::magnitude(ra, 360).is_ge() || decimal::fixed(ra, 32).is_none() {
        return Err(("i:ra", "Unsupported right ascension"));
    }
    if decimal::fixed(dec, 32).is_none() {
        return Err(("i:dec", "Unsupported declination precision"));
    }
    Ok([
        Angle::right_ascension(ra).map_err(|e| ("i:ra", e))?,
        Angle::declination(dec).map_err(|e| ("i:dec", e))?,
    ])
}

const METADATA: [&str; 6] = [
    "i:isdiffpos",
    "i:pid",
    "i:drb",
    "i:rb",
    "i:drbversion",
    "i:rbversion",
];
const HISTORY: [&str; 6] = ["i:ra", "i:dec", "i:jd", "i:fid", "i:magpsf", "i:sigmapsf"];
const DECIMAL_METADATA: &[&str] = &["i:drb", "i:rb"];

fn metadata(fields: &Record<'_>) -> Result<BTreeMap<&'static str, String>, Problem> {
    let mut result = BTreeMap::new();
    for key in METADATA {
        let Some(token) = fields.get(key).map(|v| v.get()).filter(|v| *v != "null") else {
            continue;
        };
        let error = (key, "Unsupported metadata");
        let value = match key {
            "i:pid" => json::id(token, Rejection::InvalidEvidence).map_err(|_| error)?,
            _ if DECIMAL_METADATA.contains(&key) => decimal_token(fields, key)?.into(),
            _ => {
                if token.len() > 128 || token.starts_with(['[', '{']) {
                    return Err(error);
                }
                if token.starts_with('"') {
                    serde_json::from_str::<String>(token).map_err(|_| error)?
                } else {
                    token.into()
                }
            }
        };
        result.insert(key, value);
    }
    Ok(result)
}

fn row(
    page: &mut Page,
    index: usize,
    raw: &RawValue,
    control: Option<&Synthetic>,
) -> Result<(), Problem> {
    let entries = json::object(raw.get()).map_err(|_| ("$", "Invalid object or duplicate key"))?;
    let mut fields = Record::new();
    let mut budget = 16_384;
    for (member, (key, value)) in entries.into_iter().enumerate() {
        if matches!(key.as_str(), "i:objectId" | "i:candid" | "i:ra" | "i:dec")
            || (matches!(page.query, Lookup::History(_))
                && (HISTORY.contains(&key.as_str()) || METADATA.contains(&key.as_str())))
        {
            fields.insert(key, value);
        } else {
            json::check_extra(value, 1, &mut budget)
                .map_err(|_| ("$", "Invalid nested value or duplicate key"))?;
            page.unknown_fields.push((index, member));
        }
    }
    let object = serde_json::from_str::<String>(required(&fields, "i:objectId")?)
        .ok()
        .filter(|s| ztf_object(s))
        .ok_or(("i:objectId", "Invalid ZTF object"))?;
    let candid = || {
        json::id(required(&fields, "i:candid")?, Rejection::InvalidEvidence)
            .map_err(|_| ("i:candid", "Expected exact decimal ID"))
    };
    let Lookup::History(requested) = &page.query else {
        if fields.contains_key("i:candid") {
            candid()?;
        }
        if fields.contains_key("i:ra") || fields.contains_key("i:dec") {
            coordinates(&fields)?;
        }
        page.objects.push(ConeRow {
            row: index,
            object_id: ObjectId(object),
        });
        return Ok(());
    };
    if object != requested.as_str() {
        return Err(("i:objectId", "Wrong object for request"));
    }
    let candid = candid()?;
    let jd = decimal_token(&fields, "i:jd")?;
    if !digits(jd)
        && !jd
            .split_once('.')
            .is_some_and(|(a, b)| digits(a) && digits(b))
    {
        return Err(("i:jd", "Expected decimal Julian date"));
    }
    let filter_id = required(&fields, "i:fid")?
        .parse::<u32>()
        .map_err(|_| ("i:fid", "Invalid filter"))?;
    let mag = decimal_token(&fields, "i:magpsf")?;
    let sigma_mag = if fields.get("i:sigmapsf").is_some_and(|v| v.get() != "null") {
        let token = decimal_token(&fields, "i:sigmapsf")?;
        if token.starts_with('-') {
            return Err(("i:sigmapsf", "Negative uncertainty"));
        }
        Some(token.to_owned())
    } else {
        None
    };
    let synthetic_start_utc = control.and_then(|m| m.start_utc_by_candid.get(&candid).copied());
    let centre = coordinates(&fields)?;
    page.detections.push(Measurement {
        row: index,
        object_id: ObjectId(object),
        candid,
        jd: jd.to_owned(),
        filter_id,
        band: ztf_band(filter_id),
        ra_deg: centre[0].decimal().to_owned(),
        dec_deg: centre[1].decimal().to_owned(),
        centre,
        mag: mag.into(),
        sigma_mag,
        metadata: metadata(&fields)?,
        decimal_metadata: DECIMAL_METADATA,
        synthetic_start_utc,
    });
    Ok(())
}

/// Decode one successful, one-based page. An empty array establishes a
/// completed empty page only with PageState::Last. Invalid rows are not absence.
pub fn decode(
    query: &Lookup,
    bytes: &[u8],
    received_at: UtcTime,
    number: u32,
    state: PageState,
    synthetic: Option<&Synthetic>,
) -> Result<Page, Rejection> {
    if bytes.len() > MAX_DATA_BYTES {
        return Err(Rejection::TooLarge);
    }
    if bytes.is_empty() {
        return Err(Rejection::Empty);
    }
    let complete_bin_utc = synthetic.and_then(|s| s.complete_bin_utc);
    if number == 0
        || complete_bin_utc.is_some_and(|bin| {
            !time::complete_bin(bin, received_at) || matches!(query, Lookup::Cone(_))
        })
        || synthetic.is_some_and(|s| s.start_utc_by_candid.values().any(|at| *at > received_at))
    {
        return Err(Rejection::InvalidEvidence);
    }
    let mut page = Page {
        query: query.clone(),
        number,
        state,
        received_at,
        sha256: format!("{:x}", Sha256::digest(bytes)),
        synthetic: synthetic.is_some(),
        complete_bin_utc,
        objects: vec![],
        detections: vec![],
        quarantine: vec![],
        unknown_fields: vec![],
    };
    for (index, raw) in json::array(bytes)?.into_iter().enumerate() {
        if let Err((field, reason)) = row(&mut page, index, raw, synthetic) {
            page.quarantine.push(Quarantine {
                row: index,
                field,
                reason,
            });
        }
    }
    Ok(page)
}
