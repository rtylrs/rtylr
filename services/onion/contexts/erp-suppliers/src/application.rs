use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Supplier, SupplierInput};

pub const DEFAULT_PAGE_SIZE: i64 = 50;
pub const MAX_PAGE_SIZE: i64 = 500;

#[async_trait]
pub trait SupplierRepository: Send + Sync {
    async fn list_suppliers(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<Supplier>, bool), String>;
    async fn get_supplier_by_id(&self, business_id: i64, id: i64) -> Result<Supplier, String>;
    async fn create_supplier(&self, business_id: i64, input: &SupplierInput)
        -> Result<i64, String>;
    async fn update_supplier(
        &self,
        business_id: i64,
        id: i64,
        input: &SupplierInput,
    ) -> Result<(), String>;
    async fn delete_supplier(&self, business_id: i64, id: i64) -> Result<(), String>;
}

pub trait SupplierCacheInvalidator: Send + Sync {
    fn invalidate(&self, patterns: &[String]);
}

pub struct SupplierService {
    repository: Arc<dyn SupplierRepository>,
    tenant: Arc<dyn TenantResolver>,
    cache_invalidator: Option<Arc<dyn SupplierCacheInvalidator>>,
}

impl SupplierService {
    pub fn new(repository: Arc<dyn SupplierRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            cache_invalidator: None,
        }
    }

    pub fn with_cache_invalidator(
        mut self,
        invalidator: Arc<dyn SupplierCacheInvalidator>,
    ) -> Self {
        self.cache_invalidator = Some(invalidator);
        self
    }

    pub fn cache_scope_pattern(business_id: i64) -> String {
        format!("*suppliers:{business_id}*")
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_suppliers(
        &self,
        business_id: i64,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<Supplier>, bool), String> {
        let (limit, offset) = paginate_suppliers(page, page_size);
        self.repository
            .list_suppliers(business_id, limit, offset)
            .await
    }

    pub async fn get_supplier_by_id(&self, business_id: i64, id: i64) -> Result<Supplier, String> {
        self.repository.get_supplier_by_id(business_id, id).await
    }

    pub async fn create_supplier(
        &self,
        business_id: i64,
        input: &SupplierInput,
    ) -> Result<i64, String> {
        let id = self.repository.create_supplier(business_id, input).await?;
        self.invalidate_cache(business_id);
        Ok(id)
    }

    pub async fn update_supplier(
        &self,
        business_id: i64,
        id: i64,
        input: &SupplierInput,
    ) -> Result<(), String> {
        self.repository.get_supplier_by_id(business_id, id).await?;
        self.repository
            .update_supplier(business_id, id, input)
            .await?;
        self.invalidate_cache(business_id);
        Ok(())
    }

    pub async fn delete_supplier(&self, business_id: i64, id: i64) -> Result<(), String> {
        self.repository.get_supplier_by_id(business_id, id).await?;
        self.repository.delete_supplier(business_id, id).await?;
        self.invalidate_cache(business_id);
        Ok(())
    }

    fn invalidate_cache(&self, business_id: i64) {
        if let Some(invalidator) = &self.cache_invalidator {
            invalidator.invalidate(&[Self::cache_scope_pattern(business_id)]);
        }
    }
}

pub fn paginate_suppliers(page: i64, page_size: i64) -> (i32, i32) {
    let mut page = page;
    if page < 1 {
        page = 1;
    }
    let mut page_size = page_size;
    if page_size < 1 {
        page_size = DEFAULT_PAGE_SIZE;
    }
    if page_size > MAX_PAGE_SIZE {
        page_size = MAX_PAGE_SIZE;
    }
    (page_size as i32, ((page - 1) * page_size) as i32)
}
