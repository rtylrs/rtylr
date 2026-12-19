use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    invalid_stock_transfer_error, validate_stock_transfer_input, StockTransfer, StockTransferInput,
};

pub const DEFAULT_PAGE_SIZE: i64 = 50;
pub const MAX_PAGE_SIZE: i64 = 500;

#[async_trait]
pub trait StockTransferRepository: Send + Sync {
    async fn list_stock_transfers(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<StockTransfer>, bool), String>;
    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<StockTransfer, String>;
    async fn create_stock_transfer(
        &self,
        business_id: i64,
        input: &StockTransferInput,
    ) -> Result<i64, String>;
    async fn update_stock_transfer_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), String>;
}

pub trait StockTransferCacheInvalidator: Send + Sync {
    fn invalidate(&self, patterns: &[String]);
}

pub struct StockTransferService {
    repository: Arc<dyn StockTransferRepository>,
    tenant: Arc<dyn TenantResolver>,
    cache_invalidator: Option<Arc<dyn StockTransferCacheInvalidator>>,
}

impl StockTransferService {
    pub fn new(
        repository: Arc<dyn StockTransferRepository>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self {
            repository,
            tenant,
            cache_invalidator: None,
        }
    }

    pub fn with_cache_invalidator(
        mut self,
        invalidator: Arc<dyn StockTransferCacheInvalidator>,
    ) -> Self {
        self.cache_invalidator = Some(invalidator);
        self
    }

    pub fn cache_scope_pattern(business_id: i64) -> String {
        format!("stock_transfers:{business_id}*")
    }

    pub fn product_cache_pattern(business_id: i64) -> String {
        format!("products:{business_id}*")
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_stock_transfers(
        &self,
        business_id: i64,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<StockTransfer>, bool), String> {
        let (limit, offset) = paginate_stock_transfers(page, page_size);
        self.repository
            .list_stock_transfers(business_id, limit, offset)
            .await
    }

    pub async fn get_by_id(&self, business_id: i64, id: i64) -> Result<StockTransfer, String> {
        self.repository.get_by_id(business_id, id).await
    }

    pub async fn create_stock_transfer(
        &self,
        business_id: i64,
        input: &StockTransferInput,
    ) -> Result<i64, String> {
        if let Err(detail) = validate_stock_transfer_input(input) {
            return Err(invalid_stock_transfer_error(&detail));
        }
        let id = self
            .repository
            .create_stock_transfer(business_id, input)
            .await?;
        self.invalidate_cache(business_id);
        Ok(id)
    }

    pub async fn update_stock_transfer_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), String> {
        self.repository.get_by_id(business_id, id).await?;
        self.repository
            .update_stock_transfer_status(business_id, id, status)
            .await?;
        self.invalidate_cache(business_id);
        Ok(())
    }

    fn invalidate_cache(&self, business_id: i64) {
        if let Some(invalidator) = &self.cache_invalidator {
            invalidator.invalidate(&[
                Self::cache_scope_pattern(business_id),
                Self::product_cache_pattern(business_id),
            ]);
        }
    }
}

pub fn paginate_stock_transfers(page: i64, page_size: i64) -> (i32, i32) {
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
