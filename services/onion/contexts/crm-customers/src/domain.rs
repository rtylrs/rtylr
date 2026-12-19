use crate::customer::ListCustomersRequest;
use crate::loyalty::LoyaltyConfig;
use chrono::{DateTime, Datelike, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
#[derive(serde::Serialize)]
pub struct Member {
    pub id: i64,
    pub name: String,
    pub initials: String,
    pub points: i64,
    pub tier: String,
    pub visits: i64,
    pub joined_at: String,
    pub last_active: String,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Reward {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub category: String,
    pub points_cost: i64,
    pub stock: Option<i64>,
    pub icon: String,
    pub active: Option<bool>,
}
#[derive(Debug)]
pub enum TierError {
    Missing,
    InUse,
    Storage,
}
impl From<sqlx::Error> for TierError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
#[derive(Debug)]
pub enum PointsError {
    Missing,
    Insufficient,
    Capacity,
    Storage,
}
impl From<sqlx::Error> for PointsError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
#[derive(Default, serde::Deserialize)]
#[serde(default)]
pub struct Points {
    pub customer_id: i64,
    pub points: i64,
    pub description: String,
    pub reference_id: Option<i64>,
    pub reference_type: String,
}
pub fn defaults() -> LoyaltyConfig {
    LoyaltyConfig {
        points_per_currency_unit: 1.,
        currency_per_point: 0.01,
        silver_min: 500,
        gold_min: 1500,
        platinum_min: 5000,
        silver_discount_pct: 5.,
        gold_discount_pct: 10.,
        platinum_discount_pct: 15.,
        points_expiry_days: 365,
        updated_at: "0001-01-01T00:00:00Z".into(),
        ..Default::default()
    }
}
pub fn tier(cfg: &LoyaltyConfig, balance: i64) -> &'static str {
    let default = defaults();
    for (name, threshold, fallback) in [
        ("platinum", cfg.platinum_min, default.platinum_min),
        ("gold", cfg.gold_min, default.gold_min),
        ("silver", cfg.silver_min, default.silver_min),
    ] {
        if balance >= if threshold == 0 { fallback } else { threshold } {
            return name;
        }
    }
    "bronze"
}
pub type Cursor = (NaiveDateTime, i64);
pub fn cursor(raw: &str) -> Option<Cursor> {
    let (nanos, id) = raw.split_once(':')?;
    let id = id.parse().ok()?;
    let at = DateTime::from_timestamp_nanos(nanos.parse().ok()?).naive_utc();
    (id > 0).then_some((at, id))
}
#[derive(serde::Serialize)]
pub struct Entry {
    pub id: i64,
    pub customer_id: i64,
    pub r#type: String,
    pub description: String,
    pub metadata: serde_json::Value,
    pub created_at: String,
}
#[derive(serde::Serialize)]
pub struct Timeline {
    pub entries: Vec<Entry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}
#[derive(Default, serde::Deserialize)]
#[serde(default)]
pub struct Edit {
    pub id: i64,
    pub first_name: String,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub date_of_birth: Option<String>,
    pub gender: Option<String>,
    pub address: Option<String>,
    pub city: Option<String>,
    pub country: Option<String>,
    pub notes: Option<String>,
    pub loyalty_tier: Option<String>,
    pub is_active: Option<bool>,
    pub tags: Option<Vec<String>>,
    pub consent: Option<std::collections::HashMap<String, bool>>,
}
pub fn valid_date(raw: &str) -> bool {
    raw.is_empty()
        || chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").is_ok_and(|v| v.to_string() == raw)
}
impl Edit {
    pub fn apply(self, c: &mut crate::customer::Customer) {
        c.first_name = self.first_name;
        for (dst, src) in [
            (&mut c.last_name, self.last_name),
            (&mut c.email, self.email),
            (&mut c.phone, self.phone),
            (&mut c.gender, self.gender),
            (&mut c.address, self.address),
            (&mut c.city, self.city),
            (&mut c.country, self.country),
            (&mut c.notes, self.notes),
            (&mut c.loyalty_tier, self.loyalty_tier),
        ] {
            if let Some(v) = src {
                *dst = v
            }
        }
        if let Some(date) = self.date_of_birth.filter(|s| !s.is_empty()) {
            c.date_of_birth = Some(date)
        }
        if let Some(active) = self.is_active {
            c.is_active = active
        }
        if let Some(tags) = self.tags {
            c.tags = tags
        }
        if let Some(consent) = self.consent {
            c.consent = consent
        }
    }
}
pub fn page(f: &mut ListCustomersRequest) -> i64 {
    if !(1..=100).contains(&f.page_size) {
        f.page_size = 20
    }
    f.page = f.page.clamp(1, i64::from(i32::MAX) / f.page_size + 1);
    (f.page - 1) * f.page_size
}
pub fn month(now: DateTime<Utc>, zone: &str) -> (NaiveDateTime, NaiveDateTime) {
    let tz = zone.trim().parse::<Tz>().unwrap_or(chrono_tz::UTC);
    let local = now.with_timezone(&tz);
    let start = |year, month| {
        let midnight = chrono::NaiveDate::from_ymd_opt(year, month, 1)
            .unwrap()
            .and_time(chrono::NaiveTime::MIN);
        for minutes in 0..=1440 {
            if let Some(v) = tz
                .from_local_datetime(&(midnight + chrono::Duration::minutes(minutes)))
                .earliest()
            {
                return v.naive_utc();
            }
        }
        midnight
    };
    (
        start(local.year(), local.month()),
        start(
            local.year() + i32::from(local.month() == 12),
            local.month() % 12 + 1,
        ),
    )
}
