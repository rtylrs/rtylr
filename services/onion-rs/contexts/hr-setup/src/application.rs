use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::is_valid_step_key;

#[async_trait]
pub trait SetupRepository: Send + Sync {
    async fn upsert_setup_step(
        &self,
        business_id: i64,
        step_key: &str,
        completed_at: chrono::NaiveDateTime,
    ) -> Result<(), String>;
}

#[async_trait]
pub trait SetupTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct SetupService {
    repository: Arc<dyn SetupRepository>,
    tenant: Arc<dyn SetupTenantResolver>,
}

impl SetupService {
    pub fn new(repository: Arc<dyn SetupRepository>, tenant: Arc<dyn SetupTenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn complete_setup_step(
        &self,
        business_id: i64,
        step_key: &str,
    ) -> Result<(), String> {
        if !is_valid_step_key(step_key) {
            return Err("invalid setup step key".to_string());
        }
        let now = chrono::Utc::now().naive_utc();
        self.repository
            .upsert_setup_step(business_id, step_key, now)
            .await
    }
}
