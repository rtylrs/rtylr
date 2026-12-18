use std::sync::Arc;

use crate::domain::{KdsError, KdsOrder, UpdateItemStatusInput};
use async_trait::async_trait;

#[async_trait]
pub trait KdsRepository: Send + Sync {
    async fn list_active_orders(&self, business_id: i64) -> Result<Vec<KdsOrder>, KdsError>;
    async fn update_item_status(&self, input: &UpdateItemStatusInput) -> Result<i64, KdsError>;
}

#[async_trait]
pub trait KdsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct KdsService {
    repository: Arc<dyn KdsRepository>,
    tenant: Arc<dyn KdsTenantResolver>,
}

impl KdsService {
    pub fn new(repository: Arc<dyn KdsRepository>, tenant: Arc<dyn KdsTenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_active_orders(&self, business_id: i64) -> Result<Vec<KdsOrder>, KdsError> {
        self.repository.list_active_orders(business_id).await
    }

    pub async fn update_item_status(&self, input: &UpdateItemStatusInput) -> Result<i64, KdsError> {
        self.repository.update_item_status(input).await
    }
}
