use std::fmt;

use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Serialize;

pub const FREE_INCLUDED_SEAT_LIMIT: i64 = 10;

pub const ALLOWED_RESOURCE_TABLE_PREFIXES: &[&str] = &[
    "booking_", "careers_", "crm_", "erp_", "finance_", "flow_", "hr_", "oauth_", "pos_", "store_",
    "support_", "voxire_", "rtylr_",
];

pub const ALLOWED_RESOURCE_TABLES: &[&str] = &[
    "access_requests",
    "activity_log",
    "addons",
    "businesses",
    "chat_sessions",
    "clients",
    "config",
    "conversation_messages",
    "conversation_summaries",
    "custom_domains",
    "email_jobs",
    "expenses",
    "faq",
    "feature_flags",
    "users",
];

const SENSITIVE_COLUMN_PARTS: &[&str] = &[
    "password",
    "secret",
    "token",
    "api_key",
    "apikey",
    "private_key",
    "credential",
    "cookie",
];

const ISO_REGIONS: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS XK YE YT ZA ZM ZW";

const ISO_CURRENCIES: &str = "AED AFN ALL AMD AOA ARS AUD AWG AZN BAM BBD BDT BHD BIF BMD BND BOB BOV BRL BSD BTN BWP BYN BZD CAD CDF CHE CHF CHW CLF CLP CNY COP COU CRC CUC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB EUR FJD FKP GBP GEL GHS GIP GMD GNF GTQ GYD HKD HNL HTG HUF IDR ILS INR IQD IRR ISK JMD JOD JPY KES KGS KHR KMF KPW KRW KWD KYD KZT LAK LBP LKR LRD LSL LYD MAD MDL MGA MKD MMK MNT MOP MRU MUR MVR MWK MXN MXV MYR MZN NAD NGN NIO NOK NPR NZD OMR PAB PEN PGK PHP PKR PLN PYG QAR RON RSD RUB RWF SAR SBD SCR SDG SEK SGD SHP SLE SOS SRD SSP STN SVC SYP SZL THB TJS TMT TND TOP TRY TTD TWD TZS UAH UGX USD USN UYI UYU UYW UZS VED VES VND VUV WST XAF XAG XAU XBA XBB XBC XBD XCD XCG XDR XOF XPD XPF XPT XSU XUA YER ZAR ZMW ZWG";

pub fn is_allowed_resource_table(table: &str) -> bool {
    if ALLOWED_RESOURCE_TABLES.contains(&table) {
        return true;
    }
    ALLOWED_RESOURCE_TABLE_PREFIXES
        .iter()
        .any(|prefix| table.starts_with(prefix))
}

pub fn is_sensitive_resource_column(name: &str) -> bool {
    let column = name.to_lowercase();
    SENSITIVE_COLUMN_PARTS
        .iter()
        .any(|part| column.contains(part))
        || column == "session_id"
        || column.ends_with("_session_id")
}

pub fn is_writable_column(column: &ResourceColumnRow) -> bool {
    let extra = column.extra.to_lowercase();
    !column.is_primary
        && !is_sensitive_resource_column(&column.name)
        && !extra.contains("auto_increment")
        && !extra.contains("generated")
}

pub fn normalize_region(region: &str) -> String {
    let region = region.trim().to_ascii_uppercase();
    if region.len() != 2 || !region.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return String::new();
    }
    if ISO_REGIONS
        .split_ascii_whitespace()
        .any(|code| code == region)
    {
        region
    } else {
        String::new()
    }
}

pub fn normalize_currency(code: &str) -> String {
    let code = code.trim().to_ascii_uppercase();
    if code.len() != 3 || code == "XXX" || code == "XTS" {
        return String::new();
    }
    if ISO_CURRENCIES
        .split_ascii_whitespace()
        .any(|currency| currency == code.as_str())
    {
        code
    } else {
        String::new()
    }
}

pub fn normalize_region_price(
    mut row: PlanRegionPriceRow,
) -> Result<PlanRegionPriceRow, ConsoleError> {
    row.region = normalize_region(&row.region);
    row.currency = normalize_currency(&row.currency);
    row.paddle_price_id = row.paddle_price_id.trim().to_string();
    if row.region.is_empty()
        || row.currency.is_empty()
        || row.price_per_seat_cents < 0
        || row.annual_price_per_seat_cents < 0
    {
        return Err(ConsoleError::InvalidRegionPrice);
    }
    Ok(row)
}

pub fn parse_optional_time(value: &str) -> Result<Option<NaiveDateTime>, ()> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(Some(parsed.with_timezone(&Utc).naive_utc()));
    }
    if let Ok(parsed) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M") {
        return Ok(Some(parsed));
    }
    if let Ok(parsed) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Ok(parsed.and_hms_opt(0, 0, 0));
    }
    Err(())
}

#[derive(Debug, Clone)]
pub enum ConsoleError {
    NoRows,
    RecordNotFound,
    InvalidRegionPrice,
    InvalidSubscription(String),
    NotOrganizationOwner,
    BusinessNotOwnedByUser,
    BusinessRequired,
    OwnerHasSeveralBusinesses,
    AddonNotFound,
    DeleteSelf,
    DeleteConsoleAdmin,
    UserHasBilledPlan,
    OwnedBusinessesInUse(Vec<BusinessRef>),
    ResourceNotAllowed(String),
    PartlyErased(Box<ConsoleError>),
    Other(String),
}

impl ConsoleError {
    pub fn partly_erased(source: ConsoleError) -> Self {
        Self::PartlyErased(Box::new(source))
    }

    pub fn partly_erased_from_message(message: String) -> Self {
        Self::PartlyErased(Box::new(Self::Other(message)))
    }

    pub fn is_no_rows(&self) -> bool {
        match self {
            Self::NoRows => true,
            Self::PartlyErased(source) => source.is_no_rows(),
            _ => false,
        }
    }

    pub fn is_partly_erased(&self) -> bool {
        matches!(self, Self::PartlyErased(_))
    }

    pub fn in_use(&self) -> Option<&[BusinessRef]> {
        match self {
            Self::OwnedBusinessesInUse(businesses) => Some(businesses),
            Self::PartlyErased(source) => source.in_use(),
            _ => None,
        }
    }

    pub fn is_delete_self(&self) -> bool {
        match self {
            Self::DeleteSelf => true,
            Self::PartlyErased(source) => source.is_delete_self(),
            _ => false,
        }
    }

    pub fn is_delete_console_admin(&self) -> bool {
        match self {
            Self::DeleteConsoleAdmin => true,
            Self::PartlyErased(source) => source.is_delete_console_admin(),
            _ => false,
        }
    }

    pub fn is_user_has_billed_plan(&self) -> bool {
        match self {
            Self::UserHasBilledPlan => true,
            Self::PartlyErased(source) => source.is_user_has_billed_plan(),
            _ => false,
        }
    }
}

impl fmt::Display for ConsoleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRows => write!(formatter, "sql: no rows in result set"),
            Self::RecordNotFound => write!(formatter, "record not found"),
            Self::InvalidRegionPrice => write!(formatter, "invalid region price"),
            Self::InvalidSubscription(message) => {
                write!(formatter, "invalid subscription input: {message}")
            }
            Self::NotOrganizationOwner => {
                write!(
                    formatter,
                    "access can only be granted to organization owners"
                )
            }
            Self::BusinessNotOwnedByUser => {
                write!(formatter, "business does not belong to the requested owner")
            }
            Self::BusinessRequired => write!(formatter, "business_id is required"),
            Self::OwnerHasSeveralBusinesses => {
                write!(
                    formatter,
                    "this owner has several businesses; pass business_id"
                )
            }
            Self::AddonNotFound => write!(formatter, "addon not found"),
            Self::DeleteSelf => write!(formatter, "console admins cannot delete their own account"),
            Self::DeleteConsoleAdmin => {
                write!(
                    formatter,
                    "remove console admin access before deleting this user"
                )
            }
            Self::UserHasBilledPlan => {
                write!(
                    formatter,
                    "user has a Paddle subscription that can still bill"
                )
            }
            Self::OwnedBusinessesInUse(businesses) => {
                write!(formatter, "user owns businesses other members still use: ")?;
                for (index, business) in businesses.iter().enumerate() {
                    if index > 0 {
                        write!(formatter, ", ")?;
                    }
                    write!(formatter, "{} (#{})", business.name, business.id)?;
                }
                Ok(())
            }
            Self::ResourceNotAllowed(table) => {
                write!(formatter, "console resource is not allowlisted: {table}")
            }
            Self::PartlyErased(source) => write!(formatter, "{source}"),
            Self::Other(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for ConsoleError {}

impl From<String> for ConsoleError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct BusinessRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct UserRow {
    pub id: i64,
    pub email: String,
    pub full_name: Option<String>,
    pub business_id: Option<i64>,
    pub is_console_admin: bool,
    pub is_banned: bool,
    pub ban_reason: Option<String>,
    pub banned_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct BusinessRow {
    pub id: i64,
    pub name: String,
    pub owner_id: i64,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct CreateBusinessOwnerParams {
    pub email: String,
    pub password_hash: String,
    pub full_name: String,
    pub business_name: String,
    pub industry: String,
    pub country: String,
    pub timezone: String,
    pub currency: String,
    pub grant_plan: bool,
    pub plan_id: i64,
    pub subscription_status: String,
    pub grant_days: i64,
}

#[derive(Debug, Clone, Default)]
pub struct CreateBusinessOwnerRow {
    pub owner_id: i64,
    pub business_id: i64,
    pub subscription_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct CreateBusinessOwnerInput {
    pub email: String,
    pub password: String,
    pub full_name: String,
    pub business_name: String,
    pub industry: String,
    pub country: String,
    pub timezone: String,
    pub currency: String,
    pub grant_plan: bool,
    pub plan_id: i64,
    pub subscription_status: String,
    pub grant_days: i64,
}

#[derive(Debug, Clone, Default)]
pub struct CreateBusinessOwnerResult {
    pub owner: UserRow,
    pub business: BusinessRow,
    pub subscription: Option<SubscriptionRow>,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct SubscriptionRow {
    pub id: i64,
    pub business_id: i64,
    pub business_name: Option<String>,
    pub owner_id: i64,
    pub owner_name: Option<String>,
    pub owner_email: Option<String>,
    pub plan_id: i64,
    pub plan_name: String,
    pub status: String,
    pub seat_count: i64,
    pub active_seat_count: i64,
    pub included_seat_count: i64,
    pub billable_seat_count: i64,
    pub trial_ends_at: Option<NaiveDateTime>,
    pub next_billing_date: Option<NaiveDateTime>,
    pub current_period_ends_at: Option<NaiveDateTime>,
    pub paddle_subscription_id: Option<String>,
    pub paddle_customer_id: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct SubscriptionWriteInput {
    pub business_id: i64,
    pub owner_id: i64,
    pub plan_id: i64,
    pub status: String,
    pub seat_count: i64,
    pub trial_ends_at: Option<NaiveDateTime>,
    pub next_billing_date: Option<NaiveDateTime>,
    pub current_period_ends_at: Option<NaiveDateTime>,
    pub total_days: Option<i64>,
    pub paddle_subscription_id: String,
    pub paddle_customer_id: String,
}

#[derive(Debug, Clone, Default)]
pub struct SubscriptionWriteParams {
    pub business_id: i64,
    pub plan_id: i64,
    pub status: String,
    pub seat_count: i64,
    pub trial_ends_at: Option<NaiveDateTime>,
    pub next_billing_date: Option<NaiveDateTime>,
    pub current_period_ends_at: Option<NaiveDateTime>,
    pub paddle_subscription_id: Option<String>,
    pub paddle_customer_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PlanRow {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub price_per_seat_cents: i64,
    pub annual_price_per_seat_cents: i64,
    pub trial_days: i64,
    pub max_seats: Option<i64>,
    pub max_locations: Option<i64>,
    pub is_active: bool,
    pub is_solo: bool,
    pub is_featured: bool,
    pub tier_order: i64,
    pub tagline: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct PlanRegionPriceRow {
    pub plan_id: i64,
    pub region: String,
    pub currency: String,
    pub price_per_seat_cents: i64,
    pub annual_price_per_seat_cents: i64,
    pub paddle_price_id: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct GrantRow {
    pub id: i64,
    pub business_id: Option<i64>,
    pub business_name: Option<String>,
    pub owner_id: Option<i64>,
    pub owner_name: Option<String>,
    pub owner_email: Option<String>,
    pub plan_id: i64,
    pub plan_name: String,
    pub granted_by: i64,
    pub granter_name: Option<String>,
    pub note: Option<String>,
    pub expires_at: Option<NaiveDateTime>,
    pub revoked_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub active_seat_count: i64,
    pub included_seat_limit: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AddonCatalogRow {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub price: Option<String>,
    pub is_free: Option<bool>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct AddonGrantRow {
    pub id: i64,
    pub business_id: i64,
    pub business_name: Option<String>,
    pub owner_id: Option<i64>,
    pub owner_name: Option<String>,
    pub owner_email: Option<String>,
    pub addon_id: String,
    pub addon_name: String,
    pub addon_price: Option<String>,
    pub granted_by: i64,
    pub granter_name: Option<String>,
    pub note: Option<String>,
    pub expires_at: Option<NaiveDateTime>,
    pub revoked_at: Option<NaiveDateTime>,
    pub enabled_by_grant: bool,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct AddonGrantScopeRow {
    pub business_id: i64,
    pub addon_id: String,
    pub enabled_by_grant: bool,
}

#[derive(Debug, Clone, Default)]
pub struct StatsRow {
    pub total_users: i64,
    pub banned_users: i64,
    pub total_businesses: i64,
    pub active_subs: i64,
    pub trial_subs: i64,
    pub manual_grants: i64,
    pub manual_addon_grants: i64,
    pub console_admins: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ResourceTableRow {
    pub name: String,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ResourceColumnRow {
    pub name: String,
    pub data_type: String,
    pub is_nullable: bool,
    pub is_primary: bool,
    pub default: Option<String>,
    pub extra: String,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ResourceRowsResult {
    pub columns: Vec<ResourceColumnRow>,
    pub primary_key: String,
    pub rows: Vec<std::collections::BTreeMap<String, Option<String>>>,
    pub total: i64,
}

#[derive(Debug, Clone, Default)]
pub struct DeletedUser {
    pub deactivated_business_ids: Vec<i64>,
    pub member_business_ids: Vec<i64>,
    pub seat_business_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct AiCacheEventRow {
    pub occurred_at: Option<NaiveDateTime>,
    pub outcome: String,
    pub mode: String,
    pub provider: Option<String>,
    pub reason: Option<String>,
    pub cache_key_preview: Option<String>,
    pub business_id: Option<i64>,
    pub user_id: Option<i64>,
    pub prompt_chars: Option<i32>,
    pub response_chars: Option<i32>,
    pub provider_tokens: Option<i32>,
    pub estimated_savings_tokens: Option<i32>,
    pub latency_ms: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AiCacheTotals {
    pub lookups: i64,
    pub hits: i64,
    pub misses: i64,
    pub skips: i64,
    pub writes: i64,
    pub errors: i64,
    pub provider_tokens: i64,
    pub tokens_saved: i64,
    pub response_bytes: i64,
    pub total_latency_ms: i64,
    pub latency_samples: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AiCacheBreakdown {
    pub key: String,
    pub count: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AiCachePolicyStatus {
    pub mode: String,
    pub enabled: bool,
    pub reason: String,
    pub ttl_seconds: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AiCacheEvent {
    pub at: String,
    pub outcome: String,
    pub mode: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub provider: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cache_key_preview: String,
    #[serde(skip_serializing_if = "__onk_is_zero_i64")]
    pub business_id: i64,
    #[serde(skip_serializing_if = "__onk_is_zero_i64")]
    pub user_id: i64,
    #[serde(skip_serializing_if = "__onk_is_zero_i32")]
    pub prompt_chars: i32,
    #[serde(skip_serializing_if = "__onk_is_zero_i32")]
    pub response_chars: i32,
    #[serde(skip_serializing_if = "__onk_is_zero_i32")]
    pub provider_tokens: i32,
    #[serde(skip_serializing_if = "__onk_is_zero_i32")]
    pub estimated_savings_tokens: i32,
    #[serde(skip_serializing_if = "__onk_is_zero_i64")]
    pub latency_ms: i64,
}

#[allow(dead_code)]
fn __onk_is_zero_i32(value: &i32) -> bool {
    *value == 0
}

#[allow(dead_code)]
fn __onk_is_zero_i64(value: &i64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AiCacheAnalyticsSnapshot {
    pub generated_at: String,
    pub window_started_at: String,
    pub cache_version: String,
    pub exact_cache_enabled: bool,
    pub analytics_source: String,
    pub analytics_durable: bool,
    pub hit_rate: f64,
    pub average_latency_ms: i64,
    pub totals: AiCacheTotals,
    pub outcomes: Vec<AiCacheBreakdown>,
    pub modes: Vec<AiCacheBreakdown>,
    pub policies: Vec<AiCachePolicyStatus>,
    pub recent: Vec<AiCacheEvent>,
}
