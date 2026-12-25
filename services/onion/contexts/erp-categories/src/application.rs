use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Category, CategoryInput};

pub const DEFAULT_LIST_LIMIT: i64 = 20;
pub const MAX_LIST_LIMIT: i64 = 100;

#[derive(Debug, Clone, Default)]
pub struct CategoryPage {
    pub categories: Vec<Category>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

/// Why a category write did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CategoryWriteError {
    /// No category with this id in the caller's business.
    NotFound,
    /// Another category of the business already has this name.
    NameTaken,
    /// A reorder did not name every category of the business exactly once:
    /// one was added or deleted since the list was loaded.
    ListChanged,
    Storage(String),
}

#[async_trait]
pub trait CategoryRepository: Send + Sync {
    async fn list_categories(&self, business_id: i64) -> Result<Vec<Category>, String>;
    async fn list_categories_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Category>, String>;
    async fn count_categories(&self, business_id: i64) -> Result<i64, String>;
    async fn create_category(
        &self,
        business_id: i64,
        input: &CategoryInput,
    ) -> Result<i64, CategoryWriteError>;
    async fn update_category(
        &self,
        business_id: i64,
        id: i64,
        input: &CategoryInput,
    ) -> Result<(), CategoryWriteError>;
    /// Removes the category and leaves its products uncategorised.
    async fn delete_category(&self, business_id: i64, id: i64) -> Result<(), CategoryWriteError>;
    /// Puts the business's categories in the order of `ids`, which must name
    /// each of them exactly once.
    async fn reorder_categories(
        &self,
        business_id: i64,
        ids: &[i64],
    ) -> Result<(), CategoryWriteError>;
}

pub trait CategoryCacheInvalidator: Send + Sync {
    fn invalidate(&self, patterns: &[String]);
}

pub struct CategoryService {
    repository: Arc<dyn CategoryRepository>,
    tenant: Arc<dyn TenantResolver>,
    cache_invalidator: Option<Arc<dyn CategoryCacheInvalidator>>,
}

impl CategoryService {
    pub fn new(repository: Arc<dyn CategoryRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            cache_invalidator: None,
        }
    }

    pub fn with_cache_invalidator(
        mut self,
        invalidator: Arc<dyn CategoryCacheInvalidator>,
    ) -> Self {
        self.cache_invalidator = Some(invalidator);
        self
    }

    pub fn cache_key(business_id: i64) -> String {
        format!("categories:{business_id}|domain=v2")
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_categories(&self, business_id: i64) -> Result<Vec<Category>, String> {
        self.repository.list_categories(business_id).await
    }

    pub async fn list_categories_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Category>, String> {
        let (normalized_limit, normalized_offset) =
            normalize_list_bounds(i64::from(limit), i64::from(offset));
        self.repository
            .list_categories_paginated(business_id, normalized_limit, normalized_offset)
            .await
    }

    pub async fn list_categories_page(
        &self,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<CategoryPage, String> {
        let (normalized_limit, normalized_offset) = normalize_list_bounds(limit, offset);
        let (categories, total) = tokio::try_join!(
            self.repository.list_categories_paginated(
                business_id,
                normalized_limit,
                normalized_offset
            ),
            self.repository.count_categories(business_id),
        )?;
        Ok(CategoryPage {
            categories,
            total,
            limit: i64::from(normalized_limit),
            offset: i64::from(normalized_offset),
        })
    }

    pub async fn create_category(
        &self,
        business_id: i64,
        input: &CategoryInput,
    ) -> Result<i64, CategoryWriteError> {
        let id = self.repository.create_category(business_id, input).await?;
        self.invalidate_cache(business_id);
        Ok(id)
    }

    pub async fn update_category(
        &self,
        business_id: i64,
        id: i64,
        input: &CategoryInput,
    ) -> Result<(), CategoryWriteError> {
        self.repository
            .update_category(business_id, id, input)
            .await?;
        self.invalidate_cache(business_id);
        Ok(())
    }

    pub async fn delete_category(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<(), CategoryWriteError> {
        self.repository.delete_category(business_id, id).await?;
        self.invalidate_cache(business_id);
        Ok(())
    }

    pub async fn reorder_categories(
        &self,
        business_id: i64,
        ids: &[i64],
    ) -> Result<(), CategoryWriteError> {
        self.repository.reorder_categories(business_id, ids).await?;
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
