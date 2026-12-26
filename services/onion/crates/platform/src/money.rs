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

pub const MAX_MINOR_UNITS: i32 = 3;
const SCALE: i64 = 1000;
const MAX_AMOUNT: i64 = 9_999_999_999_999_999;

const NO_DECIMALS: &[&str] = &[
    "BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX", "VND", "VUV",
    "XAF", "XOF", "XPF",
];
const THREE_DECIMALS: &[&str] = &["BHD", "IQD", "JOD", "KWD", "LYD", "OMR", "TND"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurrencyError {
    InvalidAmount,
}

impl std::fmt::Display for CurrencyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidAmount => write!(formatter, "invalid currency amount"),
        }
    }
}

impl std::error::Error for CurrencyError {}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct CurrencyAmount(pub i64);

fn digits_only(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

impl CurrencyAmount {
    pub fn parse(value: &str) -> Result<Self, CurrencyError> {
        Self::from_column(value).and_then(|amount| Self::from_thousandths(amount.0))
    }

    /// Reads a money column, whether it keeps two decimals or three. Unlike
    /// `parse` it has no till limit: a stored lira amount can be larger.
    pub fn from_column(value: &str) -> Result<Self, CurrencyError> {
        let original = value.trim();
        let negative = original.starts_with('-');
        let mut s = original.strip_prefix('-').unwrap_or(original);
        s = s.strip_prefix('+').unwrap_or(s);
        if s.is_empty() || s == "." {
            return Err(CurrencyError::InvalidAmount);
        }
        let (whole, fraction, has_dot) = match s.split_once('.') {
            Some((whole, fraction)) => (whole, fraction, true),
            None => (s, "", false),
        };
        let whole = if whole.is_empty() { "0" } else { whole };
        if !digits_only(whole)
            || (has_dot && (fraction.is_empty() || !digits_only(fraction)))
            || fraction.len() > MAX_MINOR_UNITS as usize
        {
            return Err(CurrencyError::InvalidAmount);
        }
        let whole_value = whole
            .parse::<i64>()
            .map_err(|_| CurrencyError::InvalidAmount)?;
        if !(0..i64::MAX / SCALE).contains(&whole_value) {
            return Err(CurrencyError::InvalidAmount);
        }
        let mut fraction_value = if fraction.is_empty() {
            0
        } else {
            fraction
                .parse::<i64>()
                .map_err(|_| CurrencyError::InvalidAmount)?
        };
        for _ in fraction.len()..MAX_MINOR_UNITS as usize {
            fraction_value *= 10;
        }
        let total = whole_value
            .checked_mul(SCALE)
            .and_then(|value| value.checked_add(fraction_value))
            .ok_or(CurrencyError::InvalidAmount)?;
        Ok(Self(if negative { -total } else { total }))
    }

    pub fn from_thousandths(value: i64) -> Result<Self, CurrencyError> {
        if !(-MAX_AMOUNT..=MAX_AMOUNT).contains(&value) {
            return Err(CurrencyError::InvalidAmount);
        }
        Ok(Self(value))
    }

    pub fn from_float64(value: f64) -> Result<Self, CurrencyError> {
        if !value.is_finite() {
            return Err(CurrencyError::InvalidAmount);
        }
        Self::parse(&value.to_string())
    }

    pub fn float64(self) -> f64 {
        self.0 as f64 / SCALE as f64
    }

    pub fn fits(self, minor_units: i32) -> bool {
        if minor_units >= MAX_MINOR_UNITS {
            return true;
        }
        let minor_units = minor_units.max(0);
        let step = 10_i64.pow((MAX_MINOR_UNITS - minor_units) as u32);
        self.0 % step == 0
    }

    pub fn format(self, minor_units: i32) -> String {
        let minor_units = minor_units.clamp(0, MAX_MINOR_UNITS);
        let mut value = self.0;
        let sign = if value < 0 {
            value = -value;
            "-"
        } else {
            ""
        };
        let step = 10_i64.pow((MAX_MINOR_UNITS - minor_units) as u32);
        let units = (value + step / 2) / step;
        let unit = 10_i64.pow(minor_units as u32);
        let mut out = format!("{sign}{}", units / unit);
        if minor_units > 0 {
            let fraction = units % unit;
            out.push('.');
            out.push_str(&format!("{fraction:0width$}", width = minor_units as usize));
        }
        out
    }

    /// Two decimals, and the third only when the amount has one.
    pub fn plain(self) -> String {
        self.format(if self.fits(2) { 2 } else { MAX_MINOR_UNITS })
    }

    pub fn string(self) -> String {
        self.format(MAX_MINOR_UNITS)
    }

    pub fn from_cents(cents: i64) -> Self {
        Self(cents * 10)
    }

    pub fn to_cents(self) -> i64 {
        let thousandths = self.0;
        if thousandths < 0 {
            -((-thousandths + 5) / 10)
        } else {
            (thousandths + 5) / 10
        }
    }
}

pub fn minor_units(code: &str) -> i32 {
    let normalized = code.trim().to_ascii_uppercase();
    if NO_DECIMALS.contains(&normalized.as_str()) {
        0
    } else if THREE_DECIMALS.contains(&normalized.as_str()) {
        3
    } else {
        2
    }
}

/// Reads a money column for code that still counts in hundredths. An amount
/// with a real third decimal is refused: rounded, it would change a balance.
pub fn cents_from_column(value: &str) -> Option<i64> {
    let amount = CurrencyAmount::from_column(value).ok()?;
    amount.fits(2).then_some(amount.0 / 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_reads_the_same_with_two_or_three_decimals() {
        for (two, three, cents, plain) in [
            ("100.00", "100.000", 10_000, "100.00"),
            ("0.00", "0.000", 0, "0.00"),
            ("-0.05", "-0.050", -5, "-0.05"),
            ("115.50", "115.500", 11_550, "115.50"),
            // Beyond what a till may take, as a lira total can be.
            (
                "20000000000000.01",
                "20000000000000.010",
                2_000_000_000_000_001,
                "20000000000000.01",
            ),
        ] {
            assert_eq!(cents_from_column(two), from_string(two));
            assert_eq!(cents_from_column(two), Some(cents));
            assert_eq!(cents_from_column(three), Some(cents));
            assert_eq!(
                CurrencyAmount::from_column(two),
                CurrencyAmount::from_column(three)
            );
            assert_eq!(CurrencyAmount::from_column(three).unwrap().plain(), plain);
        }
    }

    #[test]
    fn a_real_third_decimal_is_kept_or_refused_but_never_rounded() {
        let amount = CurrencyAmount::from_column("1.235").unwrap();
        assert_eq!(amount, CurrencyAmount(1_235));
        assert_eq!(amount.plain(), "1.235");
        assert_eq!(cents_from_column("1.235"), None);
        assert_eq!(cents_from_column("-0.001"), None);
    }

    #[test]
    fn text_that_is_not_an_amount_is_refused() {
        for raw in ["", "abc", "1.2345", "1.", "1e3", "99999999999999999.000"] {
            assert_eq!(cents_from_column(raw), None, "{raw}");
        }
        assert!(CurrencyAmount::parse("9999999999999.999").is_ok());
        assert!(CurrencyAmount::parse("10000000000000").is_err());
    }
}
