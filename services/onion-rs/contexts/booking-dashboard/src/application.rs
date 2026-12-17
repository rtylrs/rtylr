use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Datelike, Local, NaiveDateTime};

use crate::domain::DashboardData;

#[async_trait]
pub trait DashboardRepository: Send + Sync {
    async fn count_appointments_today(
        &self,
        business_id: i64,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<i64, String>;
    async fn count_upcoming_appointments(
        &self,
        business_id: i64,
        start: NaiveDateTime,
    ) -> Result<i64, String>;
    async fn count_month_totals(
        &self,
        business_id: i64,
        start: NaiveDateTime,
    ) -> Result<(i64, i64), String>;
    async fn sum_month_revenue(
        &self,
        business_id: i64,
        start: NaiveDateTime,
    ) -> Result<f64, String>;
}

#[async_trait]
pub trait BookingDashboardTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct BookingDashboardService {
    repository: Arc<dyn DashboardRepository>,
    tenant: Arc<dyn BookingDashboardTenantResolver>,
}

impl BookingDashboardService {
    pub fn new(
        repository: Arc<dyn DashboardRepository>,
        tenant: Arc<dyn BookingDashboardTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_dashboard(&self, business_id: i64) -> Result<DashboardData, String> {
        let now = Local::now().naive_local();
        let start_of_day = now
            .date()
            .and_hms_opt(0, 0, 0)
            .ok_or_else(|| "invalid day boundary".to_string())?;
        let end_of_day = start_of_day + chrono::Duration::hours(24);
        let start_of_month = chrono::NaiveDate::from_ymd_opt(now.year(), now.month(), 1)
            .ok_or_else(|| "invalid month boundary".to_string())?
            .and_hms_opt(0, 0, 0)
            .ok_or_else(|| "invalid month boundary".to_string())?;

        let today_future =
            self.repository
                .count_appointments_today(business_id, start_of_day, end_of_day);
        let upcoming_future = self
            .repository
            .count_upcoming_appointments(business_id, end_of_day);
        let month_future = self
            .repository
            .count_month_totals(business_id, start_of_month);
        let revenue_future = self
            .repository
            .sum_month_revenue(business_id, start_of_month);
        let (today_count, upcoming_count, (total_month, cancelled_month), revenue) =
            tokio::try_join!(today_future, upcoming_future, month_future, revenue_future)?;

        let mut cancellation_rate = 0.0;
        if total_month > 0 {
            cancellation_rate = cancelled_month as f64 / total_month as f64 * 100.0;
        }
        Ok(DashboardData {
            today_count,
            upcoming_count,
            cancellation_rate,
            revenue,
        })
    }
}
