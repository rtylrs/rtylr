use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::tenant::TenantResolver;

use crate::domain::KpiSummary;

#[async_trait]
pub trait KpiRepository: Send + Sync {
    async fn get_kpis(&self, business_id: i64) -> Result<KpiSummary, String>;
}

pub struct DashboardService {
    repository: Arc<dyn KpiRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl DashboardService {
    pub fn new(repository: Arc<dyn KpiRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_kpis(&self, business_id: i64) -> Result<KpiSummary, String> {
        self.repository.get_kpis(business_id).await
    }
}
