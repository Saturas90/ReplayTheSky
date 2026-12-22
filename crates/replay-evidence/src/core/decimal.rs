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

/// Check 0 <= lower < upper for two validated decimal tokens. Equal decimal
/// orders compare by significant digits, ignoring trailing zeros.
pub(crate) fn increasing_nonnegative(lower: &str, upper: &str) -> bool {
    let lo = Parts::parse(lower);
    let hi = Parts::parse(upper);
    let a = lo.significand().trim_end_matches('0');
    let b = hi.significand().trim_end_matches('0');
    if hi.negative || b.is_empty() {
        return false;
    }
    a.is_empty()
        || (!lo.negative
            && lo
                .order()
                .zip(hi.order())
                .is_some_and(|(x, y)| (x, a) < (y, b)))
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

/// Stable index key for the same decimal equivalence used in comparisons.
/// Keep unsupported exponents distinguishable by their original token.
pub(crate) fn key(token: &str) -> (bool, String, Option<i64>) {
    let parts = Parts::parse(token);
    let digits = parts.significand();
    if digits.is_empty() {
        return (false, String::new(), Some(0));
    }
    match parts.order() {
        Some(order) => (
            parts.negative,
            digits.trim_end_matches('0').to_owned(),
            Some(order),
        ),
        None => (parts.negative, token.to_owned(), None),
    }
}

// Bound decimal columns even for exponent tokens that underflow to zero.
pub(crate) fn supported_precision(token: &str) -> bool {
    Parts::parse(token)
        .order()
        .is_some_and(|order| (-324..=309).contains(&order))
}

/// Two magnitudes, their uncertainties and the report's rounding allowance.
/// Add signed decimal digits in columns to check both inclusive endpoints.
/// Raw provider tokens retain distinctions lost on projection to binary64.
pub(super) fn overlap(terms: [&str; 5]) -> bool {
    let parts = terms.map(Parts::parse);
    let mut columns = Vec::<[i16; 2]>::new();
    let mut bottom = 0;
    for (i, value) in parts.iter().enumerate() {
        let digits = value.significand();
        if digits.is_empty() {
            continue;
        }
        let Some(order) = value.order().filter(|n| (-324..=309).contains(n)) else {
            return false;
        };
        let power = order - digits.len() as i64;
        if power < bottom {
            columns.splice(..0, std::iter::repeat_n([0; 2], (bottom - power) as usize));
            bottom = power;
        }
        let start = (power - bottom) as usize;
        columns.resize(columns.len().max(start + digits.len() + 1), [0; 2]);
        for (column, digit) in columns[start..].iter_mut().zip(digits.bytes().rev()) {
            let amount = i16::from(digit - b'0') * if value.negative { -1 } else { 1 };
            column[0] += if i == 0 { -amount } else { amount };
            column[1] += if i == 1 { -amount } else { amount };
        }
    }
    let mut carry = [0; 2];
    for [a, b] in columns {
        carry[0] = (carry[0] + a).div_euclid(10);
        carry[1] = (carry[1] + b).div_euclid(10);
    }
    carry.into_iter().all(|n| n >= 0)
}

/// Convert to an exact fixed-point integer if the scale and i128 can hold it.
pub(crate) fn fixed(token: &str, places: u32) -> Option<i128> {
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
