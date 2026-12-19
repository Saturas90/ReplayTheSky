use super::{Angle, Detection, Position, decimal};

pub(super) fn compare_to_circle(position: &Position, detection: &Detection) -> Option<(f64, bool)> {
    let radius = position.radius_arcsec.as_ref()?;
    let a = &position.dec_deg;
    let b = &detection.dec_deg;
    // At an exact pole the distance is an arc on a meridian. Compare it
    // before projecting so an on-boundary decimal remains inside.
    if [a, b]
        .iter()
        .any(|angle| angle.value().abs() == 90.0 && decimal::magnitude(angle.decimal(), 90).is_eq())
    {
        return polar_comparison(a, b, radius);
    }
    let distance = separation(
        [position.ra_deg.value(), a.value()],
        [detection.ra_deg.value(), b.value()],
    )?;
    Some((distance, distance <= radius.value()))
}

fn polar_comparison(a: &Angle, b: &Angle, radius: &Angle) -> Option<(f64, bool)> {
    if a == b {
        return Some((0.0, true));
    }
    // With 32 decimal places, even 180 degrees in arcseconds fits in i128.
    // If the exact difference cannot be represented, leave containment open.
    const PLACES: u32 = 32;
    const SCALE: i128 = 10_i128.pow(PLACES);
    let a = decimal::fixed(a.decimal(), PLACES)?;
    let b = decimal::fixed(b.decimal(), PLACES)?;
    let distance = (a - b).abs() * 3600;
    let radius = decimal::fixed(radius.decimal(), PLACES)?;
    Some((distance as f64 / SCALE as f64, distance <= radius))
}

/// Great-circle separation in arcseconds for normalized degree coordinates.
fn separation([ra_a, dec_a]: [f64; 2], [ra_b, dec_b]: [f64; 2]) -> Option<f64> {
    for (ra, dec) in [(ra_a, dec_a), (ra_b, dec_b)] {
        if !(0.0..360.0).contains(&ra) || !(-90.0..=90.0).contains(&dec) {
            return None;
        }
    }
    // Rotate the first point's right ascension to zero and use the cross
    // product norm and dot product of the two unit vectors.
    let (sin_d, cos_d) = (ra_b - ra_a).to_radians().sin_cos();
    let (sin_a, cos_a) = dec_a.to_radians().sin_cos();
    let (sin_b, cos_b) = dec_b.to_radians().sin_cos();
    let x = cos_b * sin_d;
    let y = cos_a * sin_b - sin_a * cos_b * cos_d;
    let dot = sin_a * sin_b + cos_a * cos_b * cos_d;
    Some(x.hypot(y).atan2(dot).to_degrees() * 3600.0)
}
