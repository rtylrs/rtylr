/// Parses a decimal string with at most two fraction digits into integer cents,
/// matching platform/money.FromString.
pub fn from_string(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.is_empty() || s.contains('e') || s.contains('E') {
        return None;
    }
    let (sign, body) = if let Some(rest) = s.strip_prefix('-') {
        (-1_i64, rest)
    } else if let Some(rest) = s.strip_prefix('+') {
        (1_i64, rest)
    } else {
        (1_i64, s)
    };
    if body.is_empty() {
        return None;
    }
    let has_decimal = body.contains('.');
    let (whole, fraction) = match body.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (body, ""),
    };
    if fraction.contains('.') || fraction.len() > 2 || (has_decimal && fraction.is_empty()) {
        return None;
    }
    let whole = if whole.is_empty() { "0" } else { whole };
    if !whole.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let whole_value = whole.parse::<i64>().ok()?;
    if whole_value < 0 || whole_value > i64::MAX / 100 {
        return None;
    }
    let fraction_value = if !has_decimal {
        0
    } else {
        match fraction.len() {
            1 => fraction.parse::<i64>().ok()? * 10,
            2 => fraction.parse::<i64>().ok()?,
            _ => return None,
        }
    };
    let cents = whole_value.checked_mul(100)?.checked_add(fraction_value)?;
    if cents < 0 {
        return None;
    }
    Some(cents * sign)
}

pub fn format_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let absolute = cents.unsigned_abs();
    format!("{sign}{}.{:02}", absolute / 100, absolute % 100)
}
