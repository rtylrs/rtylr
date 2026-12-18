use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::TimesheetEntry;

#[async_trait]
pub trait TimesheetRepository: Send + Sync {
    async fn get_timesheets(
        &self,
        business_id: i64,
        week_start: &str,
    ) -> Result<Vec<TimesheetEntry>, String>;
}

#[async_trait]
pub trait TimesheetsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct TimesheetsService {
    repository: Arc<dyn TimesheetRepository>,
    tenant: Arc<dyn TimesheetsTenantResolver>,
}

impl TimesheetsService {
    pub fn new(
        repository: Arc<dyn TimesheetRepository>,
        tenant: Arc<dyn TimesheetsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_timesheets(
        &self,
        business_id: i64,
        week_start: &str,
    ) -> Result<Vec<TimesheetEntry>, String> {
        self.repository
            .get_timesheets(business_id, week_start)
            .await
    }
}
