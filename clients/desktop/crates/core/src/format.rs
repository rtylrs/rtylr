//! Locale-aware display formatting for numbers, money and dates.

use crate::i18n::{language, Language};

fn group(int_part: &str, sep: &str) -> String {
    let digits: Vec<char> = int_part.chars().collect();
    let mut out = String::new();
    for (i, c) in digits.iter().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(*c);
    }
    out
}

/// `1234.5` → `1,234.50` (en), `1 234,50` (fr). Arabic keeps Latin digits,
/// as the web Portal does.
pub fn number(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return "—".into();
    }
    // Half away from zero, like the web's Intl formatting; `{:.N}` alone
    // rounds half to even.
    let factor = 10f64.powi(decimals as i32);
    let raw = format!("{:.*}", decimals, (value.abs() * factor).round() / factor);
    let (int_part, frac) = raw.split_once('.').unwrap_or((&raw, ""));
    let (thousands, decimal) = match language() {
        Language::Fr => ("\u{202f}", ","),
        Language::En | Language::Ar => (",", "."),
    };
    let mut out = String::new();
    if value < 0.0 && value.abs() >= 0.5 * 10f64.powi(-(decimals as i32)) {
        out.push('-');
    }
    out.push_str(&group(int_part, thousands));
    if !frac.is_empty() {
        out.push_str(decimal);
        out.push_str(frac);
    }
    out
}

pub fn currency_decimals(currency: &str) -> usize {
    match currency.to_ascii_uppercase().as_str() {
        "JPY" | "KRW" | "VND" | "XAF" | "XOF" | "CLP" | "ISK" => 0,
        "BHD" | "JOD" | "KWD" | "OMR" | "TND" | "IQD" | "LYD" => 3,
        _ => 2,
    }
}

/// Amount with its ISO currency code; code-first in English and Arabic,
/// code-last in French.
pub fn money(amount: f64, currency: &str) -> String {
    let currency = if currency.trim().is_empty() {
        "USD"
    } else {
        currency.trim()
    };
    let n = number(amount, currency_decimals(currency));
    match language() {
        Language::Fr => format!("{n}\u{a0}{currency}"),
        _ => format!("{currency}\u{a0}{n}"),
    }
}

pub fn percent(value: f64, decimals: usize) -> String {
    format!("{}%", number(value, decimals))
}

fn parse_timestamp(raw: &str) -> Option<jiff::Zoned> {
    let tz = jiff::tz::TimeZone::system();
    if let Ok(ts) = raw.parse::<jiff::Timestamp>() {
        return Some(ts.to_zoned(tz));
    }
    if let Ok(dt) = raw.parse::<jiff::civil::DateTime>() {
        return dt.to_zoned(tz).ok();
    }
    raw.parse::<jiff::civil::Date>()
        .ok()
        .and_then(|d| d.to_zoned(tz).ok())
}

/// Short date from an RFC 3339 or `YYYY-MM-DD` string; unparseable input is
/// shown as-is rather than hidden.
pub fn date(raw: &str) -> String {
    if raw.trim().is_empty() {
        return "—".into();
    }
    match parse_timestamp(raw) {
        Some(z) => match language() {
            Language::En => z.strftime("%b %-d, %Y").to_string(),
            _ => z.strftime("%d/%m/%Y").to_string(),
        },
        None => raw.to_string(),
    }
}

pub fn date_time(raw: &str) -> String {
    if raw.trim().is_empty() {
        return "—".into();
    }
    match parse_timestamp(raw) {
        Some(z) => match language() {
            Language::En => z.strftime("%b %-d, %Y %-I:%M %p").to_string(),
            _ => z.strftime("%d/%m/%Y %H:%M").to_string(),
        },
        None => raw.to_string(),
    }
}

pub fn time(raw: &str) -> String {
    match parse_timestamp(raw) {
        Some(z) => match language() {
            Language::En => z.strftime("%-I:%M %p").to_string(),
            _ => z.strftime("%H:%M").to_string(),
        },
        None => raw.to_string(),
    }
}

pub fn today() -> jiff::civil::Date {
    jiff::Zoned::now().date()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_rounds() {
        let _guard = crate::i18n::TEST_LANGUAGE.lock();
        crate::i18n::set_language(Language::En);
        assert_eq!(number(1234567.891, 2), "1,234,567.89");
        assert_eq!(number(-0.001, 2), "0.00");
        assert_eq!(number(-12.5, 0), "-13");
        assert_eq!(money(5.0, "KWD"), "KWD\u{a0}5.000");
    }
}
