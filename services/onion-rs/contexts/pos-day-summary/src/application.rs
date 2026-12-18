use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::DaySummary;

#[async_trait]
pub trait DaySummaryRepository: Send + Sync {
    async fn get_day_summary(&self, business_id: i64, date: &str) -> Result<DaySummary, String>;
}

#[async_trait]
pub trait DaySummaryTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct DaySummaryService {
    repository: Arc<dyn DaySummaryRepository>,
    tenant: Arc<dyn DaySummaryTenantResolver>,
}

impl DaySummaryService {
    pub fn new(
        repository: Arc<dyn DaySummaryRepository>,
        tenant: Arc<dyn DaySummaryTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_day_summary(
        &self,
        business_id: i64,
        date: &str,
    ) -> Result<DaySummary, String> {
        self.repository.get_day_summary(business_id, date).await
    }
}
