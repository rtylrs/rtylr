use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Brand, BrandInput};

pub const DEFAULT_LIST_LIMIT: i64 = 20;
pub const MAX_LIST_LIMIT: i64 = 100;

#[derive(Debug, Clone, Default)]
pub struct BrandPage {
    pub brands: Vec<Brand>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[async_trait]
pub trait BrandRepository: Send + Sync {
    async fn list_brands(&self, business_id: i64) -> Result<Vec<Brand>, String>;
    async fn list_brands_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Brand>, String>;
    async fn count_brands(&self, business_id: i64) -> Result<i64, String>;
    async fn create_brand(&self, business_id: i64, input: &BrandInput) -> Result<i64, String>;
    async fn update_brand(
        &self,
        business_id: i64,
        id: i64,
        input: &BrandInput,
    ) -> Result<(), String>;
    async fn delete_brand(&self, business_id: i64, id: i64) -> Result<(), String>;
}

pub trait BrandCacheInvalidator: Send + Sync {
    fn invalidate(&self, patterns: &[String]);
}

pub struct BrandService {
    repository: Arc<dyn BrandRepository>,
    tenant: Arc<dyn TenantResolver>,
    cache_invalidator: Option<Arc<dyn BrandCacheInvalidator>>,
}

impl BrandService {
    pub fn new(repository: Arc<dyn BrandRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            cache_invalidator: None,
        }
    }

    pub fn with_cache_invalidator(mut self, invalidator: Arc<dyn BrandCacheInvalidator>) -> Self {
        self.cache_invalidator = Some(invalidator);
        self
    }

    pub fn cache_key(business_id: i64) -> String {
        format!("brands:{business_id}|domain=v2")
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_brands(&self, business_id: i64) -> Result<Vec<Brand>, String> {
        self.repository.list_brands(business_id).await
    }

    pub async fn list_brands_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Brand>, String> {
        let (normalized_limit, normalized_offset) =
            normalize_list_bounds(i64::from(limit), i64::from(offset));
        self.repository
            .list_brands_paginated(business_id, normalized_limit, normalized_offset)
            .await
    }

    pub async fn list_brands_page(
        &self,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<BrandPage, String> {
        let (normalized_limit, normalized_offset) = normalize_list_bounds(limit, offset);
        let (brands, total) = tokio::try_join!(
            self.repository
                .list_brands_paginated(business_id, normalized_limit, normalized_offset),
            self.repository.count_brands(business_id),
        )?;
        Ok(BrandPage {
            brands,
            total,
            limit: i64::from(normalized_limit),
            offset: i64::from(normalized_offset),
        })
    }

    pub async fn create_brand(&self, business_id: i64, input: &BrandInput) -> Result<i64, String> {
        let id = self.repository.create_brand(business_id, input).await?;
        self.invalidate_cache(business_id);
        Ok(id)
    }

    pub async fn update_brand(
        &self,
        business_id: i64,
        id: i64,
        input: &BrandInput,
    ) -> Result<(), String> {
        self.repository.update_brand(business_id, id, input).await?;
        self.invalidate_cache(business_id);
        Ok(())
    }

    pub async fn delete_brand(&self, business_id: i64, id: i64) -> Result<(), String> {
        self.repository.delete_brand(business_id, id).await?;
        self.invalidate_cache(business_id);
        Ok(())
    }

    fn invalidate_cache(&self, business_id: i64) {
        if let Some(invalidator) = &self.cache_invalidator {
            invalidator.invalidate(&[Self::cache_key(business_id)]);
        }
    }
}

pub fn normalize_list_bounds(limit: i64, offset: i64) -> (i32, i32) {
    let mut limit = limit;
    if limit <= 0 {
        limit = DEFAULT_LIST_LIMIT;
    }
    if limit > MAX_LIST_LIMIT {
        limit = MAX_LIST_LIMIT;
    }
    let mut offset = offset;
    if offset < 0 {
        offset = 0;
    }
    if offset > i64::from(i32::MAX) {
        offset = i64::from(i32::MAX);
    }
    (limit as i32, offset as i32)
}
