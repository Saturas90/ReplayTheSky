//! Resolve only direct statements. This reader is an additional derived
//! interpretation of verified fields, independent of the stored extractor.
use super::{
    Reconciled, grammar,
    reconciliation::{pairing, reconcile_with},
};
use crate::adapters::digits;
use crate::app::{Input, Result};
use crate::core::{
    UtcTime,
    assessment::{Link, Scope, Trigger, Withdrawal},
    reconciliation::Pairing,
    reports::{Detail, Reading, Report, ReportClock, Span},
    time::Tai,
};
use chrono::{NaiveDate, NaiveTime};

fn exact_subject(report: &Report) -> Option<&str> {
    let subject = report.subject.as_deref()?.trim();
    let mut names = report.claims.iter().filter(|r| r.kind == "event");
    let name = names.next()?;
    let event = name.target.as_deref()?;
    (name.passage.field == "subject"
        && name.passage.text == subject
        && names.all(|r| r.target.as_deref() == Some(event)))
    .then_some(event)
}

fn withdrawal(report: &Report, body: &str, event: &str) -> Option<Withdrawal> {
    let text = body.trim();
    let (object, target) = text
        .strip_prefix("We withdraw the candidacy of ")?
        .strip_suffix('.')?
        .split_once(" in GCN ")?;
    let (number, version) = target.split_once(" version ")?;
    if !grammar::object(object)
        || !digits(number)
        || !digits(version)
        || number.len() > super::MAX_ID
        || version.len() > super::MAX_ID
        || number == report.number
    {
        return None;
    }
    let start = body.len() - body.trim_start().len();
    Some(Withdrawal {
        event: event.into(),
        object: object.into(),
        number: number.into(),
        version: version.into(),
        passage: Span {
            field: "body",
            role: "withdrawal",
            start,
            end: start + text.len(),
            text: text.into(),
        },
    })
}

fn trigger_time(reading: &Reading) -> Option<Tai> {
    let Detail::Trigger {
        time,
        scale: Some("UTC"),
        date: Some(date),
    } = &reading.detail
    else {
        return None;
    };
    let day = NaiveDate::from_ymd_opt(date.year?, date.month, date.day)?;
    let clock = NaiveTime::parse_from_str(time, "%H:%M:%S").ok()?;
    Tai::from_utc(day.and_time(clock).and_utc())
}

fn link(report: &Report, body: &str, joined: Option<&Pairing>) -> Option<Link> {
    if let Some(pair) = joined {
        return Some(Link {
            events: pair.events.clone(),
            joined: true,
            context: pair.context.clone(),
        });
    }
    let phrase = report
        .subject
        .as_deref()?
        .trim()
        .strip_suffix(" are separate")?;
    // Require the very same two scoped names and whole reference context.
    let pair = pairing(
        &format!("{phrase} are paired"),
        body,
        &report.claims,
        &report.number,
        false,
    )?;
    Some(Link {
        events: pair.events,
        joined: false,
        context: pair.context,
    })
}

fn scope(report: &Report, body: Option<&str>, joined: Option<&Pairing>) -> Scope {
    let mut result = Scope::default();
    let Some(body) = body else { return result };
    if let Some(link) = link(report, body, joined) {
        result.events.extend(link.events.iter().cloned());
        result.link = Some(link);
        return result;
    }
    let subject = exact_subject(report);
    if let Some(event) = subject {
        if let Some(action) = withdrawal(report, body, event) {
            result.withdrawal = Some(action);
            return result;
        }
        // A bare object predicate has no event of its own. Only a whole
        // scoped subject and directly read clauses supply that context.
        if !report
            .claims
            .iter()
            .any(|r| matches!(r.kind, "reference" | "unresolved"))
        {
            for (i, reading) in report.claims.iter().enumerate() {
                if reading.passage.field == "body" && matches!(reading.kind, "proposed" | "denied")
                {
                    result.statements.push((event.into(), i));
                    result.events.insert(event.into());
                }
            }
        }
    }
    for (i, reading) in report.claims.iter().enumerate() {
        if !matches!(reading.kind, "trigger" | "position") {
            continue;
        }
        let local = report
            .claims
            .iter()
            .find(|r| {
                r.kind == "event"
                    && r.passage.field == reading.passage.field
                    && r.passage.start == reading.passage.start
                    && r.passage.end <= reading.passage.end
            })
            .and_then(|r| r.target.as_deref());
        if let Some(event) =
            local.or_else(|| (reading.kind == "trigger").then_some(subject).flatten())
        {
            result.events.insert(event.into());
            if reading.kind == "trigger" {
                result.triggers.push(Trigger {
                    event: event.into(),
                    claim: i,
                    at: trigger_time(reading),
                });
            } else {
                result.positions.push((event.into(), i));
            }
        }
    }
    result
}

pub(crate) fn scoped(
    inputs: &[Input],
    cutoff: UtcTime,
    clock: ReportClock,
) -> Result<(Reconciled, Vec<Scope>)> {
    let mut scopes = vec![];
    let view = reconcile_with(inputs, cutoff, clock, |report, body, joined| {
        scopes.push(scope(report, body, joined));
        Ok(())
    })?;
    Ok((view, scopes))
}
