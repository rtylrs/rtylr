use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::tenant::TenantResolver;

use crate::domain::WorkScheduleRecord;

#[async_trait]
pub trait WorkScheduleRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<WorkScheduleRecord>, String>;
    async fn count(&self, business_id: i64) -> Result<i64, String>;
    async fn create(
        &self,
        business_id: i64,
        record: &WorkScheduleRecord,
    ) -> Result<WorkScheduleRecord, String>;
    async fn update(
        &self,
        business_id: i64,
        record: &WorkScheduleRecord,
    ) -> Result<WorkScheduleRecord, String>;
}

pub struct WorkScheduleService {
    repository: Arc<dyn WorkScheduleRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl WorkScheduleService {
    pub fn new(
        repository: Arc<dyn WorkScheduleRepository>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<WorkScheduleRecord>, String> {
        self.repository.list(business_id, limit, offset).await
    }

    pub async fn count(&self, business_id: i64) -> Result<i64, String> {
        self.repository.count(business_id).await
    }

    pub async fn create(
        &self,
        business_id: i64,
        record: &WorkScheduleRecord,
    ) -> Result<WorkScheduleRecord, String> {
        self.repository.create(business_id, record).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        record: &WorkScheduleRecord,
    ) -> Result<WorkScheduleRecord, String> {
        self.repository.update(business_id, record).await
    }
}
