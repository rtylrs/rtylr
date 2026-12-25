mod flag_limits;
mod reviewers;
pub use flag_limits::{default_short_close, FlagLimits, StoredFlagLimits, MAX_VOIDS};
pub use reviewers::{can_review, clean_reviewers, Reviewer, MAX_REVIEWERS};

use chrono::{NaiveDateTime, Utc};
use onion_platform::pos_history::Who;
use serde::{Deserialize, Serialize};

pub const DEFAULT_RECEIPT_FOOTER: &str = "Thank you for your purchase!";

/// Who saves a setting, and from which register when a till names it.
#[derive(Debug, Clone, Copy)]
pub struct Author {
    pub who: Who,
    pub terminal: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    NotFound,
    InvalidRegisterTypes,
    InvalidTabTerms,
    InvalidReviewers,
    InvalidFlagLimits,
    Other(String),
}

impl From<String> for SettingsError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureSettings {
    #[serde(default)]
    pub tables: bool,
    #[serde(default)]
    pub kitchen_display: bool,
    #[serde(default)]
    pub modifiers: bool,
    #[serde(default)]
    pub combos: bool,
    #[serde(default)]
    pub tips: bool,
    #[serde(default)]
    pub gift_cards: bool,
    #[serde(default)]
    pub customers: bool,
    #[serde(default)]
    pub inventory: bool,
    #[serde(default)]
    pub cash_drawer: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub id: i64,
    pub business_id: i64,
    pub profile: String,
    pub theme: String,
    pub features: FeatureSettings,
    pub receipt_footer: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateSettingsInput {
    pub business_id: i64,
    pub profile: String,
    pub theme: String,
    pub features: FeatureSettings,
    pub has_features: bool,
    pub receipt_footer: String,
}

pub fn default_features(profile: &str) -> FeatureSettings {
    match profile {
        "restaurant" => FeatureSettings {
            tables: true,
            kitchen_display: true,
            modifiers: true,
            combos: true,
            tips: true,
            gift_cards: true,
            customers: true,
            inventory: true,
            cash_drawer: true,
        },
        "quick_service" => FeatureSettings {
            tables: false,
            kitchen_display: true,
            modifiers: true,
            combos: true,
            tips: true,
            gift_cards: true,
            customers: true,
            inventory: true,
            cash_drawer: true,
        },
        _ => FeatureSettings {
            tables: false,
            kitchen_display: false,
            modifiers: false,
            combos: false,
            tips: false,
            gift_cards: true,
            customers: true,
            inventory: true,
            cash_drawer: true,
        },
    }
}

pub fn default_settings(business_id: i64) -> Settings {
    let now = Utc::now().naive_utc();
    Settings {
        id: 0,
        business_id,
        profile: "retail".to_string(),
        theme: "dark".to_string(),
        features: default_features("retail"),
        receipt_footer: DEFAULT_RECEIPT_FOOTER.to_string(),
        created_at: Some(now),
        updated_at: Some(now),
    }
}

pub fn normalize_profile(profile: &str) -> String {
    match profile.trim() {
        value @ ("retail" | "restaurant" | "quick_service") => value.to_string(),
        _ => "retail".to_string(),
    }
}

pub fn normalize_theme(theme: &str) -> String {
    match theme.trim() {
        value @ ("dark" | "light" | "midnight" | "slate" | "aurora") => value.to_string(),
        _ => "dark".to_string(),
    }
}

pub fn normalize_settings(mut settings: Settings) -> Settings {
    settings.profile = normalize_profile(&settings.profile);
    settings.theme = normalize_theme(&settings.theme);
    if settings.receipt_footer.trim().is_empty() {
        settings.receipt_footer = DEFAULT_RECEIPT_FOOTER.to_string();
    }
    settings
}

// These are picker IDs. For example, cash in from the safe is a distinct choice.
const DEFAULT_TYPES: &[&str] = &[
    "expense",
    "paid_out",
    "cash_in",
    "drop",
    "top_up",
    "swap",
    "float",
    "customer_payment",
    "customer_deposit",
];

const ADDITIONAL_TYPES: &[&str] = &[
    "supplier_payment",
    "bill_payment",
    "staff_cash",
    "owner_draw",
    "driver_handover",
    "delivery_on_account",
    "supplier_return",
    "waste",
    "staff_meal",
    "used_in_service",
    "bank_deposit",
];

pub fn default_register_types() -> Vec<String> {
    DEFAULT_TYPES.iter().map(|id| (*id).to_owned()).collect()
}

pub fn known_register_type(id: &str) -> bool {
    DEFAULT_TYPES.contains(&id) || ADDITIONAL_TYPES.contains(&id)
}

pub fn valid_register_types(ids: &[String]) -> bool {
    ids.len() <= DEFAULT_TYPES.len() + ADDITIONAL_TYPES.len()
        && ids
            .iter()
            .enumerate()
            .all(|(index, id)| known_register_type(id) && !ids[..index].contains(id))
}
