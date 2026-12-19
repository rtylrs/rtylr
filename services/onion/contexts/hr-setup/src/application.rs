use std::sync::Arc;

use onion_hr_core::application::CoreService;
use onion_platform::tenant::TenantResolver;

use crate::domain::{is_valid_step_key, HrConfigState, SetupStep};

#[async_trait::async_trait]
pub trait SetupRepository: Send + Sync {
    async fn list_setup_steps(&self, business_id: i64) -> Result<Vec<SetupStep>, String>;
    async fn upsert_setup_step(
        &self,
        business_id: i64,
        step_key: &str,
        completed_at: chrono::NaiveDateTime,
    ) -> Result<(), String>;
    async fn get_hr_config_state(&self, business_id: i64) -> Result<Option<HrConfigState>, String>;
    async fn upsert_hr_config_state(
        &self,
        business_id: i64,
        setup_completed_at: Option<chrono::NaiveDateTime>,
    ) -> Result<HrConfigState, String>;
    async fn get_payroll_period(&self, business_id: i64) -> Result<Option<String>, String>;
}

pub struct SetupService {
    repository: Arc<dyn SetupRepository>,
    tenant: Arc<dyn TenantResolver>,
    core: Option<Arc<CoreService>>,
}

impl SetupService {
    pub fn new(repository: Arc<dyn SetupRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            core: None,
        }
    }

    pub fn with_core(mut self, core: Arc<CoreService>) -> Self {
        self.core = Some(core);
        self
    }

    pub fn core(&self) -> Option<&Arc<CoreService>> {
        self.core.as_ref()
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

    pub async fn get_config_state(
        &self,
        business_id: i64,
    ) -> Result<Option<HrConfigState>, String> {
        self.repository.get_hr_config_state(business_id).await
    }

    pub async fn upsert_config_state(
        &self,
        business_id: i64,
        setup_completed_at: Option<chrono::NaiveDateTime>,
    ) -> Result<HrConfigState, String> {
        self.repository
            .upsert_hr_config_state(business_id, setup_completed_at)
            .await
    }

    pub async fn get_payroll_period(&self, business_id: i64) -> Result<Option<String>, String> {
        self.repository.get_payroll_period(business_id).await
    }
}
