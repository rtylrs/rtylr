use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Table, TableError, TableInput, TableUpdateInput};

#[async_trait]
pub trait TableRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Table>, TableError>;
    async fn create(&self, input: &TableInput) -> Result<i64, TableError>;
    async fn update(&self, input: &TableUpdateInput) -> Result<(), TableError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), TableError>;
}

#[async_trait]
pub trait TablesTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct TablesService {
    repository: Arc<dyn TableRepository>,
    tenant: Arc<dyn TablesTenantResolver>,
}

impl TablesService {
    pub fn new(
        repository: Arc<dyn TableRepository>,
        tenant: Arc<dyn TablesTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Table>, TableError> {
        self.repository.list(business_id).await
    }

    pub async fn create(&self, input: &TableInput) -> Result<i64, TableError> {
        self.repository.create(input).await
    }

    pub async fn update(&self, input: &TableUpdateInput) -> Result<(), TableError> {
        self.repository.update(input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), TableError> {
        self.repository.delete(business_id, id).await
    }
}
