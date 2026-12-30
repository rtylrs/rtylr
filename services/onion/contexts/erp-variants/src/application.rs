use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Variant, VariantChange, VariantError, VariantInput};

pub const DEFAULT_VARIANT_LIMIT: i64 = 50;
pub const MAX_VARIANT_LIMIT: i64 = 500;

#[derive(Debug, Clone, Default)]
pub struct VariantPage {
    pub items: Vec<Variant>,
    pub has_more: bool,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[async_trait]
pub trait VariantRepository: Send + Sync {
    async fn list_variants_page(
        &self,
        business_id: i64,
        product_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Variant>, bool, i64), VariantError>;
    async fn create_variant(
        &self,
        business_id: i64,
        input: &VariantInput,
    ) -> Result<i64, VariantError>;
    async fn update_variant(
        &self,
        business_id: i64,
        id: i64,
        change: &VariantChange,
    ) -> Result<(), VariantError>;
    async fn delete_variant(&self, business_id: i64, id: i64) -> Result<(), VariantError>;
}

pub struct VariantService {
    repository: Arc<dyn VariantRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl VariantService {
    pub fn new(repository: Arc<dyn VariantRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_variants_page(
        &self,
        business_id: i64,
        product_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<VariantPage, VariantError> {
        let (page_size, page_offset) = paginate_variants(offset, limit);
        let (items, has_more, total) = self
            .repository
            .list_variants_page(business_id, product_id, page_size, page_offset)
            .await?;
        Ok(VariantPage {
            items,
            has_more,
            total,
            limit: page_size,
            offset: page_offset,
        })
    }

    pub async fn list_variants(
        &self,
        business_id: i64,
        product_id: i64,
    ) -> Result<Vec<Variant>, VariantError> {
        let page = self
            .list_variants_page(business_id, product_id, 100, 0)
            .await?;
        Ok(page.items)
    }

    pub async fn create_variant(
        &self,
        business_id: i64,
        input: &VariantInput,
    ) -> Result<i64, VariantError> {
        self.repository.create_variant(business_id, input).await
    }

    pub async fn update_variant(
        &self,
        business_id: i64,
        id: i64,
        change: &VariantChange,
    ) -> Result<(), VariantError> {
        self.repository
            .update_variant(business_id, id, change)
            .await
    }

    pub async fn delete_variant(&self, business_id: i64, id: i64) -> Result<(), VariantError> {
        self.repository.delete_variant(business_id, id).await
    }
}

pub fn paginate_variants(offset: i64, limit: i64) -> (i64, i64) {
    let page_offset = if offset < 0 { 0 } else { offset };
    let mut page_size = limit;
    if page_size < 1 {
        page_size = DEFAULT_VARIANT_LIMIT;
    }
    if page_size > MAX_VARIANT_LIMIT {
        page_size = MAX_VARIANT_LIMIT;
    }
    (page_size, page_offset)
}
