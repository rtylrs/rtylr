use onion_pos_sessions::domain::{minor_units, CurrencyAmount};
use onion_pos_settings::domain::FlagLimits;
use serde_json::{json, Value};

pub const VOIDED: &str = "order.voided";
pub const COUNTED: &str = "session.close.counted";
pub const REVIEWED: &str = "register.entry.reviewed";

/// One History line the limits apply to.
#[derive(Debug, Clone, Default)]
pub struct Line {
    pub id: i64,
    pub branch: i64,
    pub terminal: Option<i64>,
    pub session: Option<i64>,
    pub employee: i64,
    pub action: String,
    pub entity_type: String,
    pub entity: Option<i64>,
    pub before: Value,
    pub after: Value,
    /// Hours since the line's event.
    pub age: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Breach {
    Voids(i64),
    ShortClose(CurrencyAmount, String),
    EditAfterClose,
}

impl Breach {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Voids(_) => "voids",
            Self::ShortClose(..) => "short_close",
            Self::EditAfterClose => "edit_after_close",
        }
    }

    /// One key per breach, so a retry or one more void adds no second flag.
    pub fn key(&self, line: &Line) -> String {
        let session = line.session.unwrap_or_default();
        let detail = match self {
            Self::Voids(_) => format!("{session}:{}", line.employee),
            Self::ShortClose(..) => session.to_string(),
            Self::EditAfterClose => line.id.to_string(),
        };
        format!("history.flagged:{}:{detail}", self.code())
    }

    /// The till reads this record, so it says what happened and never the limit.
    pub fn record(&self, line: &Line) -> Value {
        let mut record = json!({"rule": self.code(), "line_id": line.id});
        match self {
            Self::Voids(count) => record["void_count"] = json!(count),
            Self::ShortClose(amount, currency) => {
                record["amount"] = json!(amount.format(minor_units(currency)));
                record["currency"] = json!(currency);
            }
            Self::EditAfterClose => {}
        }
        record
    }
}

pub fn too_many_voids(count: i64, limits: &FlagLimits) -> Option<Breach> {
    limits
        .voids_per_shift
        .filter(|limit| count > i64::from(*limit))
        .map(|_| Breach::Voids(count))
}

/// How far short a count is, when it is above the limit. A close keeps no
/// exchange rate, so only the base currency's count can be compared.
pub fn short_close(count: &Value, limits: &FlagLimits, base: &str) -> Option<Breach> {
    let limit = limits.short_close?;
    if !count["currency"]
        .as_str()?
        .trim()
        .eq_ignore_ascii_case(base)
    {
        return None;
    }
    let difference = CurrencyAmount::parse(count["difference"].as_str()?).ok()?;
    let short = CurrencyAmount(-difference.0);
    (short.0 > 0 && short > limit).then(|| Breach::ShortClose(short, base.to_owned()))
}

/// A stored decimal without the zeros its column pads it with.
fn digits(value: &Value) -> Option<&str> {
    let text = value.as_str()?;
    Some(if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    })
}

/// Whether a review changed the entry. The first review completes it, so a
/// detail that was still empty is not an edit until the entry is approved.
pub fn edited(before: &Value, after: &Value) -> bool {
    const REVIEW: [&str; 2] = ["review_status", "reviewed_by"];
    const NUMBERS: [&str; 2] = ["exchange_rate", "base_amount"];
    let first = before["review_status"].as_str() != Some("approved");
    let (Some(old), Some(new)) = (before.as_object(), after.as_object()) else {
        return false;
    };
    old.keys()
        .chain(new.keys())
        .filter(|field| !REVIEW.contains(&field.as_str()))
        .any(|field| {
            let (was, now) = (&before[field], &after[field]);
            let same = was == now
                || (NUMBERS.contains(&field.as_str())
                    && digits(was).is_some()
                    && digits(was) == digits(now));
            !same && !(first && was.is_null())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits(voids: Option<i32>, short: Option<&str>) -> FlagLimits {
        FlagLimits {
            voids_per_shift: voids,
            short_close: short.map(|amount| CurrencyAmount::parse(amount).unwrap()),
            edits_after_close: true,
        }
    }

    #[test]
    fn only_a_count_strictly_above_the_limit_is_flagged() {
        let three = limits(Some(3), None);
        assert_eq!(too_many_voids(3, &three), None);
        assert_eq!(too_many_voids(4, &three), Some(Breach::Voids(4)));
        assert_eq!(
            too_many_voids(1, &limits(Some(0), None)),
            Some(Breach::Voids(1))
        );
        assert_eq!(too_many_voids(900, &limits(None, None)), None);
    }

    #[test]
    fn a_short_close_is_judged_exactly_and_only_in_the_base_currency() {
        let count = |currency: &str, difference: Value| json!({"currency": currency, "expected": "100", "difference": difference});
        let five = limits(None, Some("5"));
        let flagged = |currency, difference: &str| {
            short_close(&count(currency, json!(difference)), &five, "KWD")
        };
        assert_eq!(flagged("KWD", "-5.000"), None);
        assert_eq!(flagged("KWD", "5.001"), None);
        assert_eq!(
            flagged("KWD", "-5.001"),
            Some(Breach::ShortClose(
                CurrencyAmount::parse("5.001").unwrap(),
                "KWD".into()
            ))
        );
        assert_eq!(flagged("USD", "-900"), None);
        assert_eq!(short_close(&count("KWD", Value::Null), &five, "KWD"), None);
        assert_eq!(
            short_close(&count("KWD", json!("-9")), &limits(None, None), "KWD"),
            None
        );
        let any = limits(None, Some("0"));
        assert_eq!(short_close(&count("KWD", json!("0")), &any, "KWD"), None);
        assert!(short_close(&count("KWD", json!("-0.001")), &any, "KWD").is_some());
    }

    #[test]
    fn completing_or_approving_an_entry_is_not_an_edit_but_changing_it_is() {
        let pending = json!({"amount": "20.00", "category_id": 4, "review_status": "pending"});
        let mut after = pending.clone();
        after["review_status"] = json!("approved");
        after["reviewed_by"] = json!("Maya");
        assert!(!edited(&pending, &after));
        after["exchange_rate"] = json!("89500");
        after["base_amount"] = json!("0.22");
        assert!(!edited(&pending, &after));

        let approved = after.clone();
        after["exchange_rate"] = json!("89500.0000000000");
        assert!(!edited(&approved, &after));
        after["exchange_rate"] = json!("89500.0000000001");
        assert!(edited(&approved, &after));
        after["exchange_rate"] = json!("89500");
        let mut large = after.clone();
        after["base_amount"] = json!("9007199254740993.001");
        large["base_amount"] = json!("9007199254740993.002");
        assert!(edited(&after, &large));
        large["base_amount"] = json!("9007199254740993.0010");
        assert!(!edited(&after, &large));
        after["base_amount"] = json!("0.22");
        after["reference_number"] = json!("INV-7");
        assert!(edited(&approved, &after));

        let mut moved = pending.clone();
        moved["category_id"] = json!(9);
        assert!(edited(&pending, &moved));
        moved.as_object_mut().unwrap().remove("category_id");
        assert!(edited(&pending, &moved));
    }
}
