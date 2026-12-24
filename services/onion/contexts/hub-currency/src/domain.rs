use std::sync::OnceLock;

use chrono::NaiveDateTime;

pub const SOURCE_AUTO: &str = "auto";
pub const SOURCE_MANUAL: &str = "manual";
pub const SOURCE_MANUAL_CLEARED: &str = "manual_cleared";
pub const SOURCE_NONE: &str = "none";

const NO_DECIMALS: &[&str] = &[
    "BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX", "VND", "VUV",
    "XAF", "XOF", "XPF",
];
const THREE_DECIMALS: &[&str] = &["BHD", "IQD", "JOD", "KWD", "LYD", "OMR", "TND"];
const CODES: &str =
    "AED AFN ALL AMD AOA ARS AUD AWG AZN BAM BBD BDT BHD BIF BMD BND BOB BRL BSD BTN \
BWP BYN BZD CAD CDF CHF CLP CNY COP CRC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB \
EUR FJD FKP GBP GEL GHS GIP GMD GNF GTQ GYD HKD HNL HTG HUF IDR ILS INR IQD IRR \
ISK JMD JOD JPY KES KGS KHR KMF KPW KRW KWD KYD KZT LAK LBP LKR LRD LSL LYD MAD \
MDL MGA MKD MMK MNT MOP MRU MUR MVR MWK MXN MYR MZN NAD NGN NIO NOK NPR NZD OMR \
PAB PEN PGK PHP PKR PLN PYG QAR RON RSD RUB RWF SAR SBD SCR SDG SEK SGD SHP SLE \
SOS SRD SSP STN SVC SYP SZL THB TJS TMT TND TOP TRY TTD TWD TZS UAH UGX USD UYU \
UZS VED VES VND VUV WST XAF XCD XCG XOF XPF YER ZAR ZMW ZWG";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SupportedCurrency {
    pub code: String,
    pub minor_units: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AcceptedCurrency {
    pub code: String,
    pub minor_units: i32,
    pub is_base: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ExchangeRate {
    pub code: String,
    pub minor_units: i32,
    pub auto_rate: String,
    pub auto_rate_at: Option<NaiveDateTime>,
    pub manual_rate: String,
    pub manual_rate_at: Option<NaiveDateTime>,
}

impl ExchangeRate {
    pub fn in_use(&self) -> (&str, &'static str, Option<NaiveDateTime>) {
        if !self.manual_rate.is_empty() {
            (
                self.manual_rate.as_str(),
                SOURCE_MANUAL,
                self.manual_rate_at,
            )
        } else if !self.auto_rate.is_empty() {
            (self.auto_rate.as_str(), SOURCE_AUTO, self.auto_rate_at)
        } else {
            ("", SOURCE_NONE, None)
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RateChange {
    pub id: i64,
    pub previous_rate: String,
    pub rate: String,
    pub source: String,
    pub changed_by: i64,
    pub changed_at: NaiveDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurrencyError {
    UnknownCurrency,
    BaseCurrency,
    NotAccepted,
    InvalidRate,
    BaseRate,
    NoOverride,
    Other(String),
}

impl std::fmt::Display for CurrencyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownCurrency => formatter.write_str("unknown currency"),
            Self::BaseCurrency => formatter.write_str("the base currency cannot be removed"),
            Self::NotAccepted => formatter.write_str("currency not accepted"),
            Self::InvalidRate => formatter.write_str("invalid exchange rate"),
            Self::BaseRate => formatter.write_str("the base currency has no exchange rate"),
            Self::NoOverride => formatter.write_str("no override is set"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for CurrencyError {}

pub fn normalize_code(code: &str) -> String {
    code.trim().to_uppercase()
}

pub fn is_currency_code_format(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_alphabetic())
}

pub fn lookup_currency(code: &str) -> Option<SupportedCurrency> {
    let normalized = normalize_code(code);
    CODES
        .split_whitespace()
        .find(|candidate| *candidate == normalized)
        .map(|found| SupportedCurrency {
            code: found.to_string(),
            minor_units: minor_units_for(found),
        })
}

pub fn all_currencies() -> &'static [SupportedCurrency] {
    static CURRENCIES: OnceLock<Vec<SupportedCurrency>> = OnceLock::new();
    CURRENCIES.get_or_init(|| {
        let mut currencies = CODES
            .split_whitespace()
            .map(|code| SupportedCurrency {
                code: code.to_string(),
                minor_units: minor_units_for(code),
            })
            .collect::<Vec<_>>();
        currencies.sort_by(|left, right| left.code.cmp(&right.code));
        currencies
    })
}

fn minor_units_for(code: &str) -> i32 {
    if NO_DECIMALS.contains(&code) {
        0
    } else if THREE_DECIMALS.contains(&code) {
        3
    } else {
        2
    }
}

pub fn is_rate_format(value: &str) -> bool {
    let mut parts = value.split('.');
    let Some(whole) = parts.next() else {
        return false;
    };
    let fraction = parts.next();
    if parts.next().is_some() {
        return false;
    }
    if whole.is_empty() || whole.len() > 14 || !all_digits(whole) {
        return false;
    }
    match fraction {
        None => true,
        Some(fraction) => !fraction.is_empty() && fraction.len() <= 10 && all_digits(fraction),
    }
}

fn all_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn parse_rate(value: &str) -> Result<String, CurrencyError> {
    let trimmed = value.trim();
    if !is_rate_format(trimmed) || !trimmed.bytes().any(|byte| matches!(byte, b'1'..=b'9')) {
        return Err(CurrencyError::InvalidRate);
    }
    Ok(canonical(trimmed))
}

pub fn canonical(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let (whole, fraction) = match trimmed.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (trimmed, None),
    };
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let fraction = fraction.unwrap_or("").trim_end_matches('0');
    if fraction.is_empty() {
        whole.to_string()
    } else {
        format!("{whole}.{fraction}")
    }
}

pub fn format_time(value: NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}
