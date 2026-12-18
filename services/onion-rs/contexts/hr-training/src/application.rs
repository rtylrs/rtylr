use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{TrainingCourse, TrainingCourseInput};

#[async_trait]
pub trait TrainingRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<TrainingCourse>, String>;
    async fn create(&self, business_id: i64, input: &TrainingCourseInput) -> Result<i64, String>;
}

#[async_trait]
pub trait TrainingTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct TrainingService {
    repository: Arc<dyn TrainingRepository>,
    tenant: Arc<dyn TrainingTenantResolver>,
}

impl TrainingService {
    pub fn new(
        repository: Arc<dyn TrainingRepository>,
        tenant: Arc<dyn TrainingTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<TrainingCourse>, String> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        business_id: i64,
        input: &TrainingCourseInput,
    ) -> Result<i64, String> {
        self.repository.create(business_id, input).await
    }
}
