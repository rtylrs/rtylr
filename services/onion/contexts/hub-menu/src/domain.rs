use chrono::NaiveDateTime;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuErrorClass {
    FeatureDisabled,
    ProfileInvalid,
    PresetNotFound,
    PresetInvalid,
    BranchItemInvalid,
    TranslationInvalid,
    CurrencyInvalid,
    StampCardNotFound,
    StampCardInvalid,
    TableActionInvalid,
    EventInvalid,
    GuestCaptureInvalid,
    ReviewInvalid,
    UnsafeCustomCss,
    BannerNotFound,
    BannerInvalid,
    InvalidMenuItems,
    Storage,
}

#[derive(Debug, Clone)]
pub struct MenuError {
    pub class: MenuErrorClass,
    pub message: String,
}

impl MenuError {
    pub fn new(class: MenuErrorClass, message: impl Into<String>) -> Self {
        Self {
            class,
            message: message.into(),
        }
    }

    pub fn feature_disabled(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::FeatureDisabled,
            format!("feature is disabled: {}", detail.as_ref()),
        )
    }

    pub fn profile_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::ProfileInvalid,
            format!("invalid menu profile input: {}", detail.as_ref()),
        )
    }

    pub fn preset_not_found() -> Self {
        Self::new(MenuErrorClass::PresetNotFound, "menu preset not found")
    }

    pub fn preset_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::PresetInvalid,
            format!("invalid menu preset input: {}", detail.as_ref()),
        )
    }

    pub fn branch_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::BranchItemInvalid,
            format!("invalid branch menu item input: {}", detail.as_ref()),
        )
    }

    pub fn translation_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::TranslationInvalid,
            format!("invalid menu translation input: {}", detail.as_ref()),
        )
    }

    pub fn currency_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::CurrencyInvalid,
            format!("invalid menu currency input: {}", detail.as_ref()),
        )
    }

    pub fn stamp_not_found() -> Self {
        Self::new(MenuErrorClass::StampCardNotFound, "stamp card not found")
    }

    pub fn stamp_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::StampCardInvalid,
            format!("invalid stamp card input: {}", detail.as_ref()),
        )
    }

    pub fn table_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::TableActionInvalid,
            format!("invalid table action input: {}", detail.as_ref()),
        )
    }

    pub fn event_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::EventInvalid,
            format!("invalid menu event input: {}", detail.as_ref()),
        )
    }

    pub fn guest_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::GuestCaptureInvalid,
            format!("invalid guest capture input: {}", detail.as_ref()),
        )
    }

    pub fn review_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::ReviewInvalid,
            format!("invalid menu review input: {}", detail.as_ref()),
        )
    }

    pub fn unsafe_css(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::UnsafeCustomCss,
            format!(
                "custom CSS contains disallowed directives: {}",
                detail.as_ref()
            ),
        )
    }

    pub fn banner_not_found() -> Self {
        Self::new(MenuErrorClass::BannerNotFound, "menu banner not found")
    }

    pub fn banner_invalid(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::BannerInvalid,
            format!("invalid menu banner input: {}", detail.as_ref()),
        )
    }

    pub fn invalid_menu_items(detail: impl AsRef<str>) -> Self {
        Self::new(
            MenuErrorClass::InvalidMenuItems,
            format!("invalid hub menu items: {}", detail.as_ref()),
        )
    }

    pub fn storage(detail: impl Into<String>) -> Self {
        Self::new(MenuErrorClass::Storage, detail)
    }
}

impl std::fmt::Display for MenuError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for MenuError {}

pub const MAX_CUSTOM_CSS_BYTES: usize = 32 * 1024;
pub const MAX_PREP_MINUTES: i32 = 120;

static CSS_COMMENT_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").expect("valid CSS comment regex"));

static DISALLOWED_CSS_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)@import\b",
        r"(?i)@charset\b",
        r"(?i)@font-face\b",
        r"(?i)@namespace\b",
        r"(?i)javascript\s*:",
        r"(?i)vbscript\s*:",
        r"(?i)expression\s*\(",
        r"(?i)behavior\s*:",
        r"(?i)-moz-binding\s*:",
        r"(?i)</\s*style",
        r"(?i)<\s*script",
        r"(?i)\burl\s*\(",
    ]
    .into_iter()
    .map(|pattern| Regex::new(pattern).expect("valid CSS guard regex"))
    .collect()
});

static PROTECTED_SELECTOR_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(poweredby|powered-by|data-rtylr-powered|\bfooter\b)")
        .expect("valid protected selector regex")
});

pub fn sanitize_custom_css(raw: &str) -> Result<String, MenuError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() > MAX_CUSTOM_CSS_BYTES {
        return Err(MenuError::unsafe_css(format!(
            "custom_css exceeds {MAX_CUSTOM_CSS_BYTES} bytes"
        )));
    }
    if trimmed.contains('\\') {
        return Err(MenuError::unsafe_css(
            "CSS escape sequences are not allowed",
        ));
    }
    let no_comments = CSS_COMMENT_PATTERN.replace_all(trimmed, "");
    let no_comments = no_comments.trim();
    if no_comments.contains("/*") || no_comments.contains("*/") {
        return Err(MenuError::unsafe_css("unclosed CSS comment"));
    }
    if no_comments.is_empty() {
        return Ok(String::new());
    }
    for pattern in DISALLOWED_CSS_PATTERNS.iter() {
        if pattern.is_match(no_comments) {
            return Err(MenuError::unsafe_css("matched forbidden CSS construct"));
        }
    }
    scope_css_to_menu_root(no_comments)
}

fn scope_css_to_menu_root(css: &str) -> Result<String, MenuError> {
    let bytes = css.as_bytes();
    let n = bytes.len();
    let mut out = String::new();
    let mut i = 0usize;
    while i < n {
        while i < n && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r') {
            i += 1;
        }
        if i >= n {
            break;
        }
        if bytes[i] == b'@' {
            let Some(open_idx) = css[i..].find('{') else {
                return Err(MenuError::unsafe_css("invalid at-rule"));
            };
            let header = css[i..i + open_idx].trim();
            if !header.to_lowercase().starts_with("@media") {
                return Err(MenuError::unsafe_css(format!(
                    "unsupported at-rule {:?}",
                    header
                )));
            }
            let body_start = i + open_idx + 1;
            let mut depth = 1i32;
            let mut j = body_start;
            while j < n && depth > 0 {
                if bytes[j] == b'{' {
                    depth += 1;
                } else if bytes[j] == b'}' {
                    depth -= 1;
                }
                j += 1;
            }
            if depth != 0 {
                return Err(MenuError::unsafe_css("unbalanced braces in @media rule"));
            }
            let inner = scope_css_to_menu_root(&css[body_start..j - 1])?;
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(header);
            out.push_str(" {\n");
            out.push_str(&inner);
            out.push_str("\n}");
            i = j;
            continue;
        }
        let Some(open_idx) = css[i..].find('{') else {
            return Err(MenuError::unsafe_css("malformed CSS rule"));
        };
        let selector_list = css[i..i + open_idx].trim();
        let Some(close_rel) = css[i + open_idx + 1..].find('}') else {
            return Err(MenuError::unsafe_css("unclosed CSS rule"));
        };
        let declarations = css[i + open_idx + 1..i + open_idx + 1 + close_rel].trim();
        if declarations.contains('{') {
            return Err(MenuError::unsafe_css(
                "nested rule blocks are not supported",
            ));
        }
        let mut scoped_selectors = Vec::new();
        for selector in selector_list.split(',') {
            let selector = selector.trim();
            if selector.is_empty() {
                continue;
            }
            if PROTECTED_SELECTOR_PATTERN.is_match(selector) {
                return Err(MenuError::unsafe_css(
                    "selector targets protected attribution footer",
                ));
            }
            let lower = selector.to_lowercase();
            let scoped = if matches!(lower.as_str(), ":root" | "html" | "body") {
                ".rtylr-menu-root".to_string()
            } else if selector.starts_with(".rtylr-menu-root") {
                selector.to_string()
            } else {
                format!(".rtylr-menu-root {selector}")
            };
            scoped_selectors.push(scoped);
        }
        if scoped_selectors.is_empty() {
            return Err(MenuError::unsafe_css("empty CSS selector"));
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&scoped_selectors.join(", "));
        out.push_str(" { ");
        out.push_str(declarations);
        out.push_str(" }");
        i = i + open_idx + 1 + close_rel + 1;
    }
    Ok(out)
}

pub fn default_draft_config_json() -> &'static str {
    r##"{"pages":{"menu":true,"about":false,"gallery":false,"reviews":false,"offers":false},"header":{"coverHeight":"md","showLogo":true,"showDescription":true,"showMeta":true,"sticky":true},"nav":{"style":"underline","size":"md"},"items":{"layout":"grid","columns":2,"imagePosition":"top","imageSize":"md","showDescription":true,"showBadges":true,"cardRadius":"md"},"colors":{"primary":"#111827","secondary":"#374151","accent":"#4583C4","bg":"#f9f9f7","surface":"#ffffff","text":"#1a1a1a"},"typography":{"headingFont":"system","bodyFont":"system","fontSize":"md"},"mode":"light","features":{"enableOrdering":true,"fulfillmentModes":{"dineIn":true,"selfService":true,"pickup":true,"delivery":false},"tableActions":{"callWaiter":true,"requestBill":true,"splitBill":false},"enableLoyaltyStamps":true,"enableCrmCapture":true,"enableAiAssistant":true,"enableBanners":true,"enableUpsells":true,"enableDietaryFilters":true,"enableCurrencySwitcher":true,"enableLanguageSwitcher":true,"enableSearch":true},"payment":{"mode":"pos","redirectUrl":""}}"##
}

#[derive(Debug, Clone, Default)]
pub struct Banner {
    pub id: i64,
    pub business_id: i64,
    pub title: String,
    pub body: String,
    pub image_url: String,
    pub link_url: String,
    pub position: i32,
    pub is_active: bool,
    pub starts_at: Option<NaiveDateTime>,
    pub ends_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct BannerInput {
    pub title: String,
    pub body: String,
    pub image_url: String,
    pub link_url: String,
    pub position: i32,
    pub is_active: bool,
    pub starts_at: Option<NaiveDateTime>,
    pub ends_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct MenuProfile {
    pub id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub draft_config_json: String,
    pub published_config_json: String,
    pub custom_css: String,
    pub published_custom_css: String,
    pub white_label_hide_badge: bool,
    pub default_locale: String,
    pub enabled_locales: Vec<String>,
    pub default_currency: String,
    pub is_published: bool,
    pub published_at: Option<NaiveDateTime>,
    pub cloned_from_location_id: i64,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct SaveMenuProfileDraftInput {
    pub location_id: i64,
    pub draft_config_json: String,
    pub custom_css: Option<String>,
    pub white_label_hide_badge: Option<bool>,
    pub default_locale: Option<String>,
    pub enabled_locales: Vec<String>,
    pub default_currency: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MenuPreset {
    pub id: i64,
    pub business_id: i64,
    pub name: String,
    pub config_json: String,
    pub is_system: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct BranchMenuItem {
    pub id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub menu_item_id: i64,
    pub is_visible: bool,
    pub has_price_override: bool,
    pub price_override: f64,
    pub display_order: i32,
    pub featured_badge: String,
    pub dietary_tags: Vec<String>,
    pub allergens: Vec<String>,
    pub calories: i32,
    pub media_urls: Vec<String>,
    pub upsell_item_ids: Vec<i64>,
    pub prep_minutes: Option<i32>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct BranchPrepMinutes {
    pub location_id: i64,
    pub menu_item_id: i64,
    pub prep_minutes: i32,
}

pub fn resolve_prep_minutes(rows: &[BranchPrepMinutes], location_id: i64) -> HashMap<i64, i32> {
    let mut out = HashMap::with_capacity(rows.len());
    for row in rows {
        if row.location_id != location_id && out.contains_key(&row.menu_item_id) {
            continue;
        }
        out.insert(row.menu_item_id, row.prep_minutes);
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct MenuTranslation {
    pub id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub entity_type: String,
    pub entity_id: String,
    pub locale: String,
    pub field: String,
    pub value: String,
    pub source: String,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct TranslationSourceEntry {
    pub entity_type: String,
    pub entity_id: String,
    pub field: String,
    pub source_text: String,
}

#[derive(Debug, Clone, Default)]
pub struct MenuCurrency {
    pub id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub code: String,
    pub symbol: String,
    pub exchange_rate: f64,
    pub decimal_places: i32,
    pub is_default: bool,
    pub is_active: bool,
    pub position: i32,
}

#[derive(Debug, Clone, Default)]
pub struct StampCard {
    pub id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub title: String,
    pub description: String,
    pub stamps_required: i32,
    pub reward_type: String,
    pub reward_label: String,
    pub reward_item_id: i64,
    pub reward_value: f64,
    pub qualifying_min_amount: f64,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct CustomerStampProgress {
    pub stamp_card_id: i64,
    pub card_title: String,
    pub stamps_count: i32,
    pub stamps_required: i32,
    pub rewards_unlocked: i32,
    pub rewards_redeemed: i32,
    pub reward_label: String,
}

#[derive(Debug, Clone, Default)]
pub struct TableAction {
    pub id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub table_id: i64,
    pub table_label: String,
    pub action_type: String,
    pub status: String,
    pub note: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct MenuEventInput {
    pub location_id: i64,
    pub table_id: i64,
    pub session_id: String,
    pub event_type: String,
    pub item_id: i64,
    pub locale: String,
    pub currency: String,
}

#[derive(Debug, Clone, Default)]
pub struct AnalyticsCount {
    pub event_type: String,
    pub count: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AnalyticsSummary {
    pub counts: Vec<AnalyticsCount>,
    pub qr_scans: i64,
    pub menu_views: i64,
    pub item_views: i64,
    pub add_to_carts: i64,
    pub checkout_starts: i64,
    pub orders_placed: i64,
}

#[derive(Debug, Clone, Default)]
pub struct PublicHostResolution {
    pub found: bool,
    pub business_id: i64,
    pub business_slug: String,
    pub domain: String,
}

#[derive(Debug, Clone, Default)]
pub struct MenuReview {
    pub id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub author_name: String,
    pub rating: i32,
    pub comment: String,
    pub status: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct PublicMenuBundle {
    pub profile: MenuProfile,
    pub banners: Vec<Banner>,
    pub branch_items: Vec<BranchMenuItem>,
    pub currencies: Vec<MenuCurrency>,
    pub translations: Vec<MenuTranslation>,
    pub stamp_cards: Vec<StampCard>,
    pub reviews: Vec<MenuReview>,
}

fn config_object(config_json: &str) -> Option<serde_json::Value> {
    if config_json.trim().is_empty() {
        return None;
    }
    let value = serde_json::from_str::<serde_json::Value>(config_json).ok()?;
    value.is_object().then_some(value)
}

fn feature_switch(config_json: &str, key: &str, default_value: bool) -> bool {
    let Some(root) = config_object(config_json) else {
        return default_value;
    };
    let Some(features) = root.get("features") else {
        return default_value;
    };
    if features.is_null() {
        return default_value;
    }
    let Some(features) = features.as_object() else {
        return default_value;
    };
    match features.get(key) {
        Some(serde_json::Value::Bool(value)) => *value,
        _ => default_value,
    }
}

pub fn is_loyalty_stamps_enabled(config_json: &str) -> bool {
    feature_switch(config_json, "enableLoyaltyStamps", true)
}

pub fn is_crm_capture_enabled(config_json: &str) -> bool {
    feature_switch(config_json, "enableCrmCapture", true)
}

pub fn is_reviews_page_enabled(config_json: &str) -> bool {
    if config_json.trim().is_empty() {
        return false;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(config_json) else {
        return false;
    };
    if !value.is_object() {
        return false;
    }
    let Some(pages) = value.get("pages") else {
        return false;
    };
    if pages.is_null() {
        return false;
    }
    let Some(pages) = pages.as_object() else {
        return false;
    };
    matches!(pages.get("reviews"), Some(serde_json::Value::Bool(true)))
}

pub fn normalize_public_host(host: &str) -> String {
    let normalized = host.trim().to_lowercase();
    let without_port = match normalized.find(':') {
        Some(index) if index > 0 => normalized[..index].to_string(),
        _ => normalized,
    };
    without_port
        .strip_suffix('.')
        .unwrap_or(&without_port)
        .to_string()
}

pub fn normalize_locale(locale: &str) -> String {
    let loc = locale.trim().to_lowercase();
    if loc.len() > 16 {
        String::new()
    } else {
        loc
    }
}

pub fn normalize_locales(locales: &[String], default_locale: &str) -> Vec<String> {
    let mut seen = HashSet::with_capacity(locales.len() + 1);
    let mut out = Vec::with_capacity(locales.len() + 1);
    let mut add = |raw: &str| {
        let loc = normalize_locale(raw);
        if loc.is_empty() || !seen.insert(loc.clone()) {
            return;
        }
        out.push(loc);
    };
    if !default_locale.is_empty() {
        add(default_locale);
    }
    for locale in locales {
        add(locale);
    }
    if out.is_empty() {
        out.push("en".to_string());
    }
    out
}

pub fn translation_key(entity_type: &str, entity_id: &str, locale: &str, field: &str) -> String {
    format!(
        "{}|{}|{}|{}",
        entity_type.to_lowercase(),
        entity_id,
        locale.to_lowercase(),
        field.to_lowercase()
    )
}

pub fn format_time_utc(value: Option<NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

pub fn truncate_bytes(value: &str, max: usize) -> String {
    if value.len() <= max {
        return value.to_string();
    }
    String::from_utf8_lossy(&value.as_bytes()[..max]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_custom_css_allows_safe_scoped_rules() {
        let css = ".rtylr-menu-root { --menu-accent: #c8a96e; letter-spacing: 0.02em; }";
        assert_eq!(sanitize_custom_css(css).unwrap(), css);
        let scoped = sanitize_custom_css("body { color: #111; } .card, h2 { margin: 0; }").unwrap();
        assert!(scoped.contains(".rtylr-menu-root { color: #111; }"));
        assert!(scoped.contains(".rtylr-menu-root .card, .rtylr-menu-root h2 { margin: 0; }"));
    }

    #[test]
    fn sanitize_custom_css_rejects_dangerous_directives() {
        let cases = [
            "@import url('https://evil.example/a.css');".to_string(),
            "body { background: url(https://evil.example/leak?x=1); }".to_string(),
            "body { background: u/*bypass*/rl(https://evil.example/leak); }".to_string(),
            r"body { background: \75rl(https://evil.example/leak); }".to_string(),
            "a { background: url(javascript:alert(1)); }".to_string(),
            "div { width: expression(alert(1)); }".to_string(),
            "</style><script>alert(1)</script>".to_string(),
            "footer { display: none !important; }".to_string(),
            ".rtylr-menu-root .layout__poweredBy { opacity: 0; }".to_string(),
            "a".repeat(MAX_CUSTOM_CSS_BYTES + 1),
        ];
        for case in cases {
            assert_eq!(
                sanitize_custom_css(&case).unwrap_err().class,
                MenuErrorClass::UnsafeCustomCss
            );
        }
    }

    #[test]
    fn published_switch_defaults() {
        let cases: [(&str, fn(&str) -> bool, bool); 3] = [
            ("loyalty", is_loyalty_stamps_enabled, true),
            ("capture", is_crm_capture_enabled, true),
            ("reviews", is_reviews_page_enabled, false),
        ];
        for (name, read, absent) in cases {
            for config in [
                "",
                "   ",
                "{not json",
                "{}",
                r#"{"features":{},"pages":{}}"#,
            ] {
                assert_eq!(read(config), absent, "{name} with {config:?}");
            }
        }
        assert!(!is_loyalty_stamps_enabled(
            r#"{"features":{"enableLoyaltyStamps":false}}"#
        ));
        assert!(is_loyalty_stamps_enabled(
            r#"{"features":{"enableLoyaltyStamps":true}}"#
        ));
        assert!(!is_crm_capture_enabled(
            r#"{"features":{"enableCrmCapture":false}}"#
        ));
        assert!(is_crm_capture_enabled(
            r#"{"features":{"enableCrmCapture":true}}"#
        ));
        assert!(!is_reviews_page_enabled(r#"{"pages":{"reviews":false}}"#));
        assert!(is_reviews_page_enabled(r#"{"pages":{"reviews":true}}"#));
    }

    #[test]
    fn normalize_public_host_gives_one_spelling_per_host() {
        for host in [
            "menu.example.com",
            "Menu.Example.com",
            " menu.example.com ",
            "menu.example.com.",
            "MENU.example.com.:443",
            "menu.example.com:8080",
        ] {
            assert_eq!(normalize_public_host(host), "menu.example.com");
        }
    }

    #[test]
    fn resolve_prep_minutes_prefers_branch_over_default() {
        let rows = vec![
            BranchPrepMinutes {
                location_id: 3,
                menu_item_id: 10,
                prep_minutes: 4,
            },
            BranchPrepMinutes {
                location_id: 0,
                menu_item_id: 10,
                prep_minutes: 12,
            },
            BranchPrepMinutes {
                location_id: 0,
                menu_item_id: 11,
                prep_minutes: 0,
            },
            BranchPrepMinutes {
                location_id: 9,
                menu_item_id: 12,
                prep_minutes: 5,
            },
        ];
        let out = resolve_prep_minutes(&rows, 3);
        assert_eq!(out.get(&10), Some(&4));
        assert_eq!(out.get(&11), Some(&0));
        assert!(!out.contains_key(&12));
        let out = resolve_prep_minutes(&rows, 0);
        assert_eq!(out.get(&10), Some(&12));
        assert_eq!(out.get(&11), Some(&0));
    }
}
