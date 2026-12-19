use chrono::{NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};

pub const DEFAULT_RECEIPT_FOOTER: &str = "Thank you for your purchase!";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    NotFound,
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
