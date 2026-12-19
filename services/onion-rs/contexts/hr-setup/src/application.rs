use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{is_valid_step_key, SetupStep};

#[async_trait]
pub trait SetupRepository: Send + Sync {
    async fn list_setup_steps(&self, business_id: i64) -> Result<Vec<SetupStep>, String>;
    async fn upsert_setup_step(
        &self,
        business_id: i64,
        step_key: &str,
        completed_at: chrono::NaiveDateTime,
    ) -> Result<(), String>;
}

pub struct SetupService {
    repository: Arc<dyn SetupRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl SetupService {
    pub fn new(repository: Arc<dyn SetupRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_setup_status(
        &self,
        business_id: i64,
    ) -> Result<(Vec<SetupStep>, bool), String> {
        let steps = self.repository.list_setup_steps(business_id).await?;
        let completed = steps
            .iter()
            .filter(|step| step.completed_at.is_some())
            .count();
        let is_complete = completed >= crate::domain::VALID_STEP_KEYS.len();
        Ok((steps, is_complete))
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
