use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDateTime;

pub use onion_platform::money::{minor_units, CurrencyAmount, CurrencyError, MAX_MINOR_UNITS};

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
    pub opened_at: Option<NaiveDateTime>,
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
    /// The register the drawer is closed on. Kept only when it is one of the location's own.
    pub terminal_id: Option<i64>,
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
