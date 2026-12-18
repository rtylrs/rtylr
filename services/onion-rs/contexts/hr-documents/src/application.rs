use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Document, DocumentError, DocumentInput};

#[async_trait]
pub trait DocumentRepository: Send + Sync {
    async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Document>, DocumentError>;
    async fn create(&self, business_id: i64, input: &DocumentInput) -> Result<i64, DocumentError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), DocumentError>;
}

#[async_trait]
pub trait DocumentsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct DocumentsService {
    repository: Arc<dyn DocumentRepository>,
    tenant: Arc<dyn DocumentsTenantResolver>,
}

impl DocumentsService {
    pub fn new(
        repository: Arc<dyn DocumentRepository>,
        tenant: Arc<dyn DocumentsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Document>, DocumentError> {
        self.repository
            .list_paginated(business_id, limit, offset)
            .await
    }

    pub async fn create(
        &self,
        business_id: i64,
        input: &DocumentInput,
    ) -> Result<i64, DocumentError> {
        self.repository.create(business_id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), DocumentError> {
        self.repository.delete(business_id, id).await
    }
}
