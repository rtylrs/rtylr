#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurrencyError {
    InvalidRate,
    BaseRefused(String),
    NotPublished,
    NotAccepted,
    Other(String),
}

impl std::fmt::Display for CurrencyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidRate => formatter.write_str("invalid exchange rate"),
            Self::BaseRefused(base) => {
                write!(
                    formatter,
                    "the rate source does not publish this base currency: {base}"
                )
            }
            Self::NotPublished => {
                formatter.write_str("the rate source does not publish this currency")
            }
            Self::NotAccepted => formatter.write_str("currency not accepted"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for CurrencyError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedCurrency {
    pub code: String,
}

pub const SOURCE_AUTO: &str = "auto";
pub const SOURCE_MANUAL: &str = "manual";
pub const SOURCE_MANUAL_CLEARED: &str = "manual_cleared";
pub const SOURCE_NONE: &str = "none";

const RATE_SCALE: usize = 10;
const MAX_PUBLISHED_RATE_LENGTH: usize = 32;
const MAX_PUBLISHED_EXPONENT: i32 = 20;

pub fn canonical(value: &str) -> String {
    let s = value.trim();
    if s.is_empty() {
        return String::new();
    }
    let (whole, fraction) = match s.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (s, None),
    };
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    if let Some(fraction) = fraction {
        let fraction = fraction.trim_end_matches('0');
        if fraction.is_empty() {
            return whole.to_string();
        }
        return format!("{whole}.{fraction}");
    }
    whole.to_string()
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn parse_rate(value: &str) -> Result<String, CurrencyError> {
    let s = value.trim();
    let mut parts = s.split('.');
    let whole = parts.next().unwrap_or("");
    let fraction = parts.next();
    if parts.next().is_some() {
        return Err(CurrencyError::InvalidRate);
    }
    let has_fraction = fraction.is_some();
    let fraction = fraction.unwrap_or("");
    if whole.is_empty()
        || whole.len() > 14
        || fraction.len() > RATE_SCALE
        || !digits(whole)
        || (has_fraction && (fraction.is_empty() || !digits(fraction)))
    {
        return Err(CurrencyError::InvalidRate);
    }
    if !whole.bytes().any(|byte| byte != b'0') && !fraction.bytes().any(|byte| byte != b'0') {
        return Err(CurrencyError::InvalidRate);
    }
    Ok(canonical(s))
}

fn increment_digits(digits: &str) -> String {
    let mut bytes = digits.as_bytes().to_vec();
    let mut index = bytes.len();
    while index > 0 {
        index -= 1;
        if bytes[index] == b'9' {
            bytes[index] = b'0';
        } else {
            bytes[index] += 1;
            break;
        }
    }
    if index == 0 && bytes.first() == Some(&b'0') && digits.starts_with('9') {
        bytes.insert(0, b'1');
    }
    String::from_utf8(bytes).unwrap_or_default()
}

pub fn round_rate(value: &str) -> Result<String, CurrencyError> {
    let s = value.trim();
    if s.len() > MAX_PUBLISHED_RATE_LENGTH {
        return Err(CurrencyError::InvalidRate);
    }
    let (mantissa, exponent) = match s.find(|ch| ch == 'e' || ch == 'E') {
        Some(index) => {
            let raw_exponent = s[index + 1..].strip_prefix('+').unwrap_or(&s[index + 1..]);
            let exponent = raw_exponent
                .parse::<i32>()
                .map_err(|_| CurrencyError::InvalidRate)?;
            if !(-MAX_PUBLISHED_EXPONENT..=MAX_PUBLISHED_EXPONENT).contains(&exponent) {
                return Err(CurrencyError::InvalidRate);
            }
            (&s[..index], exponent)
        }
        None => (s, 0),
    };
    let mantissa = mantissa.strip_prefix('+').unwrap_or(mantissa);
    if mantissa.starts_with('-') {
        return Err(CurrencyError::InvalidRate);
    }
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => {
            if fraction.contains('.') {
                return Err(CurrencyError::InvalidRate);
            }
            (whole, fraction)
        }
        None => (mantissa, ""),
    };
    if (!whole.is_empty() && !digits(whole))
        || (!fraction.is_empty() && !digits(fraction))
        || (whole.is_empty() && fraction.is_empty())
    {
        return Err(CurrencyError::InvalidRate);
    }
    let digits_text = format!("{whole}{fraction}");
    if !digits_text.bytes().any(|byte| byte != b'0') {
        return Err(CurrencyError::InvalidRate);
    }

    let decimal_shift = exponent - fraction.len() as i32;
    let power = decimal_shift + RATE_SCALE as i32;
    let scaled = if power >= 0 {
        let mut text = digits_text;
        text.extend(std::iter::repeat_n('0', power as usize));
        let trimmed = text.trim_start_matches('0');
        trimmed.to_string()
    } else {
        let remove = (-power) as usize;
        if remove >= digits_text.len() {
            String::new()
        } else {
            let keep = &digits_text[..digits_text.len() - remove];
            let first_removed = digits_text.as_bytes()[digits_text.len() - remove];
            let rounded = if first_removed >= b'5' {
                increment_digits(keep)
            } else {
                keep.to_string()
            };
            rounded.trim_start_matches('0').to_string()
        }
    };
    if scaled.is_empty() {
        return Err(CurrencyError::InvalidRate);
    }
    let formatted = if scaled.len() <= RATE_SCALE {
        let fraction = format!("{}{}", "0".repeat(RATE_SCALE - scaled.len()), scaled);
        format!("0.{fraction}")
    } else {
        let split = scaled.len() - RATE_SCALE;
        format!("{}.{}", &scaled[..split], &scaled[split..])
    };
    parse_rate(&formatted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rate_keeps_every_digit_in_canonical_form() {
        let cases = [
            ("89500", "89500"),
            ("089500.50", "89500.5"),
            (" 0.3075 ", "0.3075"),
            ("1.0000000000", "1"),
            ("0.0000000001", "0.0000000001"),
            ("12345678901234.5", "12345678901234.5"),
        ];
        for (input, expected) in cases {
            assert_eq!(parse_rate(input).as_deref(), Ok(expected), "{input}");
        }
    }

    #[test]
    fn parse_rate_refuses_what_is_not_a_positive_rate() {
        for input in [
            "",
            "0",
            "0.0",
            "-1",
            "1e5",
            "1.",
            ".5",
            "1.2.3",
            "abc",
            "1,5",
            "123456789012345",
            "1.00000000001",
        ] {
            assert_eq!(
                parse_rate(input),
                Err(CurrencyError::InvalidRate),
                "{input}"
            );
        }
    }

    #[test]
    fn round_rate_keeps_ten_decimals_from_whatever_the_source_publishes() {
        let cases = [
            ("89500", "89500"),
            ("0.307531", "0.307531"),
            ("1.117318435e-05", "0.0000111732"),
            ("0.12345678905", "0.1234567891"),
            ("3.75", "3.75"),
        ];
        for (input, expected) in cases {
            assert_eq!(round_rate(input).as_deref(), Ok(expected), "{input}");
        }
        for input in ["", "0", "-3", "abc", "0.00000000001", "1e20"] {
            assert_eq!(
                round_rate(input),
                Err(CurrencyError::InvalidRate),
                "{input}"
            );
        }
    }

    #[test]
    fn round_rate_refuses_an_oversized_published_rate_before_parsing_it() {
        for input in [
            "1e-999999999",
            "1e+999999999",
            "1e-9999999",
            "1e-999",
            "1E999999999",
            "1e21",
            "1e-21",
            "1.0000000000000000000000000000001",
            "1e5x",
        ] {
            assert_eq!(
                round_rate(input),
                Err(CurrencyError::InvalidRate),
                "{input}"
            );
        }
        assert_eq!(round_rate("1.5e+3").as_deref(), Ok("1500"));
    }
}
