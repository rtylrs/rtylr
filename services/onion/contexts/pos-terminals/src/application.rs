use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    validate_terminal_input, validate_terminal_update_input, Terminal, TerminalError,
    TerminalInput, TerminalUpdateInput,
};

#[async_trait]
pub trait TerminalRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Terminal>, TerminalError>;
    async fn create(&self, input: &TerminalInput) -> Result<i64, TerminalError>;
    async fn update(&self, input: &TerminalUpdateInput) -> Result<(), TerminalError>;
    async fn heartbeat(&self, terminal_id: i64, business_id: i64) -> Result<(), TerminalError>;
}

pub struct TerminalsService {
    repository: Arc<dyn TerminalRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl TerminalsService {
    pub fn new(repository: Arc<dyn TerminalRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Terminal>, TerminalError> {
        self.repository.list(business_id).await
    }

    pub async fn create(&self, input: &TerminalInput) -> Result<i64, TerminalError> {
        validate_terminal_input(input).map_err(TerminalError::Validation)?;
        self.repository.create(input).await
    }

    pub async fn update(&self, input: &TerminalUpdateInput) -> Result<(), TerminalError> {
        validate_terminal_update_input(input).map_err(TerminalError::Validation)?;
        self.repository.update(input).await
    }

    pub async fn heartbeat(&self, terminal_id: i64, business_id: i64) -> Result<(), TerminalError> {
        self.repository.heartbeat(terminal_id, business_id).await
    }
}
