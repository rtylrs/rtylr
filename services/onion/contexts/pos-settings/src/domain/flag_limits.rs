use onion_pos_sessions::domain::CurrencyAmount;
use serde::{Deserialize, Serialize};

pub const MAX_VOIDS: i32 = 1000;
const DEFAULT_VOIDS: i32 = 3;

/// Currencies in which being 5 short is worth a look. In others 5 may be next
/// to nothing and would flag every shift.
const DEFAULT_SHORT_CLOSE: &[&str] = &[
    "AED", "AUD", "BHD", "CAD", "CHF", "EUR", "GBP", "JOD", "KWD", "NZD", "OMR", "QAR", "SAR",
    "SGD", "USD",
];

/// 5 in the base currency, or nothing until the business sets its own amount.
pub fn default_short_close(currency: &str) -> Option<CurrencyAmount> {
    DEFAULT_SHORT_CLOSE
        .contains(&currency)
        .then(|| CurrencyAmount::from_cents(500))
}

/// A History line is flagged when it goes strictly above one of these. `None`
/// never flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagLimits {
    pub voids_per_shift: Option<i32>,
    pub short_close: Option<CurrencyAmount>,
    pub edits_after_close: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFlagLimits {
    pub voids_per_shift: Option<i32>,
    pub short_close: Option<String>,
    /// What `short_close` is in, so it is not read in another currency later.
    pub currency: String,
    pub edits_after_close: bool,
}

impl FlagLimits {
    pub fn defaults(currency: &str) -> Self {
        Self {
            voids_per_shift: Some(DEFAULT_VOIDS),
            short_close: default_short_close(currency),
            edits_after_close: true,
        }
    }

    pub fn from_stored(stored: Option<StoredFlagLimits>, currency: &str) -> Self {
        let Some(stored) = stored else {
            return Self::defaults(currency);
        };
        let short_close = match stored.short_close {
            None => None,
            Some(amount) if stored.currency == currency => CurrencyAmount::parse(&amount).ok(),
            Some(_) => default_short_close(currency),
        };
        Self {
            voids_per_shift: stored.voids_per_shift,
            short_close,
            edits_after_close: stored.edits_after_close,
        }
    }

    pub fn stored(&self, currency: &str) -> StoredFlagLimits {
        StoredFlagLimits {
            voids_per_shift: self.voids_per_shift,
            short_close: self.short_close.map(CurrencyAmount::string),
            currency: currency.to_owned(),
            edits_after_close: self.edits_after_close,
        }
    }

    pub fn valid(&self) -> bool {
        self.voids_per_shift
            .is_none_or(|voids| (0..=MAX_VOIDS).contains(&voids))
            && self.short_close.is_none_or(|amount| amount.0 >= 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_amount_is_never_read_in_another_currency() {
        let limits = FlagLimits {
            voids_per_shift: None,
            short_close: Some(CurrencyAmount::parse("12.5").unwrap()),
            edits_after_close: false,
        };
        let stored = Some(limits.stored("EUR"));
        assert_eq!(FlagLimits::from_stored(stored.clone(), "EUR"), limits);
        let moved = FlagLimits::from_stored(stored.clone(), "USD");
        assert_eq!(moved.short_close, CurrencyAmount::parse("5").ok());
        assert_eq!(moved.voids_per_shift, None);
        assert_eq!(FlagLimits::from_stored(stored, "LBP").short_close, None);
        let off = FlagLimits {
            short_close: None,
            ..limits
        };
        assert_eq!(
            FlagLimits::from_stored(Some(off.stored("EUR")), "USD").short_close,
            None
        );
    }
}
