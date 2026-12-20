//! Pinned UTC / TAI conversion. UTC fractions of a Julian day use the
//! actual length of that UTC date, including its leap second (SOFA quasi-JD).
use super::UtcTime;
use chrono::DateTime;
use serde::{Deserialize, Deserializer, de::Error};

// Effective UTC midnight (MJD) and TAI − UTC (seconds), derived from
// https://hpiers.obspm.fr/iers/bul/bulc/Leap_Second.dat, retrieved 2026-12-20.
pub const VERSION: &str = "IERS Bulletin 72 (July 2026)";
const EXPIRY_MJD: i64 = 61584; // 2027-06-28, exclusive in UTC
const OFFSETS: &[(i64, i64)] = &[
    (41317, 10),
    (41499, 11),
    (41683, 12),
    (42048, 13),
    (42413, 14),
    (42778, 15),
    (43144, 16),
    (43509, 17),
    (43874, 18),
    (44239, 19),
    (44786, 20),
    (45151, 21),
    (45516, 22),
    (46247, 23),
    (47161, 24),
    (47892, 25),
    (48257, 26),
    (48804, 27),
    (49169, 28),
    (49534, 29),
    (50083, 30),
    (50630, 31),
    (51179, 32),
    (53736, 33),
    (54832, 34),
    (56109, 35),
    (57204, 36),
    (57754, 37),
];
const UNIX_MJD: i64 = 40587;
const DAY: i64 = 86_400;
const NS: i64 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    Utc,
    Tai,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// RFC 3339 with an explicit offset, precision in decimal seconds.
    Utc,
    Jd(Scale),
    Mjd(Scale),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    Exact,
    Rounded,
    Truncated,
}

// Also allow the end boundary to measure the last supported UTC day.
fn midnight(day: i64, scale: Scale) -> Option<i64> {
    if !(OFFSETS[0].0..=EXPIRY_MJD).contains(&day) {
        return None;
    }
    let offset = match scale {
        Scale::Utc => OFFSETS.iter().rev().find(|(d, _)| *d <= day)?.1,
        Scale::Tai => 0,
        Scale::Unknown => return None,
    };
    Some(((day - UNIX_MJD) * DAY + offset) * NS)
}

/// Continuous nanoseconds since 1970-01-01 00:00:00 TAI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tai(i64);

impl Tai {
    pub fn nanoseconds(self) -> i64 {
        self.0
    }

    pub fn from_utc(at: UtcTime) -> Option<Self> {
        let day = at.timestamp().div_euclid(DAY) + UNIX_MJD;
        let second = at.timestamp().rem_euclid(DAY);
        let nanos = i64::from(at.timestamp_subsec_nanos());
        // Chrono encodes :60 as :59 with at least one billion nanoseconds.
        if nanos >= NS && second != DAY - 1 {
            return None;
        }
        let ticks = midnight(day, Scale::Utc)? + second * NS + nanos;
        (ticks < midnight(day + 1, Scale::Utc)?).then_some(Self(ticks))
    }

    pub(crate) fn whole_second(at: UtcTime) -> Option<Self> {
        Self::from_utc(at).filter(|t| t.0 % NS == 0)
    }

    pub fn utc(self) -> Option<UtcTime> {
        let second = self.0 / NS;
        let nanos = (self.0 % NS) as u32;
        for &(day, offset) in OFFSETS.iter().rev() {
            let start = (day - UNIX_MJD) * DAY;
            if second >= start + offset {
                return UtcTime::from_timestamp(second - offset, nanos);
            }
            // Each transition in this table inserted one second.
            if second == start + offset - 1 {
                return UtcTime::from_timestamp(start - 1, NS as u32 + nanos);
            }
        }
        None
    }
}

/// A closed envelope in integer ticks. The fractional text retains the
/// source resolution, including trailing zeros and digits below one tick.
#[derive(Debug)]
pub struct Time<'a> {
    pub raw: &'a str,
    pub fraction: &'a str,
    pub format: Format,
    pub rounding: Rounding,
    pub version: &'static str,
    pub earliest: Tai,
    pub latest: Tai,
}

enum Origin {
    Second(i64),
    Day(i64, Scale),
}

impl Origin {
    fn endpoint(&self, n: i128, d: i128, upper: bool) -> Option<Tai> {
        let (start, width, fraction) = match *self {
            Self::Second(start) => (start, NS, n),
            Self::Day(day, scale) => {
                // Move to the endpoint's date before applying its day length.
                let day = day.checked_add(i64::try_from(n.div_euclid(d)).ok()?)?;
                let start = midnight(day, scale)?;
                let width = match scale {
                    Scale::Utc => midnight(day + 1, scale)? - start,
                    Scale::Tai => DAY * NS,
                    Scale::Unknown => return None,
                };
                (start, width, n.rem_euclid(d))
            }
        };
        let scaled = fraction * i128::from(width);
        let ticks = if upper {
            -(-scaled).div_euclid(d)
        } else {
            scaled.div_euclid(d)
        };
        let ticks = start.checked_add(i64::try_from(ticks).ok()?)?;
        let coverage = midnight(OFFSETS[0].0, Scale::Utc)?..midnight(EXPIRY_MJD, Scale::Utc)?;
        coverage.contains(&ticks).then_some(Tai(ticks))
    }
}

impl<'a> Time<'a> {
    /// Accept up to 23 fractional digits. Reject ambiguous inputs, unsupported
    /// scales and bounds outside the pinned UTC interval.
    pub fn parse(raw: &'a str, format: Format, rounding: Rounding) -> Option<Self> {
        let (origin, fraction) = match format {
            Format::Utc => {
                if !raw.is_ascii() || raw.ends_with("-00:00") {
                    return None;
                }
                let at = DateTime::parse_from_rfc3339(raw).ok()?.to_utc();
                let start = Tai::from_utc(at)?.0 - i64::from(at.timestamp_subsec_nanos()) % NS;
                let fraction = match raw.split_once('.') {
                    Some((_, tail)) => tail.split_once(['Z', 'z', '+', '-'])?.0,
                    None => "",
                };
                (Origin::Second(start), fraction)
            }
            Format::Jd(scale) | Format::Mjd(scale) => {
                let (day, fraction) = raw.split_once('.').unwrap_or((raw, ""));
                if raw.ends_with('.') || !day.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                (Origin::Day(day.parse().ok()?, scale), fraction)
            }
        };
        // Twice the resolution represents half-ties exactly. At 23 places,
        // even 2 × 10^23 × 86401 × 10^9 fits in i128.
        if fraction.len() > 23 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let d = 2 * 10_i128.pow(fraction.len() as u32);
        let mut n = if fraction.is_empty() {
            0
        } else {
            2 * fraction.parse::<i128>().ok()?
        };
        if matches!(format, Format::Jd(_)) {
            // MJD = JD − 2400000.5. Normalize across midnight in endpoint().
            n -= 2_400_000 * d + d / 2;
        }
        let (lower, upper) = match rounding {
            Rounding::Exact => (n, n),
            Rounding::Rounded => (n - 1, n + 1),
            Rounding::Truncated => (n, n + 2),
        };
        Some(Self {
            raw,
            fraction,
            format,
            rounding,
            version: VERSION,
            earliest: origin.endpoint(lower, d, false)?,
            latest: origin.endpoint(upper, d, true)?,
        })
    }

    pub fn available_by(&self, cutoff: Tai) -> bool {
        self.latest <= cutoff
    }
}

/// Check the source token before conversion to Chrono can drop sub-nanosecond
/// digits or turn an unknown offset into UTC.
pub(crate) struct ExactUtc(pub UtcTime);

impl<'de> Deserialize<'de> for ExactUtc {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Time::parse(&raw, Format::Utc, Rounding::Exact)
            .filter(|t| t.earliest == t.latest)
            .and_then(|t| t.earliest.utc())
            .map(Self)
            .ok_or_else(|| D::Error::custom("expected a supported, exact UTC nanosecond"))
    }
}

pub(crate) fn complete_bin(bin: UtcTime, received: UtcTime) -> bool {
    let (Some(t), Some(end)) = (Tai::whole_second(bin), Tai::from_utc(received)) else {
        return false;
    };
    end.0 - t.0 >= NS / 2
}

/// Measurement attachment resolves half-ties toward the later UTC second.
pub(super) fn rounds_to(observed: UtcTime, reported: UtcTime) -> bool {
    let (Some(at), Some(t)) = (Tai::from_utc(observed), Tai::whole_second(reported)) else {
        return false;
    };
    (-NS / 2..NS / 2).contains(&(at.0 - t.0))
}
