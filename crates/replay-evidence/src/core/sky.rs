//! Earth-facing coordinates for the sky charts. All inputs are already
//! eligible at the same cutoff. Screen distances never enter the assessment.
use super::{Position, correlation::Cone};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Overview {
    pub x: f64,
    pub y: f64,
}

impl Overview {
    pub fn from_position(position: &Position) -> Self {
        let dec = position.dec_deg.value();
        // The zero meridian is the common representative of all RAs at a pole.
        let ra = if dec.abs() == 90.0 {
            0.0
        } else {
            position.ra_deg.value()
        };
        Self {
            x: 720.0 - 2.0 * ra,
            y: 180.0 - 2.0 * dec,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SmallCircle {
    base: [f64; 3],
    east: [f64; 3],
    north: [f64; 3],
}

impl SmallCircle {
    pub fn from_position(position: &Position) -> Option<Self> {
        let radius = position.radius_arcsec.as_ref()?.value() / 3600.0;
        if radius >= 180.0 {
            return None;
        }
        let dec = position.dec_deg.value();
        let ra = if dec.abs() == 90.0 {
            0.0
        } else {
            position.ra_deg.value()
        };
        let (sa, ca) = ra.to_radians().sin_cos();
        let (sb, cb) = dec.to_radians().sin_cos();
        let (sr, cr) = radius.to_radians().sin_cos();
        Some(Self {
            base: [cb * ca * cr, cb * sa * cr, sb * cr],
            east: [-sa * sr, ca * sr, 0.0],
            north: [-sb * ca * sr, -sb * sa * sr, cb * sr],
        })
    }
}

pub struct Directions<'a> {
    pub eligible: Vec<&'a Cone<'a>>,
    pub current: Vec<&'a Cone<'a>>,
    pub preferred: Option<&'a Cone<'a>>,
}

/// Keep instrument layers separate. Only an explicit refinement within the
/// same case displaces an older solution. A tie must not depend on input order.
pub fn directions<'a>(event: &str, cones: &'a [Cone<'a>]) -> Directions<'a> {
    let eligible: Vec<_> = cones
        .iter()
        .filter(|c| {
            c.event == event
                && c.position.frame == "J2000"
                && c.position.stationary
                && c.position.shape == "circle"
        })
        .collect();
    let current: Vec<_> = eligible
        .iter()
        .copied()
        .filter(|c| {
            !eligible.iter().any(|other| {
                other.source.received_at >= c.source.received_at
                    && other.position.instrument == c.position.instrument
                    && other.position.refines.as_deref() == Some(&c.origin)
                    && other.origin != c.origin
            })
        })
        .collect();
    let mut focal = current
        .iter()
        .copied()
        .filter(|c| c.position.instrument == "FXT");
    let preferred = match current.as_slice() {
        [one] => Some(*one),
        _ => focal.next().filter(|_| focal.next().is_none()),
    };
    Directions {
        eligible,
        current,
        preferred,
    }
}
