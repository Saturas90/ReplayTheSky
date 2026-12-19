use super::{Position, decimal};
use serde::Serialize;

/// A validated angle with its numerical projection and decimal request scope.
#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct Angle {
    value: f64,
    #[serde(skip)]
    token: String,
}

impl Angle {
    pub fn value(&self) -> f64 {
        self.value
    }

    pub(crate) fn decimal(&self) -> &str {
        &self.token
    }

    pub(crate) fn into_decimal(self) -> String {
        self.token
    }

    pub(crate) fn right_ascension(token: &str) -> Result<Self, &'static str> {
        let value = decimal_value(token)?;
        let mantissa = token.split_once(['e', 'E']).map_or(token, |(base, _)| base);
        if token.starts_with('-') && mantissa.bytes().any(|b| matches!(b, b'1'..=b'9')) {
            return Err("negative RA degrees");
        }
        match decimal::magnitude(token, 360) {
            std::cmp::Ordering::Greater => Err("RA exceeds 360 degrees"),
            std::cmp::Ordering::Equal => Ok(Self {
                value: 0.0,
                token: "0".into(),
            }),
            std::cmp::Ordering::Less => Ok(Self {
                value: value.min(360.0_f64.next_down()),
                token: token.into(),
            }),
        }
    }

    pub(crate) fn declination(token: &str) -> Result<Self, &'static str> {
        let value = decimal_value(token)?;
        if decimal::magnitude(token, 90).is_gt() {
            return Err("Dec outside ±90 degrees");
        }
        Ok(Self {
            value,
            token: token.into(),
        })
    }

    pub(crate) fn positive_arcseconds(token: &str) -> Result<Self, &'static str> {
        let value = decimal_value(token)?;
        if value <= 0.0 {
            return Err("expected a finite positive radius in arcseconds");
        }
        Ok(Self {
            value,
            token: token.into(),
        })
    }
}

impl PartialEq for Angle {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value && decimal::equivalent(&self.token, &other.token)
    }
}

fn decimal_value(token: &str) -> Result<f64, &'static str> {
    token
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or("expected a finite decimal angle")
}

pub(super) enum PositionDecision<'a> {
    Query {
        centre: [&'a Angle; 2],
        radius: &'a Angle,
    },
    Deferred(&'static str),
}

pub(super) fn decide(position: &Position) -> PositionDecision<'_> {
    decide_region(
        position.stationary,
        &position.frame,
        &position.shape,
        [&position.ra_deg, &position.dec_deg],
        position.radius_arcsec.as_ref(),
    )
}

pub(super) fn decide_region<'a>(
    stationary: bool,
    frame: &str,
    shape: &str,
    centre: [&'a Angle; 2],
    radius: Option<&'a Angle>,
) -> PositionDecision<'a> {
    use PositionDecision::{Deferred, Query};

    if !stationary {
        return Deferred("Only stationary targets are supported");
    }
    if frame != "J2000" {
        return Deferred("Only the J2000 frame is supported");
    }
    if shape != "circle" {
        return Deferred("Only a circle is supported");
    }
    let Some(radius) = radius else {
        return Deferred("The radius is unknown");
    };
    if decimal::magnitude(&radius.token, 20).is_gt() {
        return Deferred("The radius exceeds 20 arcsec");
    }
    Query { centre, radius }
}
