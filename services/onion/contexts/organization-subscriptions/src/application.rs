use std::collections::HashMap;
use std::sync::Arc;

use chrono::{NaiveDate, NaiveDateTime, Utc};

use crate::domain::{
    self, AddonBillingPeriod, BillingDetail, BillingHistoryMonth, BillingLineItem, Plan,
    RegionPrice, Subscription, SubscriptionError, SubscriptionRepository,
};

pub const DEFAULT_PLAN_SLUG: &str = "free";
pub const RECONCILE_BATCH_SIZE: i64 = 200;

pub struct SubscriptionService {
    repository: Arc<dyn SubscriptionRepository>,
}

impl SubscriptionService {
    pub fn new(repository: Arc<dyn SubscriptionRepository>) -> Self {
        Self { repository }
    }

    pub async fn list_plans(&self) -> Result<Vec<Plan>, SubscriptionError> {
        self.repository.list_plans().await
    }

    pub async fn list_plans_for_region(
        &self,
        region: &str,
    ) -> Result<Vec<Plan>, SubscriptionError> {
        let mut plans = self.repository.list_plans().await?;
        let region = normalize_region(region);
        if region.is_empty() {
            return Ok(plans);
        }
        let prices = self.repository.list_region_prices(&region).await?;
        let by_plan: HashMap<i64, RegionPrice> = prices
            .into_iter()
            .map(|price| (price.plan_id, price))
            .collect();
        for plan in &mut plans {
            if let Some(price) = by_plan.get(&plan.id) {
                *plan = plan.clone().with_region_price(price);
            }
        }
        Ok(plans)
    }

    pub async fn get_my_subscription(
        &self,
        business_id: i64,
    ) -> Result<Subscription, SubscriptionError> {
        self.read_subscription(business_id).await
    }

    pub async fn get_ai_quota_entitlement(
        &self,
        business_id: i64,
    ) -> Result<(String, i64, i64, String), SubscriptionError> {
        let sub = self.read_subscription(business_id).await?;
        Ok((
            sub.plan_slug,
            sub.ai_credits_per_month,
            sub.seat_count,
            sub.status,
        ))
    }

    pub async fn get_free_plan_ai_credits(&self) -> Result<i64, SubscriptionError> {
        let plan = self.repository.get_plan_by_slug(DEFAULT_PLAN_SLUG).await?;
        Ok(plan.ai_credits_per_month)
    }

    async fn read_subscription(&self, business_id: i64) -> Result<Subscription, SubscriptionError> {
        match self.repository.get_subscription(business_id).await {
            Ok(sub) => Ok(with_seat_allowance(sub)),
            Err(SubscriptionError::SubscriptionNotFound) => {
                self.default_subscription(business_id).await
            }
            Err(error) => Err(error),
        }
    }

    async fn default_subscription(
        &self,
        business_id: i64,
    ) -> Result<Subscription, SubscriptionError> {
        let plan = self.repository.get_plan_by_slug(DEFAULT_PLAN_SLUG).await?;
        let seat_count = self.current_active_seat_count(business_id).await?;
        Ok(with_seat_allowance(Subscription {
            business_id,
            plan_name: plan.name,
            plan_slug: plan.slug,
            ai_credits_per_month: plan.ai_credits_per_month,
            apps: plan.apps,
            price_per_seat_cents: plan.price_per_seat_cents,
            status: "active".to_string(),
            seat_count,
            ..Default::default()
        }))
    }

    pub async fn upsert_subscription(
        &self,
        business_id: i64,
        plan_slug: &str,
    ) -> Result<(), SubscriptionError> {
        let plan = self.repository.get_plan_by_slug(plan_slug).await?;
        let seat_count = self.current_active_seat_count(business_id).await?;
        self.repository
            .upsert_subscription(business_id, plan.id, plan.trial_days, seat_count)
            .await?;
        self.reconcile_business_billing(business_id).await
    }

    pub async fn get_business_apps(
        &self,
        business_id: i64,
    ) -> Result<Vec<String>, SubscriptionError> {
        match self.repository.get_business_apps(business_id).await {
            Ok(apps) => Ok(apps),
            Err(SubscriptionError::SubscriptionNotFound) => {
                let plan = self.repository.get_plan_by_slug(DEFAULT_PLAN_SLUG).await?;
                Ok(plan.apps)
            }
            Err(error) => Err(error),
        }
    }

    pub async fn expire_trial_subscriptions(&self) -> Result<(), SubscriptionError> {
        self.repository.expire_trial_subscriptions().await
    }

    pub async fn get_billing_detail(
        &self,
        business_id: i64,
    ) -> Result<BillingDetail, SubscriptionError> {
        let sub = self.read_subscription(business_id).await?;
        let current_month = domain::first_of_utc_month(domain::utc_day(Utc::now()));
        let periods = self
            .repository
            .get_periods_for_month(business_id, current_month)
            .await?;
        let mut line_items = Vec::with_capacity(periods.len());
        let mut total_cents = 0;
        let mut seat_discount_cents = 0;
        for period in periods {
            let start = date_start(period.period_start);
            let end = period.period_end.map(date_start);
            let mut item = compute_line_item(
                period.seat_count,
                period.price_per_seat_cents,
                start,
                end,
                current_month,
            );
            if sub.is_granted {
                item = apply_grant_to_seat_line_item(item);
            }
            total_cents += item.amount_cents;
            seat_discount_cents += item.included_cents;
            line_items.push(item);
        }
        let addon_periods = self
            .repository
            .get_addon_periods(business_id, &[current_month])
            .await?;
        for period in addon_periods {
            let item = compute_addon_line_item(&period);
            total_cents += item.amount_cents;
            line_items.push(item);
        }
        Ok(BillingDetail {
            billing_month: current_month,
            next_billing_date: sub.next_billing_date,
            line_items,
            total_cents,
            plan_name: sub.plan_name,
            price_per_seat_cents: sub.price_per_seat_cents,
            current_seat_count: sub.seat_count,
            included_seat_limit: sub.included_seat_limit,
            included_seat_count: sub.included_seat_count,
            billable_seat_count: sub.billable_seat_count,
            seat_discount_cents,
            status: sub.status,
            is_granted: sub.is_granted,
            grant_expires_at: sub.grant_expires_at,
            trial_ends_at: sub.trial_ends_at,
            whop_membership_id: sub.whop_membership_id,
        })
    }

    pub async fn get_billing_history(
        &self,
        business_id: i64,
        limit: i64,
    ) -> Result<Vec<BillingHistoryMonth>, SubscriptionError> {
        let mut months = self
            .repository
            .get_billing_history(business_id, limit)
            .await?;
        let mut billing_months: Vec<_> = months
            .iter()
            .map(|month| domain::first_of_utc_month(month.month))
            .collect();
        billing_months.dedup();
        let addon_periods = self
            .repository
            .get_addon_periods(business_id, &billing_months)
            .await?;
        for month in &mut months {
            let billing_month = domain::first_of_utc_month(month.month);
            for period in addon_periods
                .iter()
                .filter(|period| period.billing_month == billing_month)
            {
                let item = compute_addon_line_item(period);
                month.total_cents += item.amount_cents;
                month.line_items.push(item);
            }
        }
        Ok(months)
    }

    pub async fn reconcile_business_billing(
        &self,
        business_id: i64,
    ) -> Result<(), SubscriptionError> {
        let plan = self.repository.get_plan_by_slug(DEFAULT_PLAN_SLUG).await?;
        let seat_count = self.current_active_seat_count(business_id).await?;
        self.repository
            .reconcile_seat_billing(
                business_id,
                plan.id,
                plan.trial_days,
                seat_count,
                Utc::now().naive_utc(),
            )
            .await
    }

    pub async fn reconcile_all_subscriptions(&self) -> Result<(), SubscriptionError> {
        let mut after = 0;
        loop {
            let businesses = self
                .repository
                .list_business_ids_for_reconciliation(after, RECONCILE_BATCH_SIZE)
                .await?;
            if businesses.is_empty() {
                break;
            }
            for business_id in &businesses {
                after = *business_id;
                if self.reconcile_business_billing(*business_id).await.is_err() {
                    continue;
                }
            }
            if businesses.len() < RECONCILE_BATCH_SIZE as usize {
                break;
            }
        }
        Ok(())
    }

    pub(crate) async fn current_active_seat_count(
        &self,
        business_id: i64,
    ) -> Result<i64, SubscriptionError> {
        let seat_count = self.repository.count_active_seats(business_id).await?;
        Ok(if seat_count < 1 { 1 } else { seat_count })
    }
}

fn date_start(value: NaiveDate) -> NaiveDateTime {
    value.and_hms_opt(0, 0, 0).unwrap_or_default()
}

pub fn normalize_region(region: &str) -> String {
    let upper = region.trim().to_ascii_uppercase();
    if upper.len() == 2 && upper.bytes().all(|byte| byte.is_ascii_uppercase()) {
        upper
    } else {
        String::new()
    }
}

pub fn with_seat_allowance(mut sub: Subscription) -> Subscription {
    let mut included_limit = domain::FREE_INCLUDED_SEAT_LIMIT;
    let (mut included_seats, mut billable_seats) = split_seats(sub.seat_count, included_limit);
    if sub.is_granted {
        included_seats = sub.seat_count;
        billable_seats = 0;
        if included_limit < sub.seat_count {
            included_limit = sub.seat_count;
        }
    }
    sub.included_seat_limit = included_limit;
    sub.included_seat_count = included_seats;
    sub.billable_seat_count = billable_seats;
    sub
}

pub fn apply_grant_to_seat_line_item(mut item: BillingLineItem) -> BillingLineItem {
    item.included_cents += item.amount_cents;
    item.amount_cents = 0;
    item.billable_seat_count = 0;
    item.included_seat_count = item.seat_count;
    if item.included_seat_limit < item.seat_count {
        item.included_seat_limit = item.seat_count;
    }
    item.description = "Granted plan access".to_string();
    item
}

pub fn compute_line_item(
    seat_count: i64,
    price_per_seat_cents: i64,
    start: NaiveDateTime,
    end: Option<NaiveDateTime>,
    billing_month: NaiveDate,
) -> BillingLineItem {
    compute_line_item_at(
        seat_count,
        price_per_seat_cents,
        start,
        end,
        billing_month,
        domain::FREE_INCLUDED_SEAT_LIMIT,
        Utc::now().naive_utc(),
    )
}

pub fn compute_line_item_with_allowance(
    seat_count: i64,
    price_per_seat_cents: i64,
    start: NaiveDateTime,
    end: Option<NaiveDateTime>,
    billing_month: NaiveDate,
    included_seat_limit: i64,
) -> BillingLineItem {
    compute_line_item_at(
        seat_count,
        price_per_seat_cents,
        start,
        end,
        billing_month,
        included_seat_limit,
        Utc::now().naive_utc(),
    )
}

fn compute_line_item_at(
    seat_count: i64,
    price_per_seat_cents: i64,
    start: NaiveDateTime,
    end: Option<NaiveDateTime>,
    billing_month: NaiveDate,
    included_seat_limit: i64,
    now: NaiveDateTime,
) -> BillingLineItem {
    let effective_end = end.unwrap_or(now);
    let days_in_month = domain::days_in_utc_month(billing_month);
    let mut days_used = 0;
    if effective_end >= start {
        days_used = (effective_end - start).num_hours() / 24 + 1;
    }
    if days_used > days_in_month {
        days_used = days_in_month;
    }
    let (included_seats, billable_seats) = split_seats(seat_count, included_seat_limit);
    let amount = if days_in_month > 0 {
        (billable_seats * days_used * price_per_seat_cents) / days_in_month
    } else {
        0
    };
    let included_amount = if days_in_month > 0 {
        (included_seats * days_used * price_per_seat_cents) / days_in_month
    } else {
        0
    };
    BillingLineItem {
        period_start: start,
        period_end: end,
        seat_count,
        included_seat_limit,
        included_seat_count: included_seats,
        billable_seat_count: billable_seats,
        included_cents: included_amount,
        price_per_seat_cents,
        amount_cents: amount,
        r#type: "seat".to_string(),
        description: "Seat usage".to_string(),
        is_granted: false,
        grant_expires_at: None,
        addon_id: String::new(),
        quantity: seat_count,
        unit_price_cents: price_per_seat_cents,
    }
}

pub fn compute_addon_line_item(period: &AddonBillingPeriod) -> BillingLineItem {
    let mut item = compute_line_item_with_allowance(
        1,
        period.price_cents,
        period.period_start,
        period.period_end,
        period.billing_month,
        0,
    );
    item.r#type = "addon".to_string();
    item.description = period.name.clone();
    item.addon_id = period.addon_id.clone();
    item.quantity = 1;
    item.unit_price_cents = period.price_cents;
    item.seat_count = 0;
    item.price_per_seat_cents = 0;
    item.is_granted = period.is_granted;
    item.grant_expires_at = period.grant_expires_at;
    if period.is_granted {
        item.included_cents += item.amount_cents;
        item.amount_cents = 0;
    }
    item
}

pub fn split_seats(seat_count: i64, included_limit: i64) -> (i64, i64) {
    let seat_count = seat_count.max(0);
    let included_limit = included_limit.max(0);
    let included = seat_count.min(included_limit);
    (included, seat_count - included)
}
