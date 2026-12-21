use super::{LOCAL_FILE, Publication};
use crate::adapters::json::{check_extra, id, object};
use crate::app::{MAX_DATA_BYTES, Rejection};
use crate::core::{Delivery, Request, UtcTime, reports::ReportClock};
use chrono::Datelike;

fn millis(raw: &str, error: Rejection) -> Result<UtcTime, Rejection> {
    raw.parse::<i64>()
        .ok()
        .and_then(UtcTime::from_timestamp_millis)
        .filter(|t| (0..=9999).contains(&t.year()))
        .ok_or(error)
}

fn string(raw: &str, max: usize, error: Rejection) -> Result<String, Rejection> {
    let text: String = serde_json::from_str(raw).map_err(|_| error)?;
    if text.len() > max {
        return Err(Rejection::TooLarge);
    }
    Ok(text)
}

pub(super) fn decode(
    delivery: &Delivery<'_>,
    clock: ReportClock,
) -> Result<Publication, Rejection> {
    let Request::Circular(expected) = &delivery.request else {
        return Err(Rejection::WrongIdentity);
    };
    parse(delivery.bytes, expected, clock == ReportClock::Received)
}

pub(super) fn document(bytes: &[u8], expected: &str) -> Result<Publication, Rejection> {
    parse(bytes, expected, true)
}

fn parse(bytes: &[u8], expected: &str, include_wrapper: bool) -> Result<Publication, Rejection> {
    if bytes.len() > MAX_DATA_BYTES {
        return Err(Rejection::TooLarge);
    }
    let raw = std::str::from_utf8(bytes).map_err(|_| Rejection::InvalidEvidence)?;
    let fields = object(raw)?;
    let mut report = Publication::default();
    let mut extra_budget = 16_384;
    for (index, (key, value)) in fields.into_iter().enumerate() {
        let raw = value.get();
        let present = (raw != "null").then_some(raw);
        match key.as_str() {
            "circularId" => report.number = id(raw, Rejection::InvalidCircularId)?,
            "version" => {
                report.version = present
                    .map(|s| id(s, Rejection::InvalidVersion))
                    .transpose()?
            }
            "createdOn" => {
                report.created = present
                    .map(|s| millis(s, Rejection::InvalidCreatedOn))
                    .transpose()?
            }
            "editedOn" => {
                report.edited = present
                    .map(|s| millis(s, Rejection::InvalidEditedOn))
                    .transpose()?
            }
            "eventId" => {
                let group = present
                    .map(|s| string(s, 256, Rejection::InvalidEventId))
                    .transpose()?;
                if include_wrapper {
                    report.group = group;
                }
            }
            "format" => {
                report.format = present
                    .map(|s| string(s, 128, Rejection::InvalidFormat))
                    .transpose()?
            }
            "subject" => {
                report.subject = present
                    .map(|s| string(s, 4096, Rejection::InvalidSubject))
                    .transpose()?
            }
            "body" => {
                report.body = present
                    .map(|s| string(s, MAX_DATA_BYTES, Rejection::InvalidBody))
                    .transpose()?
            }
            _ => {
                check_extra(value, 1, &mut extra_budget)?;
                // Locate even a sensitive property by member order. Do not copy
                // attacker-controlled keys or values into diagnostics.
                if include_wrapper {
                    report
                        .gaps
                        .push(format!("$ member {}: unrecognized field", index + 1));
                }
            }
        }
    }
    if report.number.is_empty() {
        return Err(Rejection::InvalidCircularId);
    }
    if expected != LOCAL_FILE && expected != report.number {
        return Err(Rejection::WrongIdentity);
    }
    if report
        .created
        .zip(report.edited)
        .is_some_and(|(a, b)| b < a)
    {
        return Err(Rejection::InvalidEditedOn);
    }
    for (path, missing) in [
        (
            "eventId",
            include_wrapper && report.group.as_deref().is_none_or(|s| s.trim().is_empty()),
        ),
        (
            "subject",
            report
                .subject
                .as_deref()
                .is_none_or(|s| s.trim().is_empty()),
        ),
        (
            "body",
            report.body.as_deref().is_none_or(|s| s.trim().is_empty()),
        ),
        ("version", report.version.is_none()),
        ("createdOn", report.created.is_none()),
        ("editedOn", report.edited.is_none()),
    ] {
        if missing {
            report.gaps.push(format!("$.{path}: unknown or empty"));
        }
    }
    if report.format.as_deref() != Some("text/plain") {
        report
            .gaps
            .push("$.format: missing or unsupported, text extraction skipped".into());
    } else {
        report.claims = super::grammar::extract(report.subject.as_deref(), report.body.as_deref())?;
    }
    Ok(report)
}
