pub mod flags;

use chrono::{DateTime, Duration, NaiveDateTime};
pub use onion_platform::cursor::encode;
use voxie_contracts::contracts::pos::audit::v1::types::{AuditLog, ListAuditRequest};

// Link claims are retry evidence, even when the History reader made the link.
pub(crate) fn history_event(mut event: AuditLog) -> AuditLog {
    if matches!(
        event.action.as_str(),
        "cash.legacy.linked" | "device.legacy.linked"
    ) {
        event.entity_id = None;
        event.details = None;
        event.reason = None;
        event.note = None;
        event.before_state = None;
        event.after_state = None;
    }
    event
}

/// Whose lines the reader may see. Every read names one, so no read can miss
/// its limit on locations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Visibility {
    /// Every location of the business.
    Business,
    /// Everyone at these locations.
    Locations(Vec<i64>),
    /// One person's own lines at one location.
    Own { location: i64, employee: i64 },
}
impl Visibility {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Business => "business",
            Self::Locations(_) => "location",
            Self::Own { .. } => "own",
        }
    }
}

/// Lines whose amount is between two amounts of one currency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmountRange {
    pub min: Option<String>,
    pub max: Option<String>,
    pub currency: String,
}
impl AmountRange {
    fn parse(min: &str, max: &str, currency: &str) -> Result<Option<Self>, &'static str> {
        let (min, max) = (amount(min)?, amount(max)?);
        let currency = currency.trim().to_ascii_uppercase();
        if min.is_none() && max.is_none() {
            return if currency.is_empty() {
                Ok(None)
            } else {
                Err("currency needs min_amount or max_amount")
            };
        }
        if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err("An amount needs its currency, such as USD");
        }
        if let (Some(low), Some(high)) = (&min, &max) {
            if thousandths(low) > thousandths(high) {
                return Err("max_amount must not be below min_amount");
            }
        }
        Ok(Some(Self { min, max, currency }))
    }
}

/// A plain amount: at most 15 digits and 3 decimals, no sign and no exponent.
fn amount(raw: &str) -> Result<Option<String>, &'static str> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let (whole, decimals) = text.split_once('.').unwrap_or((text, "0"));
    let digits = |part: &str, most: usize| {
        (1..=most).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit())
    };
    if digits(whole, 15) && digits(decimals, 3) {
        Ok(Some(text.to_owned()))
    } else {
        Err("Amounts must be plain numbers with at most 3 decimals")
    }
}
fn thousandths(amount: &str) -> i64 {
    let (whole, decimals) = amount.split_once('.').unwrap_or((amount, ""));
    format!("{whole}{decimals:0<3}").parse().unwrap_or_default()
}

const LONGEST_NAME: usize = 100;

pub struct Filter {
    pub from: NaiveDateTime,
    pub to: NaiveDateTime,
    pub cursor: Option<(NaiveDateTime, i64)>,
    pub amount: Option<AmountRange>,
    pub person: Option<String>,
    pub req: ListAuditRequest,
}
impl Filter {
    pub fn parse(mut req: ListAuditRequest) -> Result<Self, &'static str> {
        let from = DateTime::parse_from_rfc3339(req.from.trim())
            .map_err(|_| "from must be an RFC 3339 time")?
            .naive_utc();
        let to = DateTime::parse_from_rfc3339(req.to.trim())
            .map_err(|_| "to must be an RFC 3339 time")?
            .naive_utc();
        if to <= from {
            return Err("to must be after from");
        }
        if !matches!(
            req.group.trim(),
            "" | "order"
                | "register"
                | "cash"
                | "customer"
                | "people"
                | "stock"
                | "device"
                | "print"
        ) {
            return Err("Unknown History group");
        }
        let cursor = onion_platform::cursor::decode(req.cursor.trim())?;
        let amount = AmountRange::parse(&req.min_amount, &req.max_amount, &req.currency)?;
        let person = Some(req.person.trim().to_owned()).filter(|name| !name.is_empty());
        if person
            .as_ref()
            .is_some_and(|name| name.chars().count() > LONGEST_NAME)
        {
            return Err("person must be at most 100 characters");
        }
        req.limit = if req.limit <= 0 {
            50
        } else {
            req.limit.min(100)
        };
        Ok(Self {
            from,
            to,
            cursor,
            amount,
            person,
            req,
        })
    }
    /// The filters this answer was narrowed by that an older server ignores.
    pub fn applied(&self) -> Vec<String> {
        [
            ("min_amount", !self.req.min_amount.trim().is_empty()),
            ("max_amount", !self.req.max_amount.trim().is_empty()),
            ("person", self.person.is_some()),
            ("group", !self.req.group.trim().is_empty()),
        ]
        .into_iter()
        .filter(|(_, used)| *used)
        .map(|(name, _)| name.to_owned())
        .collect()
    }
    pub fn own(&mut self, employee: i64, now: NaiveDateTime) {
        self.req.employee_id = employee;
        self.from = self.from.max(now - Duration::hours(24));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn own_history_replaces_employee_and_clamps_range_without_losing_cursor_precision() {
        let now = DateTime::parse_from_rfc3339("2026-12-18T10:00:00.123400Z")
            .unwrap()
            .naive_utc();
        let mut f = Filter::parse(ListAuditRequest {
            from: "2026-11-01T00:00:00Z".into(),
            to: "2026-12-19T00:00:00Z".into(),
            employee_id: 9,
            cursor: encode(now, 42),
            limit: 999,
            ..Default::default()
        })
        .unwrap();
        f.own(4, now);
        assert_eq!((f.req.employee_id, f.req.limit), (4, 100));
        assert_eq!(f.from, now - Duration::hours(24));
        assert_eq!(f.cursor, Some((now, 42)));
    }
    #[test]
    fn amounts_are_plain_numbers_with_their_currency() {
        let parse = |min: &str, max: &str, currency: &str| {
            Filter::parse(ListAuditRequest {
                from: "2026-11-01T00:00:00Z".into(),
                to: "2026-12-19T00:00:00Z".into(),
                min_amount: min.into(),
                max_amount: max.into(),
                currency: currency.into(),
                ..Default::default()
            })
            .map(|f| (f.applied(), f.amount))
        };
        assert_eq!(parse("", " ", ""), Ok((vec![], None)));
        let (applied, range) = parse(" 5 ", "12.500", "kwd").unwrap();
        assert_eq!(applied, ["min_amount", "max_amount"]);
        assert_eq!(
            range,
            Some(AmountRange {
                min: Some("5".into()),
                max: Some("12.500".into()),
                currency: "KWD".into()
            })
        );
        assert!(parse("5", "5.0", "USD").is_ok());
        assert!(parse("0", "", "USD").is_ok());
        for (min, max, currency) in [
            ("5", "", ""),
            ("5", "", "US"),
            ("5", "", "U$D"),
            ("", "", "USD"),
            ("5.01", "5", "USD"),
            ("-5", "", "USD"),
            ("+5", "", "USD"),
            ("1e3", "", "USD"),
            ("1,000", "", "USD"),
            ("5.", "", "USD"),
            (".5", "", "USD"),
            ("5.0001", "", "USD"),
            ("1234567890123456", "", "USD"),
        ] {
            assert!(parse(min, max, currency).is_err(), "{min} {max} {currency}");
        }
    }
}
