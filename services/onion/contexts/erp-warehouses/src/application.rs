use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Warehouse, WarehouseInput};

#[async_trait]
pub trait WarehouseRepository: Send + Sync {
    async fn list_warehouses(&self, business_id: i64) -> Result<Vec<Warehouse>, String>;
    async fn get_warehouse_by_id(&self, business_id: i64, id: i64) -> Result<Warehouse, String>;
    async fn count_warehouses(&self, business_id: i64, active_only: bool) -> Result<i64, String>;
    async fn create_warehouse(
        &self,
        business_id: i64,
        input: &WarehouseInput,
    ) -> Result<i64, String>;
    async fn update_warehouse(
        &self,
        business_id: i64,
        id: i64,
        input: &WarehouseInput,
    ) -> Result<(), String>;
    async fn delete_warehouse(&self, business_id: i64, id: i64) -> Result<(), String>;
}

pub trait WarehouseCacheInvalidator: Send + Sync {
    fn invalidate(&self, patterns: &[String]);
}

pub struct WarehouseService {
    repository: Arc<dyn WarehouseRepository>,
    tenant: Arc<dyn TenantResolver>,
    cache_invalidator: Option<Arc<dyn WarehouseCacheInvalidator>>,
}

impl WarehouseService {
    pub fn new(repository: Arc<dyn WarehouseRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            cache_invalidator: None,
        }
    }

    pub fn with_cache_invalidator(
        mut self,
        invalidator: Arc<dyn WarehouseCacheInvalidator>,
    ) -> Self {
        self.cache_invalidator = Some(invalidator);
        self
    }

    pub fn cache_key(business_id: i64) -> String {
        format!("warehouses:{business_id}|domain=v2")
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_warehouses(&self, business_id: i64) -> Result<Vec<Warehouse>, String> {
        self.repository.list_warehouses(business_id).await
    }

    pub async fn get_warehouse_by_id(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<Warehouse, String> {
        self.repository.get_warehouse_by_id(business_id, id).await
    }

    pub async fn create_warehouse(
        &self,
        business_id: i64,
        input: &WarehouseInput,
    ) -> Result<i64, String> {
        let id = self.repository.create_warehouse(business_id, input).await?;
        self.invalidate_cache(business_id);
        Ok(id)
    }

    pub async fn update_warehouse(
        &self,
        business_id: i64,
        id: i64,
        input: &WarehouseInput,
    ) -> Result<(), String> {
        self.repository
            .update_warehouse(business_id, id, input)
            .await?;
        self.invalidate_cache(business_id);
        Ok(())
    }

    pub async fn delete_warehouse(&self, business_id: i64, id: i64) -> Result<(), String> {
        self.repository.delete_warehouse(business_id, id).await?;
        self.invalidate_cache(business_id);
        Ok(())
    }

    fn invalidate_cache(&self, business_id: i64) {
        if let Some(invalidator) = &self.cache_invalidator {
            invalidator.invalidate(&[Self::cache_key(business_id)]);
        }
    }
}
