use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Datelike, Local, NaiveDateTime};

use crate::domain::{DashboardData, DashboardTotals};

#[async_trait]
pub trait DashboardRepository: Send + Sync {
    async fn totals(
        &self,
        business_id: i64,
        start_of_month: NaiveDateTime,
        start_of_day: NaiveDateTime,
        end_of_day: NaiveDateTime,
    ) -> Result<DashboardTotals, String>;
}

pub struct BookingDashboardService {
    repository: Arc<dyn DashboardRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl BookingDashboardService {
    pub fn new(repository: Arc<dyn DashboardRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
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

        let totals = self
            .repository
            .totals(business_id, start_of_month, start_of_day, end_of_day)
            .await?;

        let mut cancellation_rate = 0.0;
        if totals.month > 0 {
            cancellation_rate = totals.month_cancelled as f64 / totals.month as f64 * 100.0;
        }
        Ok(DashboardData {
            today_count: totals.today,
            upcoming_count: totals.upcoming,
            cancellation_rate,
            revenue: totals.month_revenue,
        })
    }
}
