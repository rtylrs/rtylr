use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Template, TemplateError, TemplateInput, TemplateUpdateInput};

#[async_trait]
pub trait TemplateRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Template>, TemplateError>;
    async fn create(&self, input: &TemplateInput) -> Result<i64, TemplateError>;
    async fn update(&self, input: &TemplateUpdateInput) -> Result<(), TemplateError>;
    async fn delete(&self, business_id: i64, template_id: i64) -> Result<(), TemplateError>;
}

#[async_trait]
pub trait TemplatesTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct TemplatesService {
    repository: Arc<dyn TemplateRepository>,
    tenant: Arc<dyn TemplatesTenantResolver>,
}

impl TemplatesService {
    pub fn new(
        repository: Arc<dyn TemplateRepository>,
        tenant: Arc<dyn TemplatesTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Template>, TemplateError> {
        self.repository.list(business_id).await
    }

    pub async fn create(&self, input: &TemplateInput) -> Result<i64, TemplateError> {
        self.repository.create(input).await
    }

    pub async fn update(&self, input: &TemplateUpdateInput) -> Result<(), TemplateError> {
        self.repository.update(input).await
    }

    pub async fn delete(&self, business_id: i64, template_id: i64) -> Result<(), TemplateError> {
        self.repository.delete(business_id, template_id).await
    }
}
