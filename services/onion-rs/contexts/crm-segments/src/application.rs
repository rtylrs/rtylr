use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    Segment, SegmentCustomer, SegmentDetail, SegmentError, SegmentInput, SegmentUpdateInput,
};

#[async_trait]
pub trait SegmentRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Segment>, SegmentError>;
    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Segment, SegmentError>;
    async fn create(&self, input: &SegmentInput) -> Result<i64, SegmentError>;
    async fn update(&self, input: &SegmentUpdateInput) -> Result<(), SegmentError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), SegmentError>;
    async fn list_customers(
        &self,
        business_id: i64,
        filters: &[u8],
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<SegmentCustomer>, i64), SegmentError>;
}

pub struct SegmentsService {
    repository: Arc<dyn SegmentRepository>,
    tenant: Arc<dyn TenantResolver>,
}

pub type SegmentService = SegmentsService;
pub type SegmentTenantResolver = TenantResolver;

impl SegmentsService {
    pub fn new(repository: Arc<dyn SegmentRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Segment>, SegmentError> {
        self.repository.list(business_id).await
    }

    pub async fn get(&self, business_id: i64, id: i64) -> Result<Segment, SegmentError> {
        self.repository.get_by_id(business_id, id).await
    }

    pub async fn create(&self, input: &SegmentInput) -> Result<i64, SegmentError> {
        self.repository.create(input).await
    }

    pub async fn update(&self, input: &SegmentUpdateInput) -> Result<(), SegmentError> {
        self.repository.update(input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), SegmentError> {
        self.repository.delete(business_id, id).await
    }

    pub async fn get_detail(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<SegmentDetail, SegmentError> {
        let segment = self.get(business_id, id).await?;
        let (customers, _) = self
            .repository
            .list_customers(business_id, &segment.filters, 1, 50)
            .await?;
        Ok(SegmentDetail { segment, customers })
    }

    pub async fn get_customers(
        &self,
        business_id: i64,
        id: i64,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<SegmentCustomer>, i64), SegmentError> {
        let segment = self.get(business_id, id).await?;
        self.repository
            .list_customers(business_id, &segment.filters, page, page_size)
            .await
    }
}
