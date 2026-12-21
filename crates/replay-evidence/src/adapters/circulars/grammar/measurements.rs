use super::{Clause, Detail, MAX_ID, Reading, Scope, digits, event, label};
use crate::core::{Angle, decimal, reconciliation::Location, reports::TriggerDate};
use chrono::{Datelike, NaiveDate, NaiveTime};

fn number(token: &str) -> Option<&str> {
    let unsigned = token.strip_prefix(['+', '-']).unwrap_or(token);
    let valid = unsigned
        .split_once('.')
        .map_or_else(|| digits(unsigned), |(a, b)| digits(a) && digits(b));
    (valid && token.len() <= 32).then_some(token.strip_prefix('+').unwrap_or(token))
}

fn degrees<'a>(c: &'a Clause<'_, '_>, index: usize) -> Option<(&'a str, usize)> {
    let i = index + 1 + usize::from(matches!(c.word(index + 1), "=" | ":"));
    let token = number(c.word(i))?;
    matches!(c.word(i + 1), "deg" | "degrees" | "°").then_some((token, i + 1))
}

fn clock(s: &str) -> Option<String> {
    (s.len() == 8 && NaiveTime::parse_from_str(s, "%H:%M:%S").is_ok() && !s.ends_with(":60"))
        .then(|| s.to_owned())
}

fn scale(s: &str) -> Option<&'static str> {
    match s {
        "UTC" => Some("UTC"),
        "TAI" => Some("TAI"),
        _ => None,
    }
}

// An explicit mission or event may qualify the instrument. Other prefixes
// could be a different observer, object, attribution or instrument.
fn scoped(c: &Clause<'_, '_>, i: usize, name: &str) -> bool {
    let prefix = if i >= 2
        && (c.word(i - 1) == "/"
            || (c.word(i - 2) == "Einstein"
                && c.word(i - 1) == "Probe"
                && name.starts_with("Einstein Probe/")))
    {
        i - 2
    } else {
        i
    };
    prefix == 0
        || (prefix == 1 && c.word(0) == "The")
        || event(c, 0)
            .is_some_and(|(_, last)| prefix == last + 1 + usize::from(c.word(last + 1) == ":"))
}

pub(super) fn trigger(
    c: &Clause<'_, '_>,
    instruments: &[(usize, &'static str)],
) -> Option<Reading> {
    let [(i, name)] = *instruments else {
        return None;
    };
    let [t] = *c.indices("trigger") else {
        return None;
    };
    if t != i + 1 || !scoped(c, i, name) {
        return None;
    }
    let mut at = t + 1;
    let marker = c.word(at);
    if matches!(marker, "at" | ":" | "=" | "ID") {
        at += 1;
    }
    let token = c.word(at);
    let mut claim = if digits(token) && token.len() <= MAX_ID {
        if marker == "at" || at + 1 != c.words.len() {
            return None;
        }
        label("trigger-id", &format!("{name}/{token}"), c.passage())
    } else {
        if marker == "ID" {
            return None;
        }
        let scale = scale(c.word(at + 1));
        let after = at + 1 + usize::from(scale.is_some());
        let date = if after == c.words.len() {
            None
        } else {
            if c.word(after) != "on" {
                return None;
            }
            let (day, year) = if after + 2 == c.words.len() {
                let day = NaiveDate::parse_from_str(c.word(after + 1), "%Y-%m-%d").ok()?;
                (day, Some(day.year()))
            } else if after + 3 == c.words.len() {
                // Use a leap year solely to validate the month/day pair.
                let day = NaiveDate::parse_from_str(
                    &format!("2000 {} {}", c.word(after + 1), c.word(after + 2)),
                    "%Y %B %d",
                )
                .ok()?;
                (day, None)
            } else {
                return None;
            };
            Some(TriggerDate {
                year,
                month: day.month(),
                day: day.day(),
            })
        };
        let mut reading = label("trigger", name, c.passage());
        reading.detail = Detail::Trigger {
            time: clock(token)?,
            scale,
            date,
        };
        reading
    };
    claim.context = vec![c.span("instrument", i, i), c.span("trigger", at, at)];
    Some(claim)
}

fn radius_unit(token: &str) -> Option<(u32, u32)> {
    Some(match token {
        "arcsec" | "arcseconds" | "″" => (1, 648_000),
        "arcmin" | "arcminutes" | "′" => (60, 10_800),
        "deg" | "degrees" | "°" => (3600, 180),
        _ => return None,
    })
}

/// Recover exact tokens only from an already accepted position. In
/// particular, the projected f64 can round a radius over the cap down to 20.
pub(in crate::adapters::circulars) fn location(
    claim: usize,
    reading: &Reading,
) -> Option<Location<'_>> {
    let Detail::Position {
        frame,
        radius_arcsec,
        ..
    } = reading.detail
    else {
        return None;
    };
    let source = &reading.passage.text;
    let words = super::tokens(source, 0);
    let c = Clause {
        field: "body",
        source,
        words: &words,
    };
    let ra = degrees(&c, *c.indices("RA").first()?)?.0;
    let dec = degrees(&c, *c.indices("Dec").first()?)?.0;
    let radius = if radius_arcsec.is_some() {
        let start = *c.indices("radius").first()? + 1;
        let i = (start..words.len()).find(|&i| number(c.word(i)).is_some())?;
        let token = number(c.word(i))?;
        let (factor, _) = radius_unit(c.word(i + 1))?;
        // Decimal mantissas in this grammar have at most 32 digits.
        let places = token.split_once('.').map_or(0, |(_, tail)| tail.len());
        let scaled = token.replace('.', "").parse::<u128>().ok()? * u128::from(factor);
        let mut exact = format!("{scaled:0width$}", width = places + 1);
        if places > 0 {
            exact.insert(exact.len() - places, '.');
        }
        Some(Angle::positive_arcseconds(&exact).ok()?)
    } else {
        None
    };
    Some(Location {
        claim,
        passage: &reading.passage,
        event: event(&c, 0).map(|(event, _)| event),
        instrument: reading.target.as_deref()?,
        frame,
        centre: [
            Angle::right_ascension(ra).ok()?,
            Angle::declination(dec).ok()?,
        ],
        radius,
    })
}

pub(super) fn position(
    c: &Clause<'_, '_>,
    instruments: &[(usize, &'static str)],
) -> Option<Reading> {
    let [(instrument, name)] = *instruments else {
        return None;
    };
    let [ra] = *c.indices("RA") else {
        return None;
    };
    let [dec] = *c.indices("Dec") else {
        return None;
    };
    if instrument >= ra
        || !scoped(c, instrument, name)
        || c.words[instrument + 1..ra].iter().any(|w| {
            !matches!(
                w.text,
                ":" | ","
                    | "located"
                    | "localized"
                    | "the"
                    | "source"
                    | "at"
                    | "reports"
                    | "reported"
                    | "a"
                    | "position"
                    | "is"
                    | "of"
                    | "refined"
                    | "("
                    | ")"
                    | "J2000"
            )
        })
    {
        return None;
    }
    let (a, end_ra) = degrees(c, ra)?;
    let (b, end_dec) = degrees(c, dec)?;
    if dec != end_ra + 1 + usize::from(c.word(end_ra + 1) == ",")
        || decimal::magnitude(a, 360).is_ge()
    {
        return None;
    }
    let ra_deg = Angle::right_ascension(a).ok()?.value();
    let dec_deg = Angle::declination(b).ok()?.value();
    let mut reading = label("position", name, c.passage());
    reading.context = vec![
        c.span("instrument", instrument, instrument),
        c.span("coordinates", ra, end_dec),
    ];
    let frame = match &*c.indices("J2000") {
        [] => None,
        &[i] if c.word(i) == "J2000" => {
            reading.context.push(c.span("frame", i, i));
            Some("J2000")
        }
        _ => return None,
    };
    let mut approximate = false;
    let mut confidence_percent = None;
    let radius_arcsec = match &*c.indices("radius") {
        // A degree token is insufficient when followed by a rate, a
        // competing frame or a qualification outside the grammar.
        [] if c.words[end_dec + 1..]
            .iter()
            .all(|w| matches!(w.text, "," | "(" | ")" | "J2000")) =>
        {
            None
        }
        &[r] if r > end_dec => {
            // Restrict attachment to the same coordinate suffix. A second
            // object or another measurement cannot donate its uncertainty.
            if c.words[end_dec + 1..r].iter().any(|w| {
                !matches!(
                    w.text,
                    "," | "(" | ")" | "J2000" | "with" | "a" | "an" | "error"
                )
            }) {
                return None;
            }
            let mut j = r + 1;
            if matches!(c.word(j), "=" | ":" | "of" | "is") {
                j += 1;
            }
            if matches!(c.word(j), "about" | "approximately" | "~") {
                approximate = true;
                j += 1;
            }
            let token = number(c.word(j))?;
            let (factor, maximum) = radius_unit(c.word(j + 1))?;
            if decimal::magnitude(token, maximum).is_gt() {
                return None;
            }
            let radius = Angle::positive_arcseconds(token).ok()?.value() * f64::from(factor);
            if c.words[j + 2..].iter().any(|w| {
                !matches!(
                    w.text,
                    "," | "("
                        | ")"
                        | "at"
                        | "%"
                        | "confidence"
                        | "statistical"
                        | "systematic"
                        | "and"
                        | "including"
                        | "errors"
                        | "error"
                        | "uncertainty"
                        | "uncertainties"
                ) && number(w.text).is_none()
            }) {
                return None;
            }
            match &*c.indices("%") {
                [] if !c.words[j + 2..].iter().any(|w| number(w.text).is_some()) => {}
                &[p] if p > j + 2
                    && c.word(p + 1) == "confidence"
                    && c.words[j + 2..]
                        .iter()
                        .filter(|w| number(w.text).is_some())
                        .count()
                        == 1 =>
                {
                    let percent = number(c.word(p - 1))?;
                    let value = percent.parse::<f64>().ok()?;
                    if value <= 0.0 || decimal::magnitude(percent, 100).is_gt() {
                        return None;
                    }
                    confidence_percent = Some(value);
                }
                _ => return None,
            }
            reading.context.push(c.span("radius", r, c.words.len() - 1));
            Some(radius)
        }
        _ => return None,
    };
    reading.detail = Detail::Position {
        ra_deg,
        dec_deg,
        frame,
        radius_arcsec,
        approximate,
        confidence_percent,
    };
    Some(reading)
}

/// Only two controlled forms carry context across a sentence boundary. The
/// reported limit cannot inherit the timestamp of a later detection.
pub(super) fn photometry(
    c: &Clause<'_, '_>,
    scope: &Scope<'_>,
    explicit: Option<usize>,
) -> Option<Reading> {
    let subject = if let Some(i) = explicit {
        c.words[i]
    } else {
        scope.single()?
    };
    let words: Vec<_> = c.words.iter().map(|w| w.text).collect();
    let band_ok = |band: &str| matches!(band, "g" | "r" | "i");
    if let [
        "The",
        "earlier",
        band,
        "exposure",
        "gave",
        "only",
        "a",
        "limit",
        "of",
        m,
        "mag",
    ] = words[..]
    {
        if !band_ok(band) {
            return None;
        }
        let mut claim = label("upper-limit", subject.text, c.passage());
        claim.detail = Detail::Photometry {
            band: band.into(),
            mag: number(m)?.parse().ok()?,
            sigma_mag: None,
            date: None,
            time: None,
            scale: None,
        };
        claim.context.push(subject.subject(c.field));
        return Some(claim);
    }
    let first = usize::from(explicit == Some(0));
    if !c.word(first).eq_ignore_ascii_case("on") || c.word(first + 2) != "at" {
        return None;
    }
    let date = c.word(first + 1);
    if date.len() != 10 || NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
        return None;
    }
    let time = clock(c.word(first + 3))?;
    let scale = scale(c.word(first + 4));
    let mut j = first + 4 + usize::from(scale.is_some());
    if c.word(j) == "," {
        j += 1;
    }
    if first == 0 {
        if c.word(j) != "it" && c.word(j) != subject.text {
            return None;
        }
        j += 1;
    }
    if c.word(j) != "measured" || !band_ok(c.word(j + 1)) || c.word(j + 2) != "=" {
        return None;
    }
    let mag = number(c.word(j + 3))?.parse().ok()?;
    let sigma_mag = match words.get(j + 4..)? {
        ["mag"] => None,
        ["±", sigma, "mag"] => Some(number(sigma)?.parse::<f64>().ok().filter(|v| *v >= 0.0)?),
        _ => return None,
    };
    let mut claim = label("measurement", subject.text, c.passage());
    claim.detail = Detail::Photometry {
        band: c.word(j + 1).into(),
        mag,
        sigma_mag,
        date: Some(date.into()),
        time: Some(time),
        scale,
    };
    claim.context.push(subject.subject(c.field));
    Some(claim)
}
