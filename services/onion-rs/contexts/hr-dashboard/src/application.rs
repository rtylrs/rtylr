use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{DashboardStats, DashboardWidget, DashboardWidgetInput};

#[async_trait]
pub trait DashboardRepository: Send + Sync {
    async fn load_stats(&self, business_id: i64) -> Result<DashboardStats, String>;
    async fn get_widgets(&self, business_id: i64) -> Result<Vec<DashboardWidget>, String>;
    async fn upsert_widgets(
        &self,
        business_id: i64,
        widgets: &[DashboardWidgetInput],
    ) -> Result<(), String>;
}

#[async_trait]
pub trait HrDashboardTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct HrDashboardService {
    repository: Arc<dyn DashboardRepository>,
    tenant: Arc<dyn HrDashboardTenantResolver>,
}

impl HrDashboardService {
    pub fn new(
        repository: Arc<dyn DashboardRepository>,
        tenant: Arc<dyn HrDashboardTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn load_stats(&self, business_id: i64) -> Result<DashboardStats, String> {
        self.repository.load_stats(business_id).await
    }

    pub async fn get_widgets(&self, business_id: i64) -> Result<Vec<DashboardWidget>, String> {
        self.repository.get_widgets(business_id).await
    }

    pub async fn upsert_widgets(
        &self,
        business_id: i64,
        widgets: &[DashboardWidgetInput],
    ) -> Result<(), String> {
        self.repository.upsert_widgets(business_id, widgets).await
    }
}
