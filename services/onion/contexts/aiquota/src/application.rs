use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use onion_platform::config::AITOKENS_PER_CREDIT;

use crate::domain::{Entitlement, Mode, QuotaStatus};

pub const RESERVATION_ESTIMATE_TOKENS: i64 = 4000;

#[async_trait]
pub trait QuotaRepository: Send + Sync {
    async fn active_business_id(&self, business_id: i64) -> Result<i64, String>;
    async fn get_mode(&self, business_id: i64) -> Result<Mode, String>;
    async fn set_mode(&self, business_id: i64, mode: Mode) -> Result<(), String>;
    async fn get_used_tokens(
        &self,
        business_id: i64,
        bucket_user_id: i64,
        month: NaiveDate,
    ) -> Result<i64, String>;
    async fn reserve(
        &self,
        business_id: i64,
        bucket_user_id: i64,
        month: NaiveDate,
        estimate: i64,
        allowance: i64,
        allow_overage: bool,
    ) -> Result<bool, String>;
    async fn adjust(
        &self,
        business_id: i64,
        bucket_user_id: i64,
        month: NaiveDate,
        delta: i64,
    ) -> Result<(), String>;
}

#[async_trait]
pub trait EntitlementProvider: Send + Sync {
    async fn get_entitlement(&self, business_id: i64) -> Result<Entitlement, String>;
    async fn get_free_plan_ai_credits(&self) -> Result<i64, String>;
}

pub struct QuotaService {
    repository: std::sync::Arc<dyn QuotaRepository>,
    entitlements: std::sync::Arc<dyn EntitlementProvider>,
}

impl QuotaService {
    pub fn new(
        repository: std::sync::Arc<dyn QuotaRepository>,
        entitlements: std::sync::Arc<dyn EntitlementProvider>,
    ) -> Self {
        Self {
            repository,
            entitlements,
        }
    }

    pub async fn get_mode(&self, business_id: i64) -> Result<Mode, String> {
        let business = self.repository.active_business_id(business_id).await?;
        self.repository.get_mode(business).await
    }

    pub async fn set_mode(&self, business_id: i64, mode: Mode) -> Result<(), String> {
        let business = self.repository.active_business_id(business_id).await?;
        self.repository.set_mode(business, mode).await
    }

    pub async fn status(&self, business_id: i64, user_id: i64) -> Result<QuotaStatus, String> {
        let business = self.repository.active_business_id(business_id).await?;

        let mut entitlement = self.entitlements.get_entitlement(business).await?;
        if !matches!(entitlement.status.as_str(), "active" | "trialing")
            && entitlement.status != "none"
        {
            if let Ok(credits) = self.entitlements.get_free_plan_ai_credits().await {
                entitlement = Entitlement {
                    plan_slug: "free".to_string(),
                    ai_credits_per_month: credits,
                    seat_count: entitlement.seat_count,
                    status: "free".to_string(),
                };
            }
        }
        let mode = self.repository.get_mode(business).await?;
        let seats = entitlement.seat_count.max(1);
        let team_credits = entitlement.ai_credits_per_month
            + per_seat_bonus_credits(&entitlement.plan_slug) * seats;
        let team_allowance = team_credits * AITOKENS_PER_CREDIT;

        let (bucket_user, allowance) = if mode == Mode::PerPerson {
            (user_id, team_allowance / seats)
        } else {
            (0, team_allowance)
        };

        let used = self
            .repository
            .get_used_tokens(business, bucket_user, month_start())
            .await?;
        Ok(build_status(
            &entitlement,
            mode,
            allowance,
            used,
            month_end(),
        ))
    }

    /// Mirrors Service.Reserve for callers that gate AI requests on quota.
    pub async fn reserve(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<(bool, QuotaStatus), String> {
        let business = match self.repository.active_business_id(business_id).await {
            Ok(business) => business,
            Err(error) => return Err(error),
        };
        let mut entitlement = self.entitlements.get_entitlement(business).await?;
        let mode = self
            .repository
            .get_mode(business)
            .await
            .unwrap_or(Mode::Pool);
        if !matches!(entitlement.status.as_str(), "active" | "trialing")
            && entitlement.status != "none"
        {
            if let Ok(credits) = self.entitlements.get_free_plan_ai_credits().await {
                entitlement = Entitlement {
                    plan_slug: "free".to_string(),
                    ai_credits_per_month: credits,
                    seat_count: entitlement.seat_count,
                    status: "free".to_string(),
                };
            }
        }
        let seats = entitlement.seat_count.max(1);
        let team_credits = entitlement.ai_credits_per_month
            + per_seat_bonus_credits(&entitlement.plan_slug) * seats;
        let team_allowance = team_credits * AITOKENS_PER_CREDIT;
        let (bucket_user, allowance) = if mode == Mode::PerPerson {
            (user_id, team_allowance / seats)
        } else {
            (0, team_allowance)
        };
        let used = self
            .repository
            .get_used_tokens(business, bucket_user, month_start())
            .await?;
        let overage_allowed = allows_overage(&entitlement.plan_slug);
        if !overage_allowed && used >= allowance {
            return Ok((
                false,
                build_status(&entitlement, mode, allowance, used, month_end()),
            ));
        }
        let reserved = self
            .repository
            .reserve(
                business,
                bucket_user,
                month_start(),
                RESERVATION_ESTIMATE_TOKENS,
                allowance,
                overage_allowed,
            )
            .await?;
        if !reserved {
            return Ok((
                false,
                build_status(&entitlement, mode, allowance, used, month_end()),
            ));
        }
        Ok((
            true,
            build_status(
                &entitlement,
                mode,
                allowance,
                used + RESERVATION_ESTIMATE_TOKENS,
                month_end(),
            ),
        ))
    }

    /// Applies actual-vs-reserved delta with the same retry cadence as the Go
    /// worker path.
    pub async fn reconcile(
        &self,
        business_id: i64,
        user_id: i64,
        actual_tokens: i64,
        reserved_tokens: i64,
    ) {
        let delta = actual_tokens - reserved_tokens;
        if delta == 0 {
            return;
        }
        let Ok(business) = self.repository.active_business_id(business_id).await else {
            return;
        };
        let mode = self
            .repository
            .get_mode(business)
            .await
            .unwrap_or(Mode::Pool);
        let bucket = if mode == Mode::PerPerson { user_id } else { 0 };
        for attempt in 0..3 {
            if self
                .repository
                .adjust(business, bucket, month_start(), delta)
                .await
                .is_ok()
            {
                return;
            }
            if attempt < 2 {
                tokio::time::sleep(Duration::from_millis(250 * (attempt + 1) as u64)).await;
            }
        }
    }
}

pub fn per_seat_bonus_credits(slug: &str) -> i64 {
    match slug {
        "pro" => 500,
        "scale" => 1000,
        _ => 0,
    }
}

pub fn allows_overage(slug: &str) -> bool {
    slug == "pro" || slug == "scale"
}

pub fn month_start() -> NaiveDate {
    let now = Utc::now().date_naive();
    NaiveDate::from_ymd_opt(now.year(), now.month(), 1).unwrap_or(now)
}

pub fn month_end() -> DateTime<Utc> {
    let start = month_start();
    let (year, month) = if start.month() == 12 {
        (start.year() + 1, 1)
    } else {
        (start.year(), start.month() + 1)
    };
    let next = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(start);
    Utc.from_utc_datetime(&next.and_hms_opt(0, 0, 0).unwrap_or_default())
}

fn build_status(
    entitlement: &Entitlement,
    mode: Mode,
    allowance: i64,
    used: i64,
    period_end: DateTime<Utc>,
) -> QuotaStatus {
    let remaining = (allowance - used).max(0);
    let overage = (used - allowance).max(0);
    let allow_overage = allows_overage(&entitlement.plan_slug);
    QuotaStatus {
        plan_slug: entitlement.plan_slug.clone(),
        mode,
        allowance_tokens: allowance,
        used_tokens: used,
        remaining_tokens: remaining,
        overage_tokens: overage,
        allow_overage,
        blocked: !allow_overage && used >= allowance,
        period_end,
    }
}
