use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::ActivityPage;

#[async_trait]
pub trait ActivityRepository: Send + Sync {
    async fn list_activity(
        &self,
        business_id: i64,
        app: &str,
        limit: i32,
        offset: i32,
    ) -> Result<ActivityPage, String>;
}

#[async_trait]
pub trait TenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct ActivityService {
    repository: Arc<dyn ActivityRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl ActivityService {
    pub fn new(repository: Arc<dyn ActivityRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_activity(
        &self,
        business_id: i64,
        app: &str,
        limit: i32,
        offset: i32,
    ) -> Result<ActivityPage, String> {
        self.repository
            .list_activity(business_id, app, limit, offset)
            .await
    }
}
