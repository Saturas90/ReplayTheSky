//! A bound request identifies one installed revision and one chronology.
//! Integer milliseconds drive the browser ruler. A separate integer carries
//! the remaining nanoseconds without passing an exposure through a JS float.
use super::{Error, Media, time};
use replay_evidence::adapters::case_a::archive::Archive;
use replay_evidence::core::time::Tai;
use replay_evidence::core::{Delivery, Mode, UtcTime};
use std::collections::BTreeMap;

pub(super) fn policy(mode: Mode) -> (&'static str, &'static str) {
    match mode {
        Mode::SyntheticReceived => ("synthetic", "received"),
        Mode::StrictPublic => ("strict", "public"),
        Mode::StrictReceived => ("strict", "received"),
        Mode::Reconstruction => ("reconstruction", "public"),
    }
}

fn number(raw: &str) -> Result<i64, Error> {
    if !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::BadQuery);
    }
    raw.parse::<i64>()
        .ok()
        .filter(|&n| n <= 9_007_199_254_740_991)
        .ok_or(Error::BadQuery)
}

fn instant(ms: i64, ns: Option<&str>) -> Result<Tai, Error> {
    let ns = ns.map(number).transpose()?.unwrap_or(0);
    if ns >= 1_000_000 {
        return Err(Error::BadQuery);
    }
    UtcTime::from_timestamp(ms / 1000, ((ms % 1000) * 1_000_000 + ns) as u32)
        .and_then(Tai::from_utc)
        .ok_or(Error::BadQuery)
}

pub(super) fn remainder(utc: UtcTime) -> u32 {
    utc.timestamp_subsec_nanos() % 1_000_000
}

enum Exposure {
    Latest,
    Seek(Tai),
}
pub(super) struct Cursor<'a> {
    pub mode: Mode,
    pub at: Tai,
    pub archive: Archive,
    start: Tai,
    observed: Option<Exposure>,
    step: Option<&'a str>,
}

fn seek(
    at: Tai,
    step: Option<&str>,
    start: Tai,
    end: Tai,
    changes: impl Iterator<Item = Tai>,
) -> Tai {
    match step {
        Some("prev") => changes
            .filter(|&t| start <= t && t < at)
            .max()
            .unwrap_or(start),
        Some("next") => changes.filter(|&t| at < t && t <= end).min().unwrap_or(end),
        _ => at,
    }
}

impl<'a> Cursor<'a> {
    pub fn parse(
        query: Option<&'a str>,
        schedule: &[Delivery<'_>],
        media: Media<'_>,
        source: &str,
        revision: &str,
        start: i64,
        end: i64,
    ) -> Result<Self, Error> {
        let mut args = BTreeMap::new();
        for pair in query.into_iter().flat_map(|q| q.split('&')) {
            let (key, value) = pair.split_once('=').ok_or(Error::BadQuery)?;
            if args.insert(key, value).is_some() {
                return Err(Error::BadQuery);
            }
        }
        let step = args.remove("step");
        if !matches!(step, None | Some("prev" | "next")) {
            return Err(Error::BadQuery);
        }
        let raw_at = args.remove("at").map(number).transpose()?;
        let raw_obs = args.remove("observed");
        let axis = if raw_obs.is_some() {
            "observation"
        } else {
            "knowledge"
        };
        let ns = args.remove("ns");
        let observed_ns = args.remove("observedNs");
        let pinned = !args.is_empty();
        let mode = if pinned {
            if args.remove("set") != Some(source)
                || args.remove("revision") != Some(revision)
                || args.remove("axis") != Some(axis)
                || raw_at.is_none()
            {
                return Err(Error::BadQuery);
            }
            [
                Mode::SyntheticReceived,
                Mode::StrictPublic,
                Mode::StrictReceived,
                Mode::Reconstruction,
            ]
            .into_iter()
            .find(|&mode| {
                let (name, clock) = policy(mode);
                args.get("mode") == Some(&name) && args.get("clock") == Some(&clock)
            })
            .filter(|_| args.len() == 2)
            .ok_or(Error::BadQuery)?
        } else {
            // The original synthetic API accepts millisecond seeks and clamps
            // out-of-range values, including the empty opening probe at zero.
            if ns.is_some() || observed_ns.is_some() {
                return Err(Error::BadQuery);
            }
            Mode::SyntheticReceived
        };
        let initial = if media.is_demo() {
            "2026-03-22T08:01:00Z"
        } else {
            "2026-03-22T04:34:00Z"
        };
        let ms = raw_at.unwrap_or_else(|| time(initial));
        let at = instant(if pinned { ms } else { ms.clamp(start, end) }, ns)?;
        let observed = match raw_obs {
            None if observed_ns.is_none() => None,
            Some(_) if raw_at.is_none() => return Err(Error::BadQuery),
            Some("latest") if step.is_none() && observed_ns.is_none() => Some(Exposure::Latest),
            Some(t) => Some(Exposure::Seek(instant(
                if pinned {
                    number(t)?
                } else {
                    number(t)?.clamp(start, ms.clamp(start, end))
                },
                observed_ns,
            )?)),
            _ => return Err(Error::BadQuery),
        };
        let start = instant(start, None)?;
        let end = instant(end, None)?;
        if !(start..=end).contains(&at)
            || matches!(observed,Some(Exposure::Seek(t)) if !(start..=at).contains(&t))
        {
            return Err(Error::BadQuery);
        }
        let archive =
            Archive::new(mode, !matches!(media, Media::Pilot)).ok_or(Error::InvalidFixture)?;
        let mut cursor = Self {
            mode,
            at,
            archive,
            start,
            observed,
            step,
        };
        // An exposure step must never consult the future knowledge schedule.
        if cursor.observed.is_none() && step.is_some() {
            cursor.at = if mode == Mode::SyntheticReceived {
                let until = if step == Some("prev") { at } else { end };
                let changes = schedule
                    .iter()
                    .map(|d| d.received_at)
                    .chain(media.changes(until.utc().ok_or(Error::BadQuery)?))
                    .filter_map(Tai::from_utc);
                seek(at, step, start, end, changes)
            } else {
                seek(at, step, start, end, cursor.archive.changes())
            };
        }
        Ok(cursor)
    }

    pub fn observation(&self, exposures: impl Iterator<Item = UtcTime>) -> Option<UtcTime> {
        let exposures = exposures.filter_map(Tai::from_utc);
        match self.observed.as_ref()? {
            Exposure::Latest => exposures
                .max()
                .unwrap_or(self.at)
                .clamp(self.start, self.at),
            Exposure::Seek(t) => seek(*t, self.step, self.start, self.at, exposures),
        }
        .utc()
    }
}
