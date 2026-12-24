use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::DashboardStats;

#[async_trait]
pub trait DashboardRepository: Send + Sync {
    async fn get_dashboard_stats(&self, business_id: i64) -> Result<DashboardStats, String>;
}

pub struct DashboardService {
    repository: Arc<dyn DashboardRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl DashboardService {
    pub fn new(repository: Arc<dyn DashboardRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_dashboard_stats(&self, business_id: i64) -> Result<DashboardStats, String> {
        self.repository.get_dashboard_stats(business_id).await
    }
}
