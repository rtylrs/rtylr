use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{validate_create_input, CashMovement, CreateCashMovementInput};

#[async_trait]
pub trait CashMovementRepository: Send + Sync {
    async fn list_by_session(
        &self,
        business_id: i64,
        session_id: i64,
    ) -> Result<Vec<CashMovement>, String>;
    async fn create(&self, input: &CreateCashMovementInput) -> Result<i64, String>;
}

#[async_trait]
pub trait CashMovementsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct CashMovementsService {
    repository: Arc<dyn CashMovementRepository>,
    tenant: Arc<dyn CashMovementsTenantResolver>,
}

impl CashMovementsService {
    pub fn new(
        repository: Arc<dyn CashMovementRepository>,
        tenant: Arc<dyn CashMovementsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_by_session(
        &self,
        business_id: i64,
        session_id: i64,
    ) -> Result<Vec<CashMovement>, String> {
        self.repository
            .list_by_session(business_id, session_id)
            .await
    }

    async fn create(&self, mut input: CreateCashMovementInput, kind: &str) -> Result<i64, String> {
        input.movement_type = kind.to_string();
        validate_create_input(&input)?;
        self.repository.create(&input).await
    }

    pub async fn cash_drop(&self, input: CreateCashMovementInput) -> Result<i64, String> {
        self.create(input, "drop").await
    }

    pub async fn cash_pickup(&self, input: CreateCashMovementInput) -> Result<i64, String> {
        self.create(input, "pickup").await
    }

    pub async fn cash_adjust(&self, input: CreateCashMovementInput) -> Result<i64, String> {
        self.create(input, "adjustment").await
    }
}
