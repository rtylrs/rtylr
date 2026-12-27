use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::{Extension, Router};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::EffectiveAccess;
use serde_json::{json, Value};
use sqlx::MySqlPool;
use tower::ServiceExt;

use crate::api::router;
use crate::application::{
    apply_grant_to_seat_line_item, compute_addon_line_item, compute_line_item,
    compute_line_item_with_allowance, normalize_region, split_seats, SubscriptionService,
};
use crate::domain::{
    days_in_utc_month, first_of_next_utc_month, first_of_utc_month, last_of_utc_month,
    plan_seat_ledger, utc_day, AddonBillingPeriod, BillingHistoryMonth, BillingLineItem, Plan,
    RegionPrice, SeatPeriod, Subscription, SubscriptionError, SubscriptionRepository,
};
use crate::infrastructure::SqlxSubscriptionRepository;

#[derive(Clone, Default)]
struct MockState {
    plans: Vec<Plan>,
    plan_by_slug: HashMap<String, Plan>,
    plan_by_id: HashMap<i64, Plan>,
    region_prices: Vec<RegionPrice>,
    last_region: Option<String>,
    region_prices_error: Option<SubscriptionError>,
    list_plans_error: Option<SubscriptionError>,
    subscription: Option<Subscription>,
    subscription_error: Option<SubscriptionError>,
    plan_lookup_error: Option<SubscriptionError>,
    active_seats: i64,
    periods: Vec<SeatPeriod>,
    addon_periods: Vec<AddonBillingPeriod>,
    history: Vec<BillingHistoryMonth>,
    history_error: Option<SubscriptionError>,
    business_ids: Vec<i64>,
    upserted: Vec<(i64, i64, i64, i64)>,
    reconciled: Vec<(i64, i64, i64, i64, NaiveDateTime)>,
    reconcile_error_business: Option<i64>,
    get_subscription_calls: i64,
    business_apps: Option<Vec<String>>,
    business_apps_error: Option<SubscriptionError>,
}

struct MockRepo {
    state: Mutex<MockState>,
}

impl MockRepo {
    fn new(state: MockState) -> Self {
        Self {
            state: Mutex::new(state),
        }
    }

    fn lock(&self) -> MutexGuard<'_, MockState> {
        self.state.lock().unwrap()
    }
}

#[async_trait]
impl SubscriptionRepository for MockRepo {
    async fn list_plans(&self) -> Result<Vec<Plan>, SubscriptionError> {
        let state = self.lock();
        if let Some(error) = state.list_plans_error.clone() {
            return Err(error);
        }
        Ok(state.plans.clone())
    }

    async fn list_region_prices(
        &self,
        region: &str,
    ) -> Result<Vec<RegionPrice>, SubscriptionError> {
        let mut state = self.lock();
        state.last_region = Some(region.to_string());
        if let Some(error) = state.region_prices_error.clone() {
            return Err(error);
        }
        Ok(state.region_prices.clone())
    }

    async fn get_region_price(
        &self,
        plan_id: i64,
        region: &str,
    ) -> Result<RegionPrice, SubscriptionError> {
        let state = self.lock();
        state
            .region_prices
            .iter()
            .find(|price| price.plan_id == plan_id && price.region == region)
            .cloned()
            .ok_or(SubscriptionError::RegionPriceNotFound)
    }

    async fn get_plan_by_slug(&self, slug: &str) -> Result<Plan, SubscriptionError> {
        let state = self.lock();
        if let Some(error) = state.plan_lookup_error.clone() {
            return Err(error);
        }
        state
            .plan_by_slug
            .get(slug)
            .cloned()
            .ok_or(SubscriptionError::PlanNotFound)
    }

    async fn get_plan_by_id(&self, id: i64) -> Result<Plan, SubscriptionError> {
        let state = self.lock();
        if let Some(error) = state.plan_lookup_error.clone() {
            return Err(error);
        }
        state
            .plan_by_id
            .get(&id)
            .cloned()
            .ok_or(SubscriptionError::PlanNotFound)
    }

    async fn get_subscription(&self, business_id: i64) -> Result<Subscription, SubscriptionError> {
        let mut state = self.lock();
        state.get_subscription_calls += 1;
        if let Some(error) = state.subscription_error.clone() {
            return Err(error);
        }
        match &state.subscription {
            Some(sub) if sub.business_id == business_id => Ok(sub.clone()),
            _ => Err(SubscriptionError::SubscriptionNotFound),
        }
    }

    async fn upsert_subscription(
        &self,
        business_id: i64,
        plan_id: i64,
        trial_days: i64,
        seat_count: i64,
    ) -> Result<(), SubscriptionError> {
        self.lock()
            .upserted
            .push((business_id, plan_id, trial_days, seat_count));
        Ok(())
    }

    async fn get_business_apps(&self, business_id: i64) -> Result<Vec<String>, SubscriptionError> {
        let state = self.lock();
        if let Some(error) = state.business_apps_error.clone() {
            return Err(error);
        }
        let _ = business_id;
        match &state.business_apps {
            Some(apps) => Ok(apps.clone()),
            None => Err(SubscriptionError::SubscriptionNotFound),
        }
    }

    async fn expire_trial_subscriptions(&self) -> Result<(), SubscriptionError> {
        Ok(())
    }

    async fn count_active_seats(&self, business_id: i64) -> Result<i64, SubscriptionError> {
        let _ = business_id;
        let seats = self.lock().active_seats;
        Ok(if seats < 1 { 1 } else { seats })
    }

    async fn get_periods_for_month(
        &self,
        business_id: i64,
        month: NaiveDate,
    ) -> Result<Vec<SeatPeriod>, SubscriptionError> {
        let state = self.lock();
        let target = first_of_utc_month(month);
        Ok(state
            .periods
            .iter()
            .filter(|period| period.business_id == business_id && period.billing_month == target)
            .cloned()
            .collect())
    }

    async fn get_addon_periods(
        &self,
        business_id: i64,
        months: &[NaiveDate],
    ) -> Result<Vec<AddonBillingPeriod>, SubscriptionError> {
        let _ = business_id;
        let state = self.lock();
        Ok(state
            .addon_periods
            .iter()
            .filter(|period| months.contains(&period.billing_month))
            .cloned()
            .collect())
    }

    async fn reconcile_seat_billing(
        &self,
        business_id: i64,
        default_plan_id: i64,
        default_trial_days: i64,
        seat_count: i64,
        as_of: NaiveDateTime,
    ) -> Result<(), SubscriptionError> {
        let mut state = self.lock();
        state.reconciled.push((
            business_id,
            default_plan_id,
            default_trial_days,
            seat_count,
            as_of,
        ));
        if state.reconcile_error_business == Some(business_id) {
            return Err(SubscriptionError::Other("reconcile failed".to_string()));
        }
        Ok(())
    }

    async fn list_business_ids_for_reconciliation(
        &self,
        after_business_id: i64,
        limit: i64,
    ) -> Result<Vec<i64>, SubscriptionError> {
        let state = self.lock();
        let limit = if limit < 1 { 1 } else { limit as usize };
        let mut ids: Vec<i64> = state
            .business_ids
            .iter()
            .copied()
            .filter(|id| *id > after_business_id)
            .collect();
        ids.sort_unstable();
        ids.truncate(limit);
        Ok(ids)
    }

    async fn get_billing_history(
        &self,
        business_id: i64,
        limit: i64,
    ) -> Result<Vec<BillingHistoryMonth>, SubscriptionError> {
        let _ = business_id;
        let state = self.lock();
        if let Some(error) = state.history_error.clone() {
            return Err(error);
        }
        let mut history = state.history.clone();
        match usize::try_from(limit) {
            Ok(limit) if history.len() > limit => history.truncate(limit),
            Err(_) => history.clear(),
            _ => {}
        }
        Ok(history)
    }
}

fn base_plan() -> Plan {
    Plan {
        is_active: true,
        apps: vec!["dash".to_string()],
        currency: "USD".to_string(),
        ai_credits_per_month: 1000,
        ..Default::default()
    }
}

fn free_plan() -> Plan {
    Plan {
        id: 1,
        name: "Free".to_string(),
        slug: "free".to_string(),
        apps: vec!["dash".to_string(), "pos".to_string()],
        tier_order: 10,
        ..base_plan()
    }
}

fn pro_plan() -> Plan {
    Plan {
        id: 2,
        name: "Pro".to_string(),
        slug: "pro".to_string(),
        price_per_seat_cents: 699,
        annual_price_per_seat_cents: 499,
        trial_days: 14,
        tier_order: 20,
        is_featured: true,
        ai_credits_per_month: 10000,
        ..base_plan()
    }
}

pub(crate) fn checkout_service() -> Arc<SubscriptionService> {
    let mut state = plans_state();
    state.active_seats = 12;
    state.plans[1].whop_product_id = "prod_demo".into();
    Arc::new(SubscriptionService::new(Arc::new(MockRepo::new(state))))
}

fn plans_state() -> MockState {
    let plans = vec![free_plan(), pro_plan()];
    MockState {
        plans: plans.clone(),
        plan_by_slug: plans
            .iter()
            .map(|plan| (plan.slug.clone(), plan.clone()))
            .collect(),
        plan_by_id: plans.iter().map(|plan| (plan.id, plan.clone())).collect(),
        active_seats: 1,
        ..Default::default()
    }
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn datetime(year: i32, month: u32, day: u32) -> NaiveDateTime {
    date(year, month, day).and_hms_opt(0, 0, 0).unwrap()
}

fn open_period(
    id: i64,
    start: NaiveDate,
    billing_month: NaiveDate,
    seats: i64,
    price: i64,
) -> SeatPeriod {
    SeatPeriod {
        id,
        seat_count: seats,
        price_per_seat_cents: price,
        period_start: start,
        billing_month,
        ..Default::default()
    }
}

pub(crate) fn owner(business_id: i64) -> AuthUser {
    AuthUser {
        user_id: 1,
        business_id,
        effective_access: Some(EffectiveAccess {
            is_owner: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(crate) fn billing_viewer(business_id: i64) -> AuthUser {
    AuthUser {
        user_id: 3,
        business_id,
        effective_access: Some(EffectiveAccess {
            dash_permissions: vec!["hub:billing:view".to_string()],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn plain_member(business_id: i64) -> AuthUser {
    AuthUser {
        user_id: 4,
        business_id,
        effective_access: Some(EffectiveAccess {
            dash_permissions: vec!["hub:team:view".to_string()],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn console_admin(business_id: i64) -> AuthUser {
    AuthUser {
        user_id: 1,
        business_id,
        is_console_admin: true,
        ..Default::default()
    }
}

fn test_app(state: MockState, user: Option<AuthUser>) -> (Router, Arc<MockRepo>) {
    let repo = Arc::new(MockRepo::new(state));
    let service = Arc::new(SubscriptionService::new(repo.clone()));
    let app = router(service);
    let app = match user {
        Some(user) => app.layer(Extension(user)),
        None => app,
    };
    (app, repo)
}

async fn get_json(app: &Router, path: &str) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn post_json(app: &Router, path: &str, body: &str) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::post(path)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[test]
fn normalize_region_accepts_two_ascii_letters() {
    assert_eq!(normalize_region(" ca "), "CA");
    assert_eq!(normalize_region("us"), "US");
    for value in ["", "CAN", "1A", "C", "ca;--", "é"] {
        assert_eq!(normalize_region(value), "");
    }
}

#[test]
fn billing_line_item_full_month_and_seat_split() {
    let billing = date(2026, 4, 1);
    let end =
        datetime(2026, 4, 30) + Duration::hours(23) + Duration::minutes(59) + Duration::seconds(59);
    let item = compute_line_item(12, 1000, datetime(2026, 4, 1), Some(end), billing);
    assert_eq!(item.amount_cents, 2000);
    assert_eq!(item.seat_count, 12);
    assert_eq!(item.included_seat_count, 10);
    assert_eq!(item.billable_seat_count, 2);
    assert_eq!(item.r#type, "seat");
    assert_eq!(item.description, "Seat usage");
}

#[test]
fn billing_line_item_partial_month_prorates() {
    let billing = date(2026, 4, 1);
    let item = compute_line_item(
        12,
        3000,
        datetime(2026, 4, 16),
        Some(datetime(2026, 4, 30)),
        billing,
    );
    assert_eq!(item.amount_cents, 3000);
}

#[test]
fn billing_line_item_inverted_period_bills_nothing() {
    let billing = date(2026, 4, 1);
    let item = compute_line_item(
        12,
        3000,
        datetime(2026, 4, 20),
        Some(datetime(2026, 4, 5)),
        billing,
    );
    assert_eq!(item.amount_cents, 0);
    assert_eq!(item.included_cents, 0);
}

#[test]
fn billing_line_item_single_day_bills_one_day() {
    let billing = date(2026, 4, 1);
    let day = datetime(2026, 4, 20);
    let item = compute_line_item(12, 3000, day, Some(day), billing);
    assert_eq!(item.amount_cents, 200);
}

#[test]
fn billing_line_item_open_ended_uses_now() {
    let today = utc_day(Utc::now());
    let billing = first_of_utc_month(today);
    let item = compute_line_item(11, 1000, datetime_from_date(billing), None, billing);
    assert!(item.period_end.is_none());
    assert!(item.amount_cents > 0);
}

#[test]
fn billing_line_item_without_free_allowance_charges_all_seats() {
    let billing = date(2026, 3, 1);
    let item = compute_line_item_with_allowance(
        1,
        500,
        datetime(2026, 3, 1),
        Some(datetime(2026, 3, 31)),
        billing,
        0,
    );
    assert_eq!(item.amount_cents, 500);
}

#[test]
fn addon_line_item_full_month_and_grant() {
    let billing = date(2026, 4, 1);
    let end = datetime(2026, 4, 30);
    let period = AddonBillingPeriod {
        addon_id: "email_marketing".to_string(),
        name: "Email Marketing".to_string(),
        price_cents: 1500,
        period_start: datetime(2026, 4, 1),
        period_end: Some(end),
        billing_month: billing,
        is_granted: false,
        grant_expires_at: None,
    };
    let item = compute_addon_line_item(&period);
    assert_eq!(item.r#type, "addon");
    assert_eq!(item.addon_id, "email_marketing");
    assert_eq!(item.description, "Email Marketing");
    assert_eq!(item.amount_cents, 1500);
    assert_eq!(item.seat_count, 0);
    assert_eq!(item.price_per_seat_cents, 0);

    let granted = compute_addon_line_item(&AddonBillingPeriod {
        is_granted: true,
        ..period
    });
    assert_eq!(granted.amount_cents, 0);
    assert_eq!(granted.included_cents, 1500);
    assert!(granted.is_granted);
}

#[test]
fn grant_applies_to_seat_line_and_expands_included_limit() {
    let billing = date(2026, 4, 1);
    let item = compute_line_item(
        12,
        1000,
        datetime(2026, 4, 1),
        Some(datetime(2026, 4, 30)),
        billing,
    );
    let granted = apply_grant_to_seat_line_item(item);
    assert_eq!(granted.amount_cents, 0);
    assert_eq!(granted.billable_seat_count, 0);
    assert_eq!(granted.included_seat_count, 12);
    assert_eq!(granted.included_seat_limit, 12);
    assert_eq!(granted.included_cents, 12000);
    assert_eq!(granted.description, "Granted plan access");
}

#[test]
fn split_seats_clamps_negative_values() {
    assert_eq!(split_seats(12, 10), (10, 2));
    assert_eq!(split_seats(-4, 10), (0, 0));
    assert_eq!(split_seats(5, -1), (0, 5));
}

#[test]
fn calendar_month_lengths_and_leap_february() {
    assert_eq!(days_in_utc_month(date(2028, 2, 1)), 29);
    assert_eq!(days_in_utc_month(date(2026, 2, 1)), 28);
    assert_eq!(days_in_utc_month(date(2026, 4, 1)), 30);
    assert_eq!(last_of_utc_month(date(2028, 2, 10)), date(2028, 2, 29));
    assert_eq!(first_of_next_utc_month(date(2026, 12, 5)), date(2027, 1, 1));
}

#[test]
fn ledger_no_open_period_opens_one() {
    let today = date(2026, 4, 10);
    let plan = plan_seat_ledger(&[], today, 12, 1000);
    assert!(plan.open_new);
    assert_eq!(plan.new_start, date(2026, 4, 10));
    assert_eq!(plan.new_billing_month, date(2026, 4, 1));
    assert!(!plan.close_active);
    assert!(plan.close_no_day.is_empty());
}

#[test]
fn ledger_month_rollover_opens_new_period() {
    let open = vec![open_period(1, date(2026, 4, 1), date(2026, 4, 1), 12, 1000)];
    let plan = plan_seat_ledger(&open, date(2026, 5, 1), 12, 1000);
    assert!(plan.open_new);
    assert_eq!(plan.new_billing_month, date(2026, 5, 1));
    assert_eq!(plan.new_start, date(2026, 5, 1));
    assert!(plan.close_active);
    assert_eq!(plan.close_running, date(2026, 4, 30));
}

#[test]
fn ledger_seat_changes_split_mid_month() {
    let open = vec![open_period(1, date(2026, 4, 1), date(2026, 4, 1), 3, 1000)];
    let added = plan_seat_ledger(&open, date(2026, 4, 16), 20, 1000);
    assert!(added.close_active);
    assert_eq!(added.close_running, date(2026, 4, 15));
    assert!(added.open_new);
    assert_eq!(added.new_start, date(2026, 4, 16));
    assert_eq!(added.new_billing_month, date(2026, 4, 1));

    let removed = plan_seat_ledger(&open, date(2026, 4, 16), 2, 1000);
    assert!(removed.close_active);
    assert_eq!(removed.close_running, date(2026, 4, 15));
    assert!(removed.open_new);
    assert_eq!(removed.new_start, date(2026, 4, 16));
}

#[test]
fn ledger_price_change_splits_period() {
    let open = vec![open_period(1, date(2026, 4, 1), date(2026, 4, 1), 12, 699)];
    let plan = plan_seat_ledger(&open, date(2026, 4, 20), 12, 499);
    assert!(plan.open_new);
    assert_eq!(plan.close_running, date(2026, 4, 19));
}

#[test]
fn ledger_unchanged_is_no_op() {
    let open = vec![open_period(1, date(2026, 4, 1), date(2026, 4, 1), 12, 1000)];
    let plan = plan_seat_ledger(&open, date(2026, 4, 20), 12, 1000);
    assert!(!plan.open_new);
    assert!(!plan.close_active);
    assert!(plan.close_no_day.is_empty());
    assert_eq!(plan.running_id, 1);
}

#[test]
fn ledger_collapses_duplicate_open_periods() {
    let open = vec![
        open_period(1, date(2026, 4, 1), date(2026, 4, 1), 12, 1000),
        open_period(2, date(2026, 4, 1), date(2026, 4, 1), 12, 1000),
    ];
    let plan = plan_seat_ledger(&open, date(2026, 4, 20), 12, 1000);
    assert_eq!(plan.running_id, 1);
    assert_eq!(plan.close_no_day.len(), 1);
    assert_eq!(plan.close_no_day[0].id, 2);
    assert_eq!(plan.close_no_day[0].end, date(2026, 3, 31));
    assert!(!plan.open_new);
}

#[test]
fn ledger_repeated_reconcile_covers_each_april_day_once() {
    let mut periods: Vec<SeatPeriod> = Vec::new();
    for day_of_month in 1..=30 {
        let today = date(2026, 4, day_of_month);
        let open: Vec<SeatPeriod> = periods
            .iter()
            .filter(|period| period.period_end.is_none())
            .cloned()
            .collect();
        let plan = plan_seat_ledger(&open, today, 12, 1000);
        for close in &plan.close_no_day {
            for period in &mut periods {
                if period.id == close.id {
                    period.period_end = Some(close.end);
                }
            }
        }
        if plan.close_active {
            for period in &mut periods {
                if period.id == plan.running_id {
                    period.period_end = Some(plan.close_running);
                }
            }
        }
        if plan.open_new {
            periods.push(SeatPeriod {
                id: periods.len() as i64 + 1,
                seat_count: 12,
                price_per_seat_cents: 1000,
                period_start: plan.new_start,
                billing_month: plan.new_billing_month,
                ..Default::default()
            });
        }
    }
    assert_eq!(periods.len(), 1);
    let period = &periods[0];
    assert_eq!(period.period_start, date(2026, 4, 1));
    let end = period.period_end.unwrap_or(date(2026, 4, 30));
    assert_eq!((end - period.period_start).num_days() + 1, 30);
}

#[test]
fn ledger_leap_february_closes_on_29th() {
    let open = vec![open_period(1, date(2028, 2, 1), date(2028, 2, 1), 12, 1000)];
    let plan = plan_seat_ledger(&open, date(2028, 3, 1), 12, 1000);
    assert_eq!(plan.close_running, date(2028, 2, 29));
}

#[test]
fn ledger_non_utc_time_normalises_to_utc_day() {
    let tokyo = chrono::DateTime::parse_from_rfc3339("2026-05-01T08:00:00+09:00").unwrap();
    let today = utc_day(tokyo.with_timezone(&Utc));
    assert_eq!(today, date(2026, 4, 30));
    let open = vec![open_period(1, date(2026, 4, 1), date(2026, 4, 1), 12, 1000)];
    let plan = plan_seat_ledger(&open, today, 12, 1000);
    assert_eq!(plan.new_start, date(2026, 4, 30));
    assert_eq!(plan.new_billing_month, date(2026, 4, 1));
}

fn datetime_from_date(value: NaiveDate) -> NaiveDateTime {
    value.and_hms_opt(0, 0, 0).unwrap()
}

#[tokio::test]
async fn list_plans_for_region_overlays_prices_and_skips_invalid_regions() {
    let mut state = plans_state();
    state.region_prices = vec![RegionPrice {
        plan_id: 2,
        region: "CA".to_string(),
        currency: "CAD".to_string(),
        price_per_seat_cents: 899,
        annual_price_per_seat_cents: 649,
        whop_product_id: "pri_cad".to_string(),
    }];
    let repo = Arc::new(MockRepo::new(state));
    let service = SubscriptionService::new(repo.clone());
    let plans = service.list_plans_for_region(" ca ").await.unwrap();
    assert_eq!(repo.lock().last_region.as_deref(), Some("CA"));
    assert_eq!(plans[0].slug, "free");
    assert_eq!(plans[0].currency, "USD");
    assert_eq!(plans[0].region, "");
    assert_eq!(plans[1].currency, "CAD");
    assert_eq!(plans[1].region, "CA");
    assert_eq!(plans[1].price_per_seat_cents, 899);
    assert_eq!(plans[1].annual_price_per_seat_cents, 649);
    assert_eq!(plans[1].whop_product_id, "pri_cad");

    let mut invalid_state = plans_state();
    invalid_state.region_prices_error =
        Some(SubscriptionError::Other("must not be called".to_string()));
    let invalid_repo = Arc::new(MockRepo::new(invalid_state));
    let invalid_service = SubscriptionService::new(invalid_repo.clone());
    let plans = invalid_service.list_plans_for_region("CAN").await.unwrap();
    assert_eq!(plans[1].price_per_seat_cents, 699);
    assert_eq!(invalid_repo.lock().last_region, None);
}

#[tokio::test]
async fn default_subscription_projects_free_plan_without_writes() {
    let mut state = plans_state();
    state.active_seats = 4;
    let repo = Arc::new(MockRepo::new(state));
    let service = SubscriptionService::new(repo.clone());
    let sub = service.get_my_subscription(98765).await.unwrap();
    assert_eq!(sub.plan_slug, "free");
    assert_eq!(sub.status, "active");
    assert_eq!(sub.seat_count, 4);
    assert_eq!(sub.included_seat_limit, 10);
    assert_eq!(sub.included_seat_count, 4);
    assert_eq!(sub.billable_seat_count, 0);
    let state = repo.lock();
    assert!(state.upserted.is_empty());
    assert!(state.reconciled.is_empty());
}

#[tokio::test]
async fn subscription_seat_allowance_honors_grants() {
    let mut state = plans_state();
    let mut sub = Subscription {
        id: 7,
        business_id: 10,
        plan_id: 2,
        plan_name: "Pro".to_string(),
        plan_slug: "pro".to_string(),
        apps: vec!["dash".to_string()],
        price_per_seat_cents: 1000,
        status: "active".to_string(),
        seat_count: 12,
        ..Default::default()
    };
    state.subscription = Some(sub.clone());
    let repo = Arc::new(MockRepo::new(state));
    let service = SubscriptionService::new(repo.clone());
    let got = service.get_my_subscription(10).await.unwrap();
    assert_eq!(got.included_seat_limit, 10);
    assert_eq!(got.included_seat_count, 10);
    assert_eq!(got.billable_seat_count, 2);

    sub.is_granted = true;
    sub.grant_expires_at = Some(datetime(2026, 6, 1));
    repo.lock().subscription = Some(sub);
    let got = service.get_my_subscription(10).await.unwrap();
    assert_eq!(got.included_seat_limit, 12);
    assert_eq!(got.included_seat_count, 12);
    assert_eq!(got.billable_seat_count, 0);
    assert_eq!(got.grant_expires_at, Some(datetime(2026, 6, 1)));
}

#[tokio::test]
async fn business_apps_fall_back_to_default_plan() {
    let mut state = plans_state();
    state.business_apps = None;
    let repo = Arc::new(MockRepo::new(state));
    let service = SubscriptionService::new(repo.clone());
    assert_eq!(
        service.get_business_apps(1).await.unwrap(),
        vec!["dash".to_string(), "pos".to_string()]
    );
    repo.lock().business_apps = Some(vec!["erp".to_string()]);
    assert_eq!(
        service.get_business_apps(1).await.unwrap(),
        vec!["erp".to_string()]
    );
}

#[tokio::test]
async fn billing_detail_and_history_apply_seat_and_addon_rules() {
    let month = first_of_utc_month(utc_day(Utc::now()));
    let last_day = last_of_utc_month(month);
    let mut state = plans_state();
    state.subscription = Some(Subscription {
        id: 5,
        business_id: 10,
        plan_id: 2,
        plan_name: "Pro".to_string(),
        plan_slug: "pro".to_string(),
        price_per_seat_cents: 1000,
        status: "active".to_string(),
        seat_count: 12,
        next_billing_date: Some(date(2026, 4, 1)),
        ..Default::default()
    });
    state.periods = vec![SeatPeriod {
        id: 1,
        subscription_id: 5,
        business_id: 10,
        seat_count: 12,
        price_per_seat_cents: 1000,
        period_start: month,
        period_end: Some(last_day),
        billing_month: month,
    }];
    state.addon_periods = vec![AddonBillingPeriod {
        addon_id: "custom_domain".to_string(),
        name: "Custom Domain".to_string(),
        price_cents: 900,
        period_start: datetime_from_date(month),
        period_end: Some(datetime_from_date(last_day)),
        billing_month: month,
        is_granted: false,
        grant_expires_at: None,
    }];
    let repo = Arc::new(MockRepo::new(state));
    let service = SubscriptionService::new(repo.clone());
    let detail = service.get_billing_detail(10).await.unwrap();
    assert_eq!(detail.total_cents, 2900);
    assert_eq!(detail.seat_discount_cents, 10000);
    assert_eq!(detail.line_items.len(), 2);
    assert_eq!(detail.line_items[0].r#type, "seat");
    assert_eq!(detail.line_items[0].amount_cents, 2000);
    assert_eq!(detail.line_items[1].r#type, "addon");
    assert_eq!(detail.line_items[1].amount_cents, 900);

    repo.lock().subscription.as_mut().unwrap().is_granted = true;
    let granted = service.get_billing_detail(10).await.unwrap();
    assert_eq!(granted.total_cents, 900);
    assert_eq!(granted.seat_discount_cents, 12000);
    assert_eq!(granted.line_items[0].amount_cents, 0);
    assert_eq!(granted.line_items[0].description, "Granted plan access");

    repo.lock().history = vec![BillingHistoryMonth {
        month,
        total_cents: 1000,
        line_items: Vec::new(),
        status: "paid".to_string(),
    }];
    let history = service.get_billing_history(10, 6).await.unwrap();
    assert_eq!(history[0].total_cents, 1900);
    assert_eq!(history[0].line_items.len(), 1);
    assert_eq!(history[0].line_items[0].r#type, "addon");
    assert_eq!(history[0].line_items[0].amount_cents, 900);
}

#[tokio::test]
async fn reconcile_all_attempts_every_business_and_continues_after_failure() {
    let mut state = plans_state();
    state.business_ids = vec![1, 2, 3, 4, 5, 6, 7];
    state.reconcile_error_business = Some(2);
    let repo = Arc::new(MockRepo::new(state));
    let service = SubscriptionService::new(repo.clone());
    service.reconcile_all_subscriptions().await.unwrap();
    let state = repo.lock();
    let ids: Vec<i64> = state.reconciled.iter().map(|row| row.0).collect();
    assert_eq!(ids, vec![1, 2, 3, 4, 5, 6, 7]);
}

#[tokio::test]
async fn plans_route_is_anonymous_and_returns_regional_prices_in_order() {
    let mut state = plans_state();
    state.plans = vec![free_plan(), pro_plan()];
    state.region_prices = vec![RegionPrice {
        plan_id: 2,
        region: "CA".to_string(),
        currency: "CAD".to_string(),
        price_per_seat_cents: 899,
        annual_price_per_seat_cents: 649,
        whop_product_id: "pri_cad".to_string(),
    }];
    let (app, repo) = test_app(state, None);
    let (status, body) = get_json(&app, "/hub/subscription/v1/plans?region=ca").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(repo.lock().last_region.as_deref(), Some("CA"));
    assert_eq!(body["plans"].as_array().unwrap().len(), 2);
    assert_eq!(body["plans"][0]["id"], json!("1"));
    assert_eq!(body["plans"][0]["slug"], json!("free"));
    assert_eq!(body["plans"][0]["currency"], json!("USD"));
    assert!(body["plans"][0].get("region").is_none());
    assert_eq!(body["plans"][1]["id"], json!("2"));
    assert_eq!(body["plans"][1]["currency"], json!("CAD"));
    assert_eq!(body["plans"][1]["region"], json!("CA"));
    assert_eq!(body["plans"][1]["price_per_seat_cents"], json!(899));
    assert_eq!(body["plans"][1]["annual_price_per_seat_cents"], json!(649));
}

#[tokio::test]
async fn my_subscription_requires_auth_and_masks_whop_reference_for_members() {
    let mut state = plans_state();
    state.subscription = Some(Subscription {
        id: 5,
        business_id: 10,
        plan_id: 2,
        plan_name: "Pro".to_string(),
        plan_slug: "pro".to_string(),
        apps: vec!["dash".to_string()],
        price_per_seat_cents: 699,
        status: "active".to_string(),
        seat_count: 12,
        next_billing_date: Some(date(2026, 4, 1)),
        whop_membership_id: "sub_123".to_string(),
        ..Default::default()
    });
    let state = Arc::new(Mutex::new(state));
    let build = |user: Option<AuthUser>| {
        let state = state.lock().unwrap();
        let snapshot = MockState {
            plans: state.plans.clone(),
            plan_by_slug: state.plan_by_slug.clone(),
            plan_by_id: state.plan_by_id.clone(),
            subscription: state.subscription.clone(),
            active_seats: state.active_seats,
            ..Default::default()
        };
        test_app(snapshot, user)
    };

    let (anonymous, _) = build(None);
    let (status, body) = get_json(&anonymous, "/hub/subscription/v1/my").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        body["message"],
        json!("You don't have permission to access this resource")
    );

    let (member_app, _) = build(Some(plain_member(10)));
    let (status, body) = get_json(&member_app, "/hub/subscription/v1/my").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["subscription"]["id"], json!("5"));
    assert_eq!(body["subscription"]["plan_slug"], json!("pro"));
    assert_eq!(body["subscription"]["seat_count"], json!(12));
    assert_eq!(body["subscription"]["included_seat_limit"], json!(10));
    assert_eq!(body["subscription"]["included_seat_count"], json!(10));
    assert_eq!(body["subscription"]["billable_seat_count"], json!(2));
    assert_eq!(
        body["subscription"]["next_billing_date"],
        json!("2026-04-01T00:00:00Z")
    );
    assert!(body["subscription"].get("whop_membership_id").is_none());

    for user in [owner(10), billing_viewer(10)] {
        let (app, _) = build(Some(user));
        let (status, body) = get_json(&app, "/hub/subscription/v1/my").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["subscription"]["whop_membership_id"], json!("sub_123"));
    }

    let (zero_business_app, repo) = build(Some(owner(0)));
    let (status, body) = get_json(&zero_business_app, "/hub/subscription/v1/my").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({}));
    assert_eq!(repo.lock().get_subscription_calls, 0);
}

#[tokio::test]
async fn billing_routes_require_billing_access_and_return_empty_payload_without_business() {
    let mut state = plans_state();
    let month = first_of_utc_month(utc_day(Utc::now()));
    let last_day = last_of_utc_month(month);
    state.subscription = Some(Subscription {
        id: 5,
        business_id: 10,
        plan_id: 2,
        plan_name: "Pro".to_string(),
        plan_slug: "pro".to_string(),
        apps: vec!["dash".to_string()],
        price_per_seat_cents: 1000,
        status: "active".to_string(),
        seat_count: 12,
        included_seat_limit: 10,
        included_seat_count: 10,
        billable_seat_count: 2,
        next_billing_date: Some(date(2026, 4, 1)),
        whop_membership_id: "sub_123".to_string(),
        ..Default::default()
    });
    state.periods = vec![SeatPeriod {
        id: 1,
        subscription_id: 5,
        business_id: 10,
        seat_count: 12,
        price_per_seat_cents: 1000,
        period_start: month,
        period_end: Some(last_day),
        billing_month: month,
    }];
    state.addon_periods = vec![AddonBillingPeriod {
        addon_id: "custom_domain".to_string(),
        name: "Custom Domain".to_string(),
        price_cents: 900,
        period_start: datetime_from_date(month),
        period_end: Some(datetime_from_date(last_day)),
        billing_month: month,
        is_granted: false,
        grant_expires_at: None,
    }];
    state.history = vec![BillingHistoryMonth {
        month: date(2026, 3, 1),
        total_cents: 1000,
        line_items: vec![BillingLineItem {
            period_start: datetime(2026, 3, 1),
            period_end: Some(datetime(2026, 3, 31)),
            seat_count: 12,
            included_seat_limit: 10,
            included_seat_count: 10,
            billable_seat_count: 2,
            included_cents: 10000,
            price_per_seat_cents: 1000,
            amount_cents: 2000,
            r#type: "seat".to_string(),
            description: "Seat usage".to_string(),
            is_granted: false,
            grant_expires_at: None,
            addon_id: String::new(),
            quantity: 12,
            unit_price_cents: 1000,
        }],
        status: "paid".to_string(),
    }];
    state.history[0].total_cents = 2000;
    let base_state = state.clone();
    let (member_app, _) = test_app(base_state.clone(), Some(plain_member(10)));
    for path in [
        "/hub/subscription/v1/billing",
        "/hub/subscription/v1/billing/history",
    ] {
        let (status, body) = get_json(&member_app, path).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(
            body["message"],
            json!("You don't have permission to access this resource")
        );
    }

    let (zero_app, repo) = test_app(base_state.clone(), Some(owner(0)));
    for path in [
        "/hub/subscription/v1/billing",
        "/hub/subscription/v1/billing/history",
    ] {
        let (status, body) = get_json(&zero_app, path).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({}));
    }
    assert_eq!(repo.lock().get_subscription_calls, 0);

    let (owner_app, _) = test_app(base_state, Some(owner(10)));
    let (status, body) = get_json(&owner_app, "/hub/subscription/v1/billing").await;
    assert_eq!(status, StatusCode::OK);
    let expected_month = format!("{}T00:00:00Z", month.format("%Y-%m-%d"));
    assert_eq!(body["billing"]["billing_month"], json!(expected_month));
    assert_eq!(
        body["billing"]["next_billing_date"],
        json!("2026-04-01T00:00:00Z")
    );
    assert_eq!(body["billing"]["plan_name"], json!("Pro"));
    assert_eq!(body["billing"]["current_seat_count"], json!(12));
    assert_eq!(body["billing"]["seat_discount_cents"], json!(10000));
    assert_eq!(body["billing"]["total_cents"], json!(2900));
    assert_eq!(body["billing"]["whop_membership_id"], json!("sub_123"));
    assert_eq!(body["billing"]["line_items"].as_array().unwrap().len(), 2);
    assert_eq!(body["billing"]["line_items"][0]["type"], json!("seat"));
    assert_eq!(body["billing"]["line_items"][1]["type"], json!("addon"));

    let (status, body) = get_json(&owner_app, "/hub/subscription/v1/billing/history").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["history"][0]["month"], json!("2026-03-01T00:00:00Z"));
    assert_eq!(body["history"][0]["total_cents"], json!(2000));
    assert_eq!(body["history"][0]["status"], json!("paid"));
    assert_eq!(
        body["history"][0]["line_items"][0]["period_start"],
        json!("2026-03-01T00:00:00Z")
    );
    assert_eq!(
        body["history"][0]["line_items"][0]["period_end"],
        json!("2026-03-31T00:00:00Z")
    );
}

#[tokio::test]
async fn upsert_route_requires_console_admin_and_maps_errors() {
    let (owner_app, _) = test_app(plans_state(), Some(owner(10)));
    let (status, body) = post_json(
        &owner_app,
        "/hub/subscription/v1/my",
        r#"{"plan_slug":"pro"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        body["message"],
        json!("You don't have permission to access this resource")
    );

    let (no_business_app, _) = test_app(plans_state(), Some(console_admin(0)));
    let (status, _) = post_json(
        &no_business_app,
        "/hub/subscription/v1/my",
        r#"{"plan_slug":"pro"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (admin_app, repo) = test_app(plans_state(), Some(console_admin(10)));
    let (status, body) = post_json(
        &admin_app,
        "/hub/subscription/v1/my",
        r#"{"plan_slug":"   "}"#,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["message"], json!("plan_slug is required"));

    let (status, body) = post_json(
        &admin_app,
        "/hub/subscription/v1/my",
        r#"{"plan_slug":"missing"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["message"], json!("Plan not found"));

    repo.lock().active_seats = 3;
    let (status, body) = post_json(
        &admin_app,
        "/hub/subscription/v1/my",
        r#"{"plan_slug":" pro "}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"message": "Subscription updated"}));
    let state = repo.lock();
    assert_eq!(state.upserted, vec![(10, 2, 14, 3)]);
    assert_eq!(state.reconciled.len(), 1);
    assert_eq!(state.reconciled[0].0, 10);
}

async fn clean_subscription_fixture(
    pool: &MySqlPool,
    businesses: &[i64],
    users: &[i64],
) -> sqlx::Result<()> {
    for business_id in businesses {
        let business_id = *business_id;
        sqlx::query("DELETE FROM seat_periods WHERE business_id = ?")
            .bind(business_id)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM subscriptions WHERE business_id = ?")
            .bind(business_id)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM manual_access_grants WHERE business_id = ?")
            .bind(business_id)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM manual_addon_grants WHERE business_id = ?")
            .bind(business_id)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM business_addons WHERE business_id = ?")
            .bind(business_id)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM authorization_license_assignments WHERE business_id = ?")
            .bind(business_id)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM authorization_business_members WHERE business_id = ?")
            .bind(business_id)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM businesses WHERE id = ?")
            .bind(business_id)
            .execute(pool)
            .await?;
    }
    for user_id in users {
        let user_id = *user_id;
        sqlx::query("DELETE FROM authorization_business_members WHERE user_id = ?")
            .bind(user_id)
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user_id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "isolated subscriptions schema"]
async fn subscription_repository_and_billing_flow() -> sqlx::Result<()> {
    let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/subscriptions").await?;
    let businesses = [
        910010, 910020, 910021, 910022, 910023, 910040, 910041, 910050, 910051, 910052, 910053,
    ];
    let users = [910001, 910002, 910003, 910004];
    clean_subscription_fixture(&pool, &businesses, &users).await?;
    sqlx::query("DELETE FROM plan_region_prices WHERE region = 'CA'")
        .execute(&pool)
        .await?;

    let repository = Arc::new(SqlxSubscriptionRepository::new(pool.clone()));
    let service = SubscriptionService::new(repository.clone());

    let plans = repository.list_plans().await.unwrap();
    assert!(!plans.is_empty());
    assert!(plans.iter().all(|plan| plan.is_active));
    assert!(plans.iter().all(|plan| !plan.slug.is_empty()));
    assert!(plans.iter().all(|plan| plan.id > 0));
    for window in plans.windows(2) {
        assert!(
            (window[0].is_solo, window[0].tier_order, window[0].id)
                <= (window[1].is_solo, window[1].tier_order, window[1].id)
        );
    }
    let free = repository.get_plan_by_slug("free").await.unwrap();
    let pro = repository.get_plan_by_slug("pro").await.unwrap();
    assert_eq!(repository.get_plan_by_id(pro.id).await.unwrap().slug, "pro");
    assert_eq!(
        repository
            .get_plan_by_slug("nonexistent-plan-slug")
            .await
            .unwrap_err(),
        SubscriptionError::PlanNotFound
    );
    assert_eq!(
        repository.get_plan_by_id(9_999_999).await.unwrap_err(),
        SubscriptionError::PlanNotFound
    );

    sqlx::query(
        "INSERT INTO plan_region_prices \
         (plan_id, region, currency, price_per_seat_cents, annual_price_per_seat_cents, whop_product_id, is_active) \
         VALUES (?, 'CA', 'CAD', 899, 649, 'pri_cad', TRUE)",
    )
    .bind(pro.id)
    .execute(&pool)
    .await?;
    let regional = service.list_plans_for_region(" ca ").await.unwrap();
    let regional_pro = regional.iter().find(|plan| plan.id == pro.id).unwrap();
    assert_eq!(regional_pro.currency, "CAD");
    assert_eq!(regional_pro.region, "CA");
    assert_eq!(regional_pro.price_per_seat_cents, 899);
    assert_eq!(regional_pro.annual_price_per_seat_cents, 649);
    assert_eq!(regional_pro.whop_product_id, "pri_cad");
    let regional_free = regional.iter().find(|plan| plan.id == free.id).unwrap();
    assert_eq!(regional_free.currency, "USD");
    assert_eq!(regional_free.region, "");
    let default_pro = service
        .list_plans_for_region("CAN")
        .await
        .unwrap()
        .into_iter()
        .find(|plan| plan.id == pro.id)
        .unwrap();
    assert_eq!(default_pro.price_per_seat_cents, pro.price_per_seat_cents);
    assert_eq!(default_pro.currency, "USD");
    let region_price = repository.get_region_price(pro.id, "CA").await.unwrap();
    assert_eq!(region_price.currency, "CAD");
    assert_eq!(
        repository.get_region_price(pro.id, "FR").await.unwrap_err(),
        SubscriptionError::RegionPriceNotFound
    );

    sqlx::query(
        "INSERT INTO users (id, business_id, email, username, password_hash, is_banned) \
         VALUES (?, ?, ?, ?, '', ?)",
    )
    .bind(910001)
    .bind(910010)
    .bind("subscription-owner-910001@test.local")
    .bind("subscription-owner-910001")
    .bind(false)
    .execute(&pool)
    .await?;
    for (user_id, username, banned) in [
        (910002, "subscription-member-910002", false),
        (910003, "subscription-member-910003", false),
        (910004, "subscription-member-910004", true),
    ] {
        sqlx::query(
            "INSERT INTO users (id, business_id, email, username, password_hash, is_banned) \
             VALUES (?, ?, ?, ?, '', ?)",
        )
        .bind(user_id)
        .bind(910010)
        .bind(format!("{username}@test.local"))
        .bind(username)
        .bind(banned)
        .execute(&pool)
        .await?;
    }
    sqlx::query("INSERT INTO businesses (id, name, owner_id) VALUES (?, ?, ?)")
        .bind(910010)
        .bind("Subscription Seat Business 910010")
        .bind(910001)
        .execute(&pool)
        .await?;
    for (user_id, status) in [(910002, "active"), (910003, "revoked"), (910004, "active")] {
        sqlx::query(
            "INSERT INTO authorization_business_members (business_id, user_id, member_type, status) \
             VALUES (?, ?, 'member', ?)",
        )
        .bind(910010)
        .bind(user_id)
        .bind(status)
        .execute(&pool)
        .await?;
    }
    assert_eq!(repository.count_active_seats(910010).await.unwrap(), 2);
    sqlx::query(
        "UPDATE authorization_business_members SET status = 'revoked' \
         WHERE business_id = ? AND user_id = ?",
    )
    .bind(910010)
    .bind(910002)
    .execute(&pool)
    .await?;
    assert_eq!(repository.count_active_seats(910010).await.unwrap(), 1);

    let current_month = first_of_utc_month(utc_day(Utc::now()));
    service.upsert_subscription(910020, "pro").await.unwrap();
    let sub = repository.get_subscription(910020).await.unwrap();
    assert_eq!(sub.plan_slug, "pro");
    assert_eq!(sub.status, "trial");
    assert_eq!(sub.seat_count, 1);
    assert!(sub.trial_ends_at.is_some());
    assert_eq!(
        sub.next_billing_date,
        Some(first_of_next_utc_month(current_month))
    );
    let periods = repository
        .get_periods_for_month(910020, current_month)
        .await
        .unwrap();
    assert_eq!(periods.len(), 1);
    assert_eq!(periods[0].seat_count, 1);
    assert_eq!(periods[0].price_per_seat_cents, pro.price_per_seat_cents);
    assert_eq!(periods[0].billing_month, current_month);
    assert!(periods[0].period_end.is_none());

    sqlx::query(
        "INSERT INTO manual_access_grants (business_id, plan_id, granted_by, expires_at) \
         VALUES (?, ?, ?, DATE_ADD(UTC_TIMESTAMP(), INTERVAL 1 DAY))",
    )
    .bind(910020)
    .bind(pro.id)
    .bind(910001)
    .execute(&pool)
    .await?;
    let granted = repository.get_subscription(910020).await.unwrap();
    assert!(granted.is_granted);
    assert!(granted.grant_expires_at.is_some());
    sqlx::query(
        "UPDATE manual_access_grants SET revoked_at = UTC_TIMESTAMP() WHERE business_id = ?",
    )
    .bind(910020)
    .execute(&pool)
    .await?;
    assert!(
        !repository
            .get_subscription(910020)
            .await
            .unwrap()
            .is_granted
    );

    let today = utc_day(Utc::now());
    sqlx::query(
        "INSERT INTO seat_periods \
         (subscription_id, business_id, seat_count, price_per_seat_cents, period_start, period_end, billing_month) \
         VALUES (?, ?, 12, 1000, ?, ?, ?)",
    )
    .bind(sub.id)
    .bind(910020)
    .bind(current_month)
    .bind(today)
    .bind(current_month)
    .execute(&pool)
    .await?;
    let detail = service.get_billing_detail(910020).await.unwrap();
    assert_eq!(detail.billing_month, current_month);
    assert_eq!(detail.plan_name, "Pro");
    assert_eq!(detail.current_seat_count, 1);
    assert_eq!(detail.status, "trial");
    assert!(detail.total_cents > 0);
    assert_eq!(
        detail.total_cents,
        detail
            .line_items
            .iter()
            .map(|item| item.amount_cents)
            .sum::<i64>()
    );
    assert_eq!(
        detail.seat_discount_cents,
        detail
            .line_items
            .iter()
            .map(|item| item.included_cents)
            .sum::<i64>()
    );

    let previous_month = if current_month.month() == 1 {
        NaiveDate::from_ymd_opt(current_month.year() - 1, 12, 1).unwrap()
    } else {
        NaiveDate::from_ymd_opt(current_month.year(), current_month.month() - 1, 1).unwrap()
    };
    let previous_end = last_of_utc_month(previous_month);
    sqlx::query(
        "INSERT INTO seat_periods \
         (subscription_id, business_id, seat_count, price_per_seat_cents, period_start, period_end, billing_month) \
         VALUES (?, ?, 12, 1000, ?, ?, ?)",
    )
    .bind(sub.id)
    .bind(910020)
    .bind(previous_month)
    .bind(previous_end)
    .bind(previous_month)
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO business_addons (business_id, addon_id, is_enabled, enabled_at, disabled_at) \
         VALUES (?, 'loyalty', TRUE, ?, ?)",
    )
    .bind(910020)
    .bind(datetime_from_date(previous_month))
    .bind(datetime_from_date(previous_end))
    .execute(&pool)
    .await?;
    let history = service.get_billing_history(910020, 12).await.unwrap();
    let history_month = history
        .iter()
        .find(|month| month.month == previous_month)
        .unwrap();
    assert_eq!(history_month.status, "estimate");
    assert_eq!(history_month.total_cents, 3200);
    assert_eq!(history_month.line_items.len(), 2);
    let addon_item = history_month
        .line_items
        .iter()
        .find(|item| item.r#type == "addon")
        .unwrap();
    assert_eq!(addon_item.addon_id, "loyalty");
    assert_eq!(addon_item.amount_cents, 1200);
    assert!(!addon_item.is_granted);

    sqlx::query(
        "INSERT INTO manual_addon_grants \
         (business_id, addon_id, granted_by, expires_at, created_at) \
         VALUES (?, 'loyalty', ?, ?, ?)",
    )
    .bind(910020)
    .bind(910001)
    .bind(datetime_from_date(previous_end))
    .bind(datetime_from_date(previous_month))
    .execute(&pool)
    .await?;
    let granted_history = service.get_billing_history(910020, 12).await.unwrap();
    let granted_month = granted_history
        .iter()
        .find(|month| month.month == previous_month)
        .unwrap();
    assert_eq!(granted_month.total_cents, 2000);
    let granted_addon = granted_month
        .line_items
        .iter()
        .find(|item| item.r#type == "addon")
        .unwrap();
    assert_eq!(granted_addon.amount_cents, 0);
    assert_eq!(granted_addon.included_cents, 1200);
    assert!(granted_addon.is_granted);
    assert_eq!(
        granted_addon.grant_expires_at,
        Some(datetime_from_date(previous_end))
    );

    for (business_id, status, modifier) in [
        (910021, "trial", "DATE_SUB(UTC_TIMESTAMP(), INTERVAL 1 DAY)"),
        (910022, "trial", "DATE_ADD(UTC_TIMESTAMP(), INTERVAL 1 DAY)"),
        (
            910023,
            "active",
            "DATE_SUB(UTC_TIMESTAMP(), INTERVAL 1 DAY)",
        ),
    ] {
        let sql = format!(
            "INSERT INTO subscriptions (business_id, plan_id, status, seat_count, trial_ends_at) \
             VALUES (?, ?, ?, 1, {modifier})"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(business_id)
            .bind(free.id)
            .bind(status)
            .execute(&pool)
            .await?;
    }
    service.expire_trial_subscriptions().await.unwrap();
    assert_eq!(
        repository.get_subscription(910021).await.unwrap().status,
        "expired"
    );
    assert_eq!(
        repository.get_subscription(910022).await.unwrap().status,
        "trial"
    );
    assert_eq!(
        repository.get_subscription(910023).await.unwrap().status,
        "active"
    );

    let january = date(2026, 1, 1);
    let january_at = datetime_from_date(january);
    repository
        .reconcile_seat_billing(910040, pro.id, 0, 12, january_at)
        .await
        .unwrap();
    let sub = repository.get_subscription(910040).await.unwrap();
    assert_eq!(sub.plan_id, pro.id);
    assert_eq!(sub.seat_count, 12);
    let january_periods = repository
        .get_periods_for_month(910040, january)
        .await
        .unwrap();
    assert_eq!(january_periods.len(), 1);
    assert_eq!(january_periods[0].seat_count, 12);
    assert!(january_periods[0].period_end.is_none());

    repository
        .reconcile_seat_billing(910040, free.id, 0, 20, datetime(2026, 1, 16))
        .await
        .unwrap();
    let after_seat_change = repository
        .get_periods_for_month(910040, january)
        .await
        .unwrap();
    assert_eq!(after_seat_change.len(), 2);
    assert_eq!(after_seat_change[0].seat_count, 12);
    assert_eq!(after_seat_change[0].period_end, Some(date(2026, 1, 15)));
    assert_eq!(after_seat_change[1].seat_count, 20);
    assert_eq!(after_seat_change[1].period_start, date(2026, 1, 16));
    assert!(after_seat_change[1].period_end.is_none());
    let sub = repository.get_subscription(910040).await.unwrap();
    assert_eq!(sub.plan_id, pro.id);
    assert_eq!(sub.seat_count, 20);

    repository
        .reconcile_seat_billing(910040, free.id, 0, 20, datetime(2026, 1, 16))
        .await
        .unwrap();
    assert_eq!(
        repository
            .get_periods_for_month(910040, january)
            .await
            .unwrap()
            .len(),
        2
    );
    let open: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM seat_periods WHERE business_id = ? AND period_end IS NULL",
    )
    .bind(910040)
    .fetch_one(&pool)
    .await?;
    assert_eq!(open, 1);

    let february = date(2026, 2, 1);
    repository
        .reconcile_seat_billing(910040, free.id, 0, 20, datetime_from_date(february))
        .await
        .unwrap();
    let february_periods = repository
        .get_periods_for_month(910040, february)
        .await
        .unwrap();
    assert_eq!(february_periods.len(), 1);
    assert_eq!(february_periods[0].period_start, february);
    assert_eq!(february_periods[0].seat_count, 20);
    let january_after = repository
        .get_periods_for_month(910040, january)
        .await
        .unwrap();
    assert_eq!(january_after.len(), 2);
    assert_eq!(january_after[0].period_end, Some(date(2026, 1, 15)));
    assert_eq!(january_after[1].period_end, Some(date(2026, 1, 31)));
    assert_eq!(
        repository.get_subscription(910040).await.unwrap().plan_id,
        pro.id
    );

    let mut handles = Vec::new();
    for _ in 0..4 {
        let repo = repository.clone();
        handles.push(tokio::spawn(async move {
            repo.reconcile_seat_billing(910041, pro.id, 0, 12, datetime(2026, 1, 10))
                .await
        }));
    }
    for handle in handles {
        handle.await.unwrap().unwrap();
    }
    let open: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM seat_periods WHERE business_id = ? AND period_end IS NULL",
    )
    .bind(910041)
    .fetch_one(&pool)
    .await?;
    assert_eq!(open, 1);

    for (business_id, active, name) in [
        (910050, true, "Subscription Reconcile Business 910050"),
        (910051, true, "Subscription Reconcile Business 910051"),
        (910052, false, "Subscription Reconcile Business 910052"),
        (910053, false, "Subscription Reconcile Business 910053"),
    ] {
        sqlx::query("INSERT INTO businesses (id, name, owner_id, is_active) VALUES (?, ?, ?, ?)")
            .bind(business_id)
            .bind(name)
            .bind(910001)
            .bind(active)
            .execute(&pool)
            .await?;
    }
    sqlx::query(
        "INSERT INTO subscriptions (business_id, plan_id, status, seat_count) VALUES (?, ?, 'active', 1)",
    )
    .bind(910052)
    .bind(free.id)
    .execute(&pool)
    .await?;
    let reconcile_ids = repository
        .list_business_ids_for_reconciliation(910049, 200)
        .await
        .unwrap();
    assert_eq!(reconcile_ids, vec![910050, 910051, 910052]);
    let next_page = repository
        .list_business_ids_for_reconciliation(910050, 1)
        .await
        .unwrap();
    assert_eq!(next_page, vec![910051]);

    clean_subscription_fixture(&pool, &businesses, &users).await?;
    sqlx::query("DELETE FROM plan_region_prices WHERE region = 'CA'")
        .execute(&pool)
        .await?;
    Ok(())
}
