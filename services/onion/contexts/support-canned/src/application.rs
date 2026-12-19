use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{CannedResponse, CannedResponseInput};

#[async_trait]
pub trait CannedResponseRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<CannedResponse>, String>;
    async fn create(&self, input: &CannedResponseInput) -> Result<i64, String>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &CannedResponseInput,
    ) -> Result<(), String>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), String>;
}

pub struct SupportCannedService {
    repository: Arc<dyn CannedResponseRepository>,
}

impl SupportCannedService {
    pub fn new(repository: Arc<dyn CannedResponseRepository>) -> Self {
        Self { repository }
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<CannedResponse>, String> {
        self.repository.list(business_id).await
    }

    pub async fn create(&self, input: &CannedResponseInput) -> Result<i64, String> {
        self.repository.create(input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &CannedResponseInput,
    ) -> Result<(), String> {
        self.repository.update(business_id, id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), String> {
        self.repository.delete(business_id, id).await
    }
}
