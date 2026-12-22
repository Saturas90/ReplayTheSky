//! One request can still be pending at the cutoff. Select its result on
//! a second clock boundary before inspecting status or response bytes.
use super::{Fields, INVALID, Input, Topic, decode, field, fields, instant, json, message, topic};
use crate::app::{
    bounded_decimal_id,
    recording::{
        Message,
        comparison::{Poll, PollResult, Scope},
    },
};
use crate::core::UtcTime;
use serde_json::value::RawValue;

fn scope(row: &mut Fields<'_>, topic: Topic) -> Result<Scope, &'static str> {
    let token = |row: &mut Fields<'_>, key| {
        field::<String>(row, key)?
            .filter(|s| bounded_decimal_id(s))
            .ok_or(INVALID)
    };
    match field::<String>(row, "scope")?.as_deref() {
        Some("document") => Ok(Scope::Document {
            id: token(row, "id")?,
            version: row
                .contains_key("version")
                .then(|| token(row, "version"))
                .transpose()?,
        }),
        Some("page") if topic == Topic::Circulars => Ok(Scope::Page {
            page: field::<u32>(row, "page")?
                .filter(|n| *n > 0)
                .ok_or(INVALID)?,
        }),
        Some("archive") if topic == Topic::Wxt => Ok(Scope::Archive),
        _ => Err(INVALID),
    }
}

fn messages(
    row: &mut Fields<'_>,
    poll: &Poll,
    left: &mut usize,
    budget: &mut usize,
) -> Result<Vec<Message>, &'static str> {
    if matches!(poll.scope, Scope::Page { .. }) {
        // A successful index page can establish no document receipt.
        return Ok(vec![]);
    }
    let payloads = row.remove("payloads").ok_or(INVALID)?;
    let payloads = json::array(payloads.get().as_bytes()).map_err(|_| INVALID)?;
    if payloads.is_empty() || (matches!(poll.scope, Scope::Document { .. }) && payloads.len() != 1)
    {
        return Err(INVALID);
    }
    *left = left
        .checked_sub(payloads.len())
        .ok_or("Archive exceeds the message budget")?;
    let mut messages = vec![];
    for raw in payloads {
        let payload = serde_json::from_str::<String>(raw.get()).map_err(|_| INVALID)?;
        let mut decoded = decode(poll.topic, &payload);
        if let Scope::Document { id, version } = &poll.scope
            && let Ok(data) = &decoded
        {
            if id != &data.id {
                decoded = Err("WrongIdentity".into());
            } else if version.is_some() && version != &data.version {
                decoded = Err("WrongVersion".into());
            }
        }
        messages.push(message(&payload, decoded, budget)?);
    }
    Ok(messages)
}

fn result(
    raw: &RawValue,
    clock: &'static str,
    cutoff: Option<UtcTime>,
    poll: &Poll,
    left: &mut usize,
    budget: &mut usize,
) -> Result<PollResult, &'static str> {
    let at = instant(raw, clock)?;
    if at < poll.requested_at {
        return Err(INVALID);
    }
    if cutoff.is_some_and(|end| end < at) {
        return Ok(PollResult::Pending);
    }
    let mut row = fields(raw.get())?;
    row.remove(clock);
    let result = match field::<String>(&mut row, "status")?.as_deref() {
        Some("failed") => PollResult::Failed { at },
        Some("partial") => PollResult::Partial { at },
        Some("empty") => PollResult::Empty { at },
        Some("success") => PollResult::Success {
            at,
            has_more: field(&mut row, "hasMore")?,
            messages: messages(&mut row, poll, left, budget)?,
        },
        _ => return Err(INVALID),
    };
    if !row.is_empty() {
        return Err(INVALID);
    }
    Ok(result)
}

pub(super) fn select(
    input: Input<'_>,
    cutoff: Option<UtcTime>,
    budget: &mut usize,
) -> Result<Vec<Poll>, &'static str> {
    let mut polls = vec![];
    let mut left = 4096;
    for raw in input.rows {
        let requested_at = instant(raw, "requestedAt")?;
        if cutoff.is_some_and(|end| end < requested_at) {
            continue;
        }
        let mut row = fields(raw.get())?;
        row.remove("requestedAt");
        let topic = topic(&mut row)?;
        let mut poll = Poll {
            requested_at,
            topic,
            scope: scope(&mut row, topic)?,
            result: PollResult::Pending,
        };
        if let Some(raw) = row.remove("result") {
            poll.result = result(raw, input.clock, cutoff, &poll, &mut left, budget)?;
        }
        if !row.is_empty() {
            return Err(INVALID);
        }
        polls.push(poll);
    }
    polls.sort_by_key(|poll| poll.requested_at);
    Ok(polls)
}
