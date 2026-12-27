use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDateTime;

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
        if whole_value < 0 || whole_value > MAX_AMOUNT / SCALE {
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
        Self::from_thousandths(if negative { -total } else { total })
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

pub fn is_cash_currency(code: &str) -> bool {
    const CODES: &str =
        "AED AFN ALL AMD AOA ARS AUD AWG AZN BAM BBD BDT BHD BIF BMD BND BOB BRL BSD BTN
    BWP BYN BZD CAD CDF CHF CLP CNY COP CRC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB
    EUR FJD FKP GBP GEL GHS GIP GMD GNF GTQ GYD HKD HNL HTG HUF IDR ILS INR IQD IRR
    ISK JMD JOD JPY KES KGS KHR KMF KPW KRW KWD KYD KZT LAK LBP LKR LRD LSL LYD MAD
    MDL MGA MKD MMK MNT MOP MRU MUR MVR MWK MXN MYR MZN NAD NGN NIO NOK NPR NZD OMR
    PAB PEN PGK PHP PKR PLN PYG QAR RON RSD RUB RWF SAR SBD SCR SDG SEK SGD SHP SLE
    SOS SRD SSP STN SVC SYP SZL THB TJS TMT TND TOP TRY TTD TWD TZS UAH UGX USD UYU
    UZS VED VES VND VUV WST XAF XCD XCG XOF XPF YER ZAR ZMW ZWG";
    CODES
        .split_ascii_whitespace()
        .any(|c| c.eq_ignore_ascii_case(code.trim()))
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    PermissionDenied,
    SessionNotFound,
    SessionAlreadyOpen,
    MultipleOpenSessions,
    LocationNotFound,
    InvalidClose(String),
    Other(String),
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PermissionDenied => write!(formatter, "session access denied"),
            Self::SessionNotFound => write!(formatter, "session not found"),
            Self::SessionAlreadyOpen => write!(formatter, "an open session already exists"),
            Self::MultipleOpenSessions => write!(formatter, "multiple open sessions"),
            Self::LocationNotFound => write!(formatter, "location not found"),
            Self::InvalidClose(message) => write!(formatter, "{message}"),
            Self::Other(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for SessionError {}

impl From<String> for SessionError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CurrentSession {
    pub id: i64,
    pub location_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct Session {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub location_id: Option<i64>,
    pub staff_id: Option<i64>,
    pub opening_float: f64,
    pub closing_float: f64,
    pub total_sales: f64,
    pub status: String,
    pub opened_at: Option<NaiveDateTime>,
    pub closed_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
}

impl Session {
    pub fn is_open(&self) -> bool {
        self.status == "open"
    }

    pub fn is_closed(&self) -> bool {
        self.status == "closed"
    }
}

#[derive(Debug, Clone, Default)]
pub struct OpenSessionInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub location_id: Option<i64>,
    pub staff_id: Option<i64>,
    pub opening_float: f64,
    /// False applies the Team location assignment rule to the staff member.
    pub any_location: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CurrencyCount {
    pub currency: String,
    pub counted: CurrencyAmount,
}

#[derive(Debug, Clone, Default)]
pub struct CloseSessionInput {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub staff_id: i64,
    pub closing_float: f64,
    pub counts: Vec<CurrencyCount>,
}

#[derive(Debug)]
pub struct CloseSessionOutcome {
    pub replayed: bool,
    pub counts: Vec<CloseCount>,
}

#[derive(Debug, Clone, Default)]
pub struct CloseCount {
    pub currency: String,
    pub minor_units: i32,
    pub expected: CurrencyAmount,
    pub counted: Option<CurrencyAmount>,
    pub difference: Option<CurrencyAmount>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CurrencyCash {
    pub currency: String,
    pub cash_in: CurrencyAmount,
    pub cash_out: CurrencyAmount,
}

impl CurrencyCash {
    pub fn expected(&self) -> CurrencyAmount {
        CurrencyAmount(self.cash_in.0 - self.cash_out.0)
    }
}

pub struct CountCurrencies {
    pub base_currency: String,
    pub other_currencies: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovementTotal {
    pub currency: String,
    pub kind: String,
    pub payment_method: String,
    pub amount: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionCash {
    pub movement_totals: Vec<MovementTotal>,
    pub currency: String,
    pub opening_float: i64,
    pub cash_sales: i64,
    pub cash_refunds: i64,
    pub drops: i64,
    pub paid_ins: i64,
    pub paid_outs: i64,
    pub swaps_in: i64,
    pub swaps_out: i64,
    pub other_currencies: Vec<CurrencyCash>,
}

impl SessionCash {
    pub fn add_other(&mut self, code: &str, cash_in: CurrencyAmount, cash_out: CurrencyAmount) {
        let at = self
            .other_currencies
            .iter()
            .position(|entry| entry.currency.as_str() >= code)
            .unwrap_or(self.other_currencies.len());
        if at < self.other_currencies.len() && self.other_currencies[at].currency == code {
            self.other_currencies[at].cash_in.0 += cash_in.0;
            self.other_currencies[at].cash_out.0 += cash_out.0;
            return;
        }
        self.other_currencies.insert(
            at,
            CurrencyCash {
                currency: code.to_string(),
                cash_in,
                cash_out,
            },
        );
    }

    pub fn expected_cents(&self) -> i128 {
        i128::from(self.opening_float)
            + i128::from(self.cash_sales)
            + i128::from(self.paid_ins)
            + i128::from(self.swaps_in)
            - i128::from(self.cash_refunds)
            - i128::from(self.drops)
            - i128::from(self.paid_outs)
            - i128::from(self.swaps_out)
    }
}

pub fn validate_open_session_input(input: &OpenSessionInput) -> Result<(), String> {
    if input.owner_id == 0 {
        return Err("owner id is required".to_string());
    }
    if input.opening_float < 0.0 {
        return Err("opening float cannot be negative".to_string());
    }
    Ok(())
}

pub fn validate_close_session_input(input: &CloseSessionInput) -> Result<(), String> {
    if input.id == 0 {
        return Err("session id is required".to_string());
    }
    if input.owner_id == 0 {
        return Err("owner id is required".to_string());
    }
    if input.closing_float < 0.0 {
        return Err("closing float cannot be negative".to_string());
    }
    Ok(())
}

impl CloseSessionInput {
    pub(crate) fn closing_amount(&self) -> Result<CurrencyAmount, SessionError> {
        CurrencyAmount::from_float64(self.closing_float)
            .map_err(|error| SessionError::InvalidClose(format!("invalid session close: {error}")))
    }

    pub(crate) fn validate_retry(&self, stored: &[CloseCount]) -> Result<(), SessionError> {
        // Close writes the base count first, even when its currency sorts last.
        let (base, others) = stored.split_first().ok_or(SessionError::SessionNotFound)?;
        validate_counts(
            &base.currency,
            others.iter().map(|count| count.currency.as_str()),
            self.closing_amount()?,
            &self.counts,
        )?;
        Ok(())
    }
}

fn validate_counts<'a>(
    base: &str,
    others: impl Iterator<Item = &'a str>,
    closing: CurrencyAmount,
    counts: &[CurrencyCount],
) -> Result<BTreeMap<String, CurrencyAmount>, SessionError> {
    if !closing.fits(minor_units(base)) {
        return Err(SessionError::InvalidClose(format!(
            "invalid session close: {} count has more decimals than it takes",
            base
        )));
    }
    let mut by_currency: BTreeMap<String, CurrencyAmount> = BTreeMap::new();
    for count in counts {
        let code = count.currency.trim().to_ascii_uppercase();
        if by_currency.contains_key(&code) {
            return Err(SessionError::InvalidClose(format!(
                "invalid session close: {code} is counted twice"
            )));
        }
        if count.counted.0 < 0 {
            return Err(SessionError::InvalidClose(format!(
                "invalid session close: {code} count is negative"
            )));
        }
        if !count.counted.fits(minor_units(&code)) {
            return Err(SessionError::InvalidClose(format!(
                "invalid session close: {code} count has more decimals than it takes"
            )));
        }
        by_currency.insert(code, count.counted);
    }
    let accepted: BTreeSet<_> = others.collect();
    let unknown: Vec<_> = by_currency
        .keys()
        .map(String::as_str)
        .filter(|code| *code == base || !accepted.contains(code))
        .collect();
    if !unknown.is_empty() {
        return Err(SessionError::InvalidClose(format!(
            "invalid session close: the drawer holds no {}",
            unknown.join(", ")
        )));
    }
    Ok(by_currency)
}

pub fn build_close_counts(
    cash: &SessionCash,
    closing: CurrencyAmount,
    counts: &[CurrencyCount],
) -> Result<Vec<CloseCount>, SessionError> {
    Ok(prepare_close(cash, closing, counts)?.counts)
}

pub(crate) struct PreparedClose {
    pub closing_cents: i64,
    pub expected_cents: i64,
    pub difference_cents: i64,
    pub counts: Vec<CloseCount>,
}

fn range_error() -> SessionError {
    SessionError::InvalidClose("invalid session close: amount outside supported range".into())
}

fn close_amount(value: i64) -> Result<CurrencyAmount, SessionError> {
    CurrencyAmount::from_thousandths(value).map_err(|_| range_error())
}

pub(crate) fn prepare_close(
    cash: &SessionCash,
    closing: CurrencyAmount,
    counts: &[CurrencyCount],
) -> Result<PreparedClose, SessionError> {
    let mut by_currency = validate_counts(
        &cash.currency,
        cash.other_currencies
            .iter()
            .map(|other| other.currency.as_str()),
        closing,
        counts,
    )?;
    // pos_sessions keeps cents, DECIMAL(18,2), even when the count retains three
    // decimals; the largest count is one that CurrencyAmount can hold.
    const MAX_SESSION_CENTS: i64 = 999_999_999_999_999;
    let closing_cents = close_amount(closing.0)?.to_cents();
    let expected_cents = i64::try_from(cash.expected_cents()).map_err(|_| range_error())?;
    let difference_cents = closing_cents
        .checked_sub(expected_cents)
        .ok_or_else(range_error)?;
    if [closing_cents, expected_cents, difference_cents]
        .into_iter()
        .any(|cents| !(-MAX_SESSION_CENTS..=MAX_SESSION_CENTS).contains(&cents))
    {
        return Err(range_error());
    }
    let own_expected = CurrencyAmount::from_cents(expected_cents);
    let mut result = vec![new_close_count(
        &cash.currency,
        own_expected,
        Some(closing),
    )?];
    for other in &cash.other_currencies {
        let counted = by_currency.remove(&other.currency);
        let expected = other
            .cash_in
            .0
            .checked_sub(other.cash_out.0)
            .ok_or_else(range_error)?;
        result.push(new_close_count(
            &other.currency,
            CurrencyAmount(expected),
            counted,
        )?);
    }
    Ok(PreparedClose {
        closing_cents,
        expected_cents,
        difference_cents,
        counts: result,
    })
}

fn new_close_count(
    code: &str,
    expected: CurrencyAmount,
    counted: Option<CurrencyAmount>,
) -> Result<CloseCount, SessionError> {
    let expected = close_amount(expected.0)?;
    let difference = counted
        .map(|value| {
            let actual = close_amount(value.0)?;
            close_amount(actual.0.checked_sub(expected.0).ok_or_else(range_error)?)
        })
        .transpose()?;
    Ok(CloseCount {
        currency: code.to_string(),
        minor_units: minor_units(code),
        expected,
        counted,
        difference,
    })
}
