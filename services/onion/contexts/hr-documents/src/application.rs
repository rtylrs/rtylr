use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    Document, DocumentError, DocumentInput, DocumentReader, LegacyCreateDocumentParams,
    LegacyDocumentError, LegacyDocumentRecord,
};

#[async_trait]
pub trait DocumentRepository: Send + Sync {
    async fn list_paginated(
        &self,
        business_id: i64,
        reader: DocumentReader,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Document>, DocumentError>;
    async fn create(&self, business_id: i64, input: &DocumentInput) -> Result<i64, DocumentError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), DocumentError>;
    async fn list_legacy_documents(
        &self,
        business_id: i64,
        reader: DocumentReader,
        employee_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<LegacyDocumentRecord>, i64), LegacyDocumentError>;
    async fn list_expiring_legacy_documents(
        &self,
        business_id: i64,
        reader: DocumentReader,
        days: i32,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<LegacyDocumentRecord>, i64), LegacyDocumentError>;
    async fn get_legacy_document(
        &self,
        business_id: i64,
        reader: DocumentReader,
        id: i64,
    ) -> Result<LegacyDocumentRecord, LegacyDocumentError>;
    async fn create_legacy_document(
        &self,
        business_id: i64,
        params: &LegacyCreateDocumentParams,
    ) -> Result<LegacyDocumentRecord, LegacyDocumentError>;
    async fn delete_legacy_document(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<(), LegacyDocumentError>;
}

pub struct DocumentsService {
    repository: Arc<dyn DocumentRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl DocumentsService {
    pub fn new(repository: Arc<dyn DocumentRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_paginated(
        &self,
        business_id: i64,
        reader: DocumentReader,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Document>, DocumentError> {
        self.repository
            .list_paginated(business_id, reader, limit, offset)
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

    pub async fn upload_legacy_document(
        &self,
        business_id: i64,
        params: &LegacyCreateDocumentParams,
    ) -> Result<LegacyDocumentRecord, LegacyDocumentError> {
        if params.storage_mode != "stored" && params.storage_mode != "linked" {
            return Err(LegacyDocumentError::StorageModeInvalid);
        }
        if params.storage_mode == "stored" && params.file_url.is_empty() {
            return Err(LegacyDocumentError::StorageModeInvalid);
        }
        if params.storage_mode == "linked" && params.external_url.is_empty() {
            return Err(LegacyDocumentError::StorageModeInvalid);
        }
        self.repository
            .create_legacy_document(business_id, params)
            .await
    }

    pub async fn list_legacy_documents(
        &self,
        business_id: i64,
        reader: DocumentReader,
        employee_id: i64,
        mut limit: i32,
        mut offset: i32,
    ) -> Result<(Vec<LegacyDocumentRecord>, i64), LegacyDocumentError> {
        if limit <= 0 {
            limit = 20;
        }
        if limit > 100 {
            limit = 100;
        }
        if offset < 0 {
            offset = 0;
        }
        self.repository
            .list_legacy_documents(business_id, reader, employee_id, limit, offset)
            .await
    }

    pub async fn list_expiring_legacy_documents(
        &self,
        business_id: i64,
        reader: DocumentReader,
        mut days: i32,
        mut limit: i32,
        mut offset: i32,
    ) -> Result<(Vec<LegacyDocumentRecord>, i64), LegacyDocumentError> {
        if days <= 0 {
            days = 30;
        }
        if limit <= 0 {
            limit = 20;
        }
        if limit > 100 {
            limit = 100;
        }
        if offset < 0 {
            offset = 0;
        }
        self.repository
            .list_expiring_legacy_documents(business_id, reader, days, limit, offset)
            .await
    }

    pub async fn get_legacy_document(
        &self,
        business_id: i64,
        reader: DocumentReader,
        id: i64,
    ) -> Result<LegacyDocumentRecord, LegacyDocumentError> {
        self.repository
            .get_legacy_document(business_id, reader, id)
            .await
    }

    pub async fn delete_legacy_document(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<(), LegacyDocumentError> {
        self.repository
            .delete_legacy_document(business_id, id)
            .await
    }
}
