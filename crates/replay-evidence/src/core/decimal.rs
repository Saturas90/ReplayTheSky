use std::cmp::Ordering;

struct Parts<'a> {
    negative: bool,
    digits: String,
    integer_len: usize,
    exponent: &'a str,
}

impl<'a> Parts<'a> {
    fn parse(token: &'a str) -> Self {
        let unsigned = token.trim_start_matches('-');
        let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
        Self {
            negative: token.starts_with('-'),
            digits: mantissa.replace('.', ""),
            integer_len: mantissa.find('.').unwrap_or(mantissa.len()),
            exponent,
        }
    }

    fn significand(&self) -> &str {
        self.digits.trim_start_matches('0')
    }

    fn offset(&self) -> i64 {
        self.integer_len as i64 - (self.digits.len() - self.significand().len()) as i64
    }

    fn order(&self) -> Option<i64> {
        self.exponent
            .parse::<i64>()
            .ok()?
            .checked_add(self.offset())
    }
}

/// Compare the magnitude of a validated decimal token to a positive integer.
/// Compare digit counts first, then significands with trailing zeros removed.
/// Even very long exponents require no allocation proportional to their value.
pub(crate) fn magnitude(token: &str, limit: u32) -> Ordering {
    let parts = Parts::parse(token);
    let significant = parts.significand();
    if significant.is_empty() {
        return Ordering::Less;
    }
    let order = parts.order().unwrap_or_else(|| {
        if parts.exponent.starts_with('-') {
            i64::MIN
        } else {
            i64::MAX
        }
    });
    let bound = limit.to_string();
    order.cmp(&(bound.len() as i64)).then_with(|| {
        significant
            .trim_end_matches('0')
            .cmp(bound.trim_end_matches('0'))
    })
}

/// Match normalized scope values without collapsing distinct decimal inputs.
pub(crate) fn equivalent(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let a = Parts::parse(a);
    let b = Parts::parse(b);
    let digits_a = a.significand();
    let digits_b = b.significand();
    if digits_a.is_empty() && digits_b.is_empty() {
        return true;
    }
    // An exponent outside i64 can underflow in projected coordinates. Only
    // identical tokens (above) can establish a scope match in this case.
    a.negative == b.negative
        && digits_a.trim_end_matches('0') == digits_b.trim_end_matches('0')
        && a.order().is_some_and(|order| Some(order) == b.order())
}

/// Convert to an exact fixed-point integer if the scale and i128 can hold it.
pub(super) fn fixed(token: &str, places: u32) -> Option<i128> {
    let parts = Parts::parse(token);
    let digits = parts.significand().trim_end_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    let power = parts
        .order()?
        .checked_add(i64::from(places))?
        .checked_sub(digits.len() as i64)?;
    let value = digits
        .parse::<i128>()
        .ok()?
        .checked_mul(10_i128.checked_pow(u32::try_from(power).ok()?)?)?;
    Some(if parts.negative { -value } else { value })
}
