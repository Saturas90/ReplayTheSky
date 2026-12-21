use replay_evidence::core::{
    UtcTime,
    time::{Format::*, Rounding::*, Scale, Tai, Time},
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn tai(utc: &str) -> TestResult<Tai> {
    Tai::from_utc(utc.parse()?).ok_or_else(|| format!("no TAI conversion for {utc}").into())
}

#[test]
fn time1_tracks_continuous_tai_through_the_utc_leap_second() -> TestResult {
    // IAU SOFA Time Scale and Calendar Tools, rev. 1.63: 21:25:10.5 TAI.
    assert_eq!(
        tai("2006-01-15T21:24:37.5Z")?.nanoseconds(),
        1_137_360_310_500_000_000
    );
    for (utc, ticks) in [
        ("2016-12-31T23:59:59Z", 1_483_228_835_000_000_000),
        ("2016-12-31T23:59:60Z", 1_483_228_836_000_000_000),
        ("2017-01-01T00:00:00Z", 1_483_228_837_000_000_000),
    ] {
        assert_eq!(tai(utc)?.nanoseconds(), ticks);
        assert_eq!(tai(utc)?.utc(), Some(utc.parse::<UtcTime>()?));
    }
    Ok(())
}

#[test]
fn calendar_offsets_julian_noon_and_midnight_are_scale_specific() -> TestResult {
    for (raw, format, utc) in [
        ("2451545.0", Jd(Scale::Utc), "2000-01-01T12:00:00Z"),
        ("2451545.0", Jd(Scale::Tai), "2000-01-01T11:59:28Z"),
        // This and the first Case A exposure project to the same binary64.
        (
            "2461121.8162615999",
            Jd(Scale::Utc),
            "2026-03-22T07:35:25.002231360Z",
        ),
        ("51603.0", Mjd(Scale::Utc), "2000-02-29T00:00:00Z"),
        ("57754.0", Mjd(Scale::Utc), "2017-01-01T00:00:00Z"),
        ("2457754.5", Jd(Scale::Utc), "2017-01-01T00:00:00Z"),
        (
            "2457754.49999",
            Jd(Scale::Utc),
            "2016-12-31T23:59:60.13599Z",
        ),
        ("57754.00042", Mjd(Scale::Tai), "2016-12-31T23:59:60.288Z"),
        ("57754.00043", Mjd(Scale::Tai), "2017-01-01T00:00:00.152Z"),
        (
            "2017-01-01T00:59:60.25+01:00",
            Utc,
            "2016-12-31T23:59:60.25Z",
        ),
        ("2016-12-31T18:30:00-05:30", Utc, "2017-01-01T00:00:00Z"),
        ("41317", Mjd(Scale::Utc), "1972-01-01T00:00:00Z"),
        ("61584", Mjd(Scale::Tai), "2027-06-27T23:59:23Z"),
    ] {
        let value = Time::parse(raw, format, Exact)
            .ok_or_else(|| format!("could not parse {raw} as {format:?}"))?;
        assert_eq!(value.earliest, tai(utc)?, "{raw}");
        assert_eq!(value.latest.utc(), Some(utc.parse()?), "{raw}");
    }
    Ok(())
}

#[test]
fn eligibility_waits_for_the_entire_outward_rounded_interval() -> TestResult {
    for (raw, format, rounding, earliest, latest) in [
        (
            "2026-03-22T04:32:32.742Z",
            Utc,
            Exact,
            "2026-03-22T04:32:32.742Z",
            "2026-03-22T04:32:32.742Z",
        ),
        (
            "2017-01-01T00:00:00Z",
            Utc,
            Rounded,
            "2016-12-31T23:59:60.5Z",
            "2017-01-01T00:00:00.5Z",
        ),
        (
            "2016-12-31T23:59:60Z",
            Utc,
            Truncated,
            "2016-12-31T23:59:60Z",
            "2017-01-01T00:00:00Z",
        ),
        (
            "2017-01-01T00:00:00.000000000Z",
            Utc,
            Rounded,
            "2016-12-31T23:59:60.999999999Z",
            "2017-01-01T00:00:00.000000001Z",
        ),
        (
            "2017-01-01T00:00:00.0000000001Z",
            Utc,
            Exact,
            "2017-01-01T00:00:00Z",
            "2017-01-01T00:00:00.000000001Z",
        ),
        (
            "57754",
            Mjd(Scale::Utc),
            Rounded,
            "2016-12-31T12:00:00.5Z",
            "2017-01-01T12:00:00Z",
        ),
        (
            "2457754.4",
            Jd(Scale::Utc),
            Truncated,
            "2016-12-31T21:36:00.9Z",
            "2017-01-01T00:00:00Z",
        ),
        (
            "57754.0000000000000001",
            Mjd(Scale::Utc),
            Exact,
            "2017-01-01T00:00:00Z",
            "2017-01-01T00:00:00.000000001Z",
        ),
    ] {
        let time = Time::parse(raw, format, rounding)
            .ok_or_else(|| format!("could not parse {raw} as {format:?}"))?;
        assert_eq!(time.earliest, tai(earliest)?, "{raw}");
        assert_eq!(time.latest, tai(latest)?, "{raw}");
        if time.earliest != time.latest {
            assert!(!time.available_by(time.earliest), "{raw}");
        }
        assert!(time.available_by(tai(latest)?), "{raw}");
        let before = if latest == "2017-01-01T00:00:00Z" {
            tai("2016-12-31T23:59:60.999999999Z")?
        } else {
            let utc = latest.parse::<UtcTime>()? - chrono::TimeDelta::nanoseconds(1);
            Tai::from_utc(utc).ok_or("time just before eligibility is outside TAI coverage")?
        };
        assert!(!time.available_by(before), "{raw}");
    }
    Ok(())
}

#[test]
fn invalid_or_uncovered_times_cannot_authorize_a_comparison() {
    for (raw, format, rounding) in [
        ("2017-01-01T00:00:00", Utc, Exact),
        ("2017-01-01T00:00:00-00:00", Utc, Exact),
        ("2019-02-29T00:00:00Z", Utc, Exact),
        ("2016-12-31T23:58:60Z", Utc, Exact),
        ("2016-12-31T23:59:60+01:00", Utc, Exact),
        ("2017-01-01T23:59:60Z", Utc, Exact),
        ("1972-01-01T00:00:00Z", Utc, Rounded),
        ("2027-06-27T23:59:59Z", Utc, Truncated),
        ("2027-06-28T00:00:00Z", Utc, Exact),
        ("57754", Mjd(Scale::Unknown), Exact),
        ("2451545.0", Jd(Scale::Unknown), Exact),
        ("41317", Mjd(Scale::Tai), Exact),
        ("61584.001", Mjd(Scale::Tai), Exact),
        ("61584", Mjd(Scale::Utc), Exact),
        ("57754.", Mjd(Scale::Utc), Exact),
        ("57754.1e-1", Mjd(Scale::Utc), Exact),
        ("9223372036854775807", Mjd(Scale::Tai), Truncated),
        ("999999999999999999999", Jd(Scale::Utc), Exact),
        (
            "57754.999999999999999999999999999999999999999",
            Mjd(Scale::Utc),
            Exact,
        ),
    ] {
        assert!(Time::parse(raw, format, rounding).is_none(), "{raw}");
    }
}
