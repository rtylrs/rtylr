use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{StockTake, StockTakeError, StockTakeInput, StockTakeUpdateInput};

pub const DEFAULT_STOCK_TAKE_PAGE_SIZE: i64 = 50;
pub const MAX_STOCK_TAKE_PAGE_SIZE: i64 = 500;

#[async_trait]
pub trait StockTakeRepository: Send + Sync {
    async fn list_stock_takes(
        &self,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<StockTake>, bool), StockTakeError>;
    async fn create_stock_take(
        &self,
        business_id: i64,
        input: &StockTakeInput,
    ) -> Result<i64, StockTakeError>;
    async fn create_stock_take_with_actor(
        &self,
        business_id: i64,
        input: &StockTakeInput,
        actor_id: i64,
        actor_ip: &str,
    ) -> Result<i64, StockTakeError> {
        let _ = (actor_id, actor_ip);
        self.create_stock_take(business_id, input).await
    }
    async fn update_stock_take(
        &self,
        business_id: i64,
        input: &StockTakeUpdateInput,
    ) -> Result<(), StockTakeError>;
    async fn update_stock_take_with_actor(
        &self,
        business_id: i64,
        input: &StockTakeUpdateInput,
        actor_id: i64,
        actor_ip: &str,
    ) -> Result<(), StockTakeError> {
        let _ = (actor_id, actor_ip);
        self.update_stock_take(business_id, input).await
    }
}

pub struct StockTakeService {
    repository: Arc<dyn StockTakeRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl StockTakeService {
    pub fn new(repository: Arc<dyn StockTakeRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_stock_takes(
        &self,
        business_id: i64,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<StockTake>, bool), StockTakeError> {
        let (limit, offset) = paginate_stock_takes(page, page_size);
        self.repository
            .list_stock_takes(business_id, limit, offset)
            .await
    }

    pub async fn create_stock_take(
        &self,
        business_id: i64,
        input: StockTakeInput,
    ) -> Result<i64, StockTakeError> {
        self.create_stock_take_with_actor(business_id, input, 0, "")
            .await
    }

    pub async fn create_stock_take_with_actor(
        &self,
        business_id: i64,
        input: StockTakeInput,
        actor_id: i64,
        actor_ip: &str,
    ) -> Result<i64, StockTakeError> {
        self.repository
            .create_stock_take_with_actor(business_id, &input, actor_id, actor_ip)
            .await
    }

    pub async fn update_stock_take(
        &self,
        business_id: i64,
        input: StockTakeUpdateInput,
    ) -> Result<(), StockTakeError> {
        self.update_stock_take_with_actor(business_id, input, 0, "")
            .await
    }

    pub async fn update_stock_take_with_actor(
        &self,
        business_id: i64,
        input: StockTakeUpdateInput,
        actor_id: i64,
        actor_ip: &str,
    ) -> Result<(), StockTakeError> {
        self.repository
            .update_stock_take_with_actor(business_id, &input, actor_id, actor_ip)
            .await
    }
}

pub fn paginate_stock_takes(page: i64, page_size: i64) -> (i64, i64) {
    let page = if page < 1 { 1 } else { page };
    let mut page_size = if page_size < 1 {
        DEFAULT_STOCK_TAKE_PAGE_SIZE
    } else {
        page_size
    };
    if page_size > MAX_STOCK_TAKE_PAGE_SIZE {
        page_size = MAX_STOCK_TAKE_PAGE_SIZE;
    }
    let offset = page.saturating_sub(1).saturating_mul(page_size);
    (page_size, offset)
}
