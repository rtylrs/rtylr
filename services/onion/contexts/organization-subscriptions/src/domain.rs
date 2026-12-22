use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveDateTime, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubscriptionError {
    PlanNotFound,
    RegionPriceNotFound,
    SubscriptionNotFound,
    Other(String),
}

impl fmt::Display for SubscriptionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlanNotFound => formatter.write_str("plan not found"),
            Self::RegionPriceNotFound => formatter.write_str("no chargeable regional price"),
            Self::SubscriptionNotFound => formatter.write_str("subscription not found"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for SubscriptionError {}

impl From<String> for SubscriptionError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

pub const FREE_INCLUDED_SEAT_LIMIT: i64 = 10;
pub const DEFAULT_CURRENCY: &str = "USD";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub apps: Vec<String>,
    pub price_per_seat_cents: i64,
    pub annual_price_per_seat_cents: i64,
    pub trial_days: i64,
    pub paddle_price_id: String,
    pub tagline: String,
    pub max_seats: Option<i64>,
    pub max_locations: Option<i64>,
    pub ai_credits_per_month: i64,
    pub features: Vec<String>,
    pub tier_order: i64,
    pub is_solo: bool,
    pub is_featured: bool,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub currency: String,
    pub region: String,
}

impl Plan {
    pub fn with_region_price(mut self, price: &RegionPrice) -> Self {
        self.price_per_seat_cents = price.price_per_seat_cents;
        self.annual_price_per_seat_cents = price.annual_price_per_seat_cents;
        if !price.paddle_price_id.is_empty() {
            self.paddle_price_id = price.paddle_price_id.clone();
        }
        self.currency = price.currency.clone();
        self.region = price.region.clone();
        self
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RegionPrice {
    pub plan_id: i64,
    pub region: String,
    pub currency: String,
    pub price_per_seat_cents: i64,
    pub annual_price_per_seat_cents: i64,
    pub paddle_price_id: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Subscription {
    pub id: i64,
    pub business_id: i64,
    pub plan_id: i64,
    pub plan_name: String,
    pub plan_slug: String,
    pub ai_credits_per_month: i64,
    pub apps: Vec<String>,
    pub price_per_seat_cents: i64,
    pub status: String,
    pub is_granted: bool,
    pub seat_count: i64,
    pub included_seat_limit: i64,
    pub included_seat_count: i64,
    pub billable_seat_count: i64,
    pub grant_expires_at: Option<NaiveDateTime>,
    pub trial_ends_at: Option<NaiveDateTime>,
    pub next_billing_date: Option<NaiveDate>,
    pub current_period_ends_at: Option<NaiveDateTime>,
    pub paddle_subscription_id: String,
    pub paddle_customer_id: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeatPeriod {
    pub id: i64,
    pub subscription_id: i64,
    pub business_id: i64,
    pub seat_count: i64,
    pub price_per_seat_cents: i64,
    pub period_start: NaiveDate,
    pub period_end: Option<NaiveDate>,
    pub billing_month: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BillingLineItem {
    pub period_start: NaiveDateTime,
    pub period_end: Option<NaiveDateTime>,
    pub seat_count: i64,
    pub included_seat_limit: i64,
    pub included_seat_count: i64,
    pub billable_seat_count: i64,
    pub included_cents: i64,
    pub price_per_seat_cents: i64,
    pub amount_cents: i64,
    pub r#type: String,
    pub description: String,
    pub is_granted: bool,
    pub grant_expires_at: Option<NaiveDateTime>,
    pub addon_id: String,
    pub quantity: i64,
    pub unit_price_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AddonBillingPeriod {
    pub addon_id: String,
    pub name: String,
    pub price_cents: i64,
    pub period_start: NaiveDateTime,
    pub period_end: Option<NaiveDateTime>,
    pub billing_month: NaiveDate,
    pub is_granted: bool,
    pub grant_expires_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BillingDetail {
    pub billing_month: NaiveDate,
    pub next_billing_date: Option<NaiveDate>,
    pub line_items: Vec<BillingLineItem>,
    pub total_cents: i64,
    pub plan_name: String,
    pub price_per_seat_cents: i64,
    pub current_seat_count: i64,
    pub included_seat_limit: i64,
    pub included_seat_count: i64,
    pub billable_seat_count: i64,
    pub seat_discount_cents: i64,
    pub status: String,
    pub is_granted: bool,
    pub grant_expires_at: Option<NaiveDateTime>,
    pub trial_ends_at: Option<NaiveDateTime>,
    pub paddle_subscription_id: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BillingHistoryMonth {
    pub month: NaiveDate,
    pub total_cents: i64,
    pub line_items: Vec<BillingLineItem>,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeatPeriodClose {
    pub id: i64,
    pub end: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatLedgerPlan {
    pub close_no_day: Vec<SeatPeriodClose>,
    pub close_active: bool,
    pub close_running: NaiveDate,
    pub open_new: bool,
    pub new_start: NaiveDate,
    pub new_billing_month: NaiveDate,
    pub running_id: i64,
}

pub fn utc_day(value: DateTime<Utc>) -> NaiveDate {
    value.date_naive()
}

pub fn first_of_utc_month(value: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(value.year(), value.month(), 1).unwrap_or(value)
}

pub fn first_of_next_utc_month(value: NaiveDate) -> NaiveDate {
    let first = first_of_utc_month(value);
    let (year, month) = if first.month() == 12 {
        (first.year() + 1, 1)
    } else {
        (first.year(), first.month() + 1)
    };
    NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(first)
}

pub fn last_of_utc_month(value: NaiveDate) -> NaiveDate {
    let next = first_of_next_utc_month(value);
    next.checked_sub_days(Days::new(1)).unwrap_or(next)
}

pub fn days_in_utc_month(value: NaiveDate) -> i64 {
    let first = first_of_utc_month(value);
    let next = first_of_next_utc_month(first);
    (next - first).num_days()
}

fn previous_day(value: NaiveDate) -> NaiveDate {
    value.checked_sub_days(Days::new(1)).unwrap_or(value)
}

pub fn plan_seat_ledger(
    open: &[SeatPeriod],
    today: NaiveDate,
    seat_count: i64,
    price_per_seat_cents: i64,
) -> SeatLedgerPlan {
    let month = first_of_utc_month(today);
    let mut plan = SeatLedgerPlan {
        close_no_day: Vec::new(),
        close_active: false,
        close_running: today,
        open_new: false,
        new_start: today,
        new_billing_month: month,
        running_id: 0,
    };
    if open.is_empty() {
        plan.open_new = true;
        return plan;
    }

    let mut keep = &open[0];
    for period in &open[1..] {
        if period.period_start < keep.period_start {
            keep = period;
        }
    }
    plan.running_id = keep.id;

    for period in open {
        if period.id == keep.id {
            continue;
        }
        plan.close_no_day.push(SeatPeriodClose {
            id: period.id,
            end: previous_day(period.period_start),
        });
    }

    let stale = keep.billing_month != month
        || keep.seat_count != seat_count
        || keep.price_per_seat_cents != price_per_seat_cents
        || keep.period_start > today;
    if !stale {
        return plan;
    }

    let mut close_at = previous_day(today);
    let month_end = last_of_utc_month(keep.billing_month);
    if month_end < close_at {
        close_at = month_end;
    }
    plan.close_active = true;
    plan.close_running = close_at;
    plan.open_new = true;
    plan
}

#[async_trait]
pub trait SubscriptionRepository: Send + Sync {
    async fn list_plans(&self) -> Result<Vec<Plan>, SubscriptionError>;
    async fn list_region_prices(&self, region: &str)
        -> Result<Vec<RegionPrice>, SubscriptionError>;
    async fn get_region_price(
        &self,
        plan_id: i64,
        region: &str,
    ) -> Result<RegionPrice, SubscriptionError>;
    async fn get_plan_by_slug(&self, slug: &str) -> Result<Plan, SubscriptionError>;
    async fn get_plan_by_id(&self, id: i64) -> Result<Plan, SubscriptionError>;
    async fn get_subscription(&self, business_id: i64) -> Result<Subscription, SubscriptionError>;
    async fn upsert_subscription(
        &self,
        business_id: i64,
        plan_id: i64,
        trial_days: i64,
        seat_count: i64,
    ) -> Result<(), SubscriptionError>;
    async fn get_business_apps(&self, business_id: i64) -> Result<Vec<String>, SubscriptionError>;
    async fn expire_trial_subscriptions(&self) -> Result<(), SubscriptionError>;
    async fn count_active_seats(&self, business_id: i64) -> Result<i64, SubscriptionError>;
    async fn get_periods_for_month(
        &self,
        business_id: i64,
        month: NaiveDate,
    ) -> Result<Vec<SeatPeriod>, SubscriptionError>;
    /// Periods for each given month, which must be the first day of the month.
    async fn get_addon_periods(
        &self,
        business_id: i64,
        months: &[NaiveDate],
    ) -> Result<Vec<AddonBillingPeriod>, SubscriptionError>;
    async fn reconcile_seat_billing(
        &self,
        business_id: i64,
        default_plan_id: i64,
        default_trial_days: i64,
        seat_count: i64,
        as_of: NaiveDateTime,
    ) -> Result<(), SubscriptionError>;
    async fn list_business_ids_for_reconciliation(
        &self,
        after_business_id: i64,
        limit: i64,
    ) -> Result<Vec<i64>, SubscriptionError>;
    async fn get_billing_history(
        &self,
        business_id: i64,
        limit: i64,
    ) -> Result<Vec<BillingHistoryMonth>, SubscriptionError>;
}
