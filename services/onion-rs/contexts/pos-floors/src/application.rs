use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Floor, FloorInput, FloorUpdateInput};

#[async_trait]
pub trait FloorRepository: Send + Sync {
    async fn list(&self, business_id: i64, branch_id: i64) -> Result<Vec<Floor>, String>;
    async fn create(&self, input: &FloorInput) -> Result<i64, String>;
    async fn update(&self, input: &FloorUpdateInput) -> Result<(), String>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), String>;
}

#[async_trait]
pub trait FloorsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct FloorsService {
    repository: Arc<dyn FloorRepository>,
    tenant: Arc<dyn FloorsTenantResolver>,
}

impl FloorsService {
    pub fn new(
        repository: Arc<dyn FloorRepository>,
        tenant: Arc<dyn FloorsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64, branch_id: i64) -> Result<Vec<Floor>, String> {
        self.repository.list(business_id, branch_id).await
    }

    pub async fn create(&self, input: &FloorInput) -> Result<i64, String> {
        if input.business_id == 0 {
            return Err("business id is required".to_string());
        }
        if input.branch_id == 0 {
            return Err("branch id is required".to_string());
        }
        if input.name.is_empty() {
            return Err("floor name is required".to_string());
        }
        if input.sort_order < 0 {
            return Err("sort order cannot be negative".to_string());
        }
        self.repository.create(input).await
    }

    pub async fn update(&self, input: &FloorUpdateInput) -> Result<(), String> {
        if input.id == 0 {
            return Err("floor id is required".to_string());
        }
        if input.business_id == 0 {
            return Err("business id is required".to_string());
        }
        if input.name.is_empty() {
            return Err("floor name is required".to_string());
        }
        self.repository.update(input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), String> {
        self.repository.delete(business_id, id).await
    }
}
