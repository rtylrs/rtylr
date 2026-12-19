use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{FeedbackInput, ListFilters};

#[async_trait]
pub trait FeedbackRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        filters: &ListFilters,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<crate::domain::Feedback>, i64), String>;
    async fn create(&self, input: &FeedbackInput) -> Result<i64, String>;
    async fn customer_exists_in_business(&self, business_id: i64, customer_id: i64) -> bool;
}

pub struct FeedbackService {
    repository: Arc<dyn FeedbackRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl FeedbackService {
    pub fn new(repository: Arc<dyn FeedbackRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(
        &self,
        business_id: i64,
        filters: &ListFilters,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<crate::domain::Feedback>, i64), String> {
        self.repository
            .list(business_id, filters, page, page_size)
            .await
    }

    pub async fn create(&self, input: &FeedbackInput) -> Result<i64, String> {
        self.repository.create(input).await
    }

    pub async fn customer_exists_in_business(&self, business_id: i64, customer_id: i64) -> bool {
        self.repository
            .customer_exists_in_business(business_id, customer_id)
            .await
    }
}
