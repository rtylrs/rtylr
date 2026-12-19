use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::tenant::TenantResolver;

use crate::domain::{StoreOrderDetail, StoreOrderError, StoreOrderInput, StoreOrderPage};

const DEFAULT_LIST_LIMIT: i32 = 20;
const MAX_LIST_LIMIT: i32 = 100;
const MAX_LIST_OFFSET: i32 = 10_000;

#[async_trait]
pub trait StoreOrderRepository: Send + Sync {
    async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<crate::domain::StoreOrder>, StoreOrderError>;
    async fn count(&self, business_id: i64) -> Result<i64, StoreOrderError>;
    async fn get_detail(
        &self,
        business_id: i64,
        order_id: i64,
    ) -> Result<StoreOrderDetail, StoreOrderError>;
    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: StoreOrderInput,
    ) -> Result<i64, StoreOrderError>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: StoreOrderInput,
    ) -> Result<(), StoreOrderError>;
}

pub struct StoreOrdersService {
    repository: Arc<dyn StoreOrderRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl StoreOrdersService {
    pub fn new(repository: Arc<dyn StoreOrderRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<StoreOrderPage, StoreOrderError> {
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
        if offset > MAX_LIST_OFFSET {
            offset = MAX_LIST_OFFSET;
        }
        let orders = self
            .repository
            .list_paginated(business_id, limit, offset)
            .await?;
        let total = self.repository.count(business_id).await?;
        Ok(StoreOrderPage {
            orders,
            total,
            limit,
            offset,
        })
    }

    pub async fn get_detail(
        &self,
        business_id: i64,
        order_id: i64,
    ) -> Result<StoreOrderDetail, StoreOrderError> {
        self.repository.get_detail(business_id, order_id).await
    }

    fn validate_order(input: &StoreOrderInput) -> Result<(), StoreOrderError> {
        if input.subtotal < 0.0 || input.tax < 0.0 || input.shipping_cost < 0.0 || input.total < 0.0
        {
            return Err(StoreOrderError::InvalidAmount);
        }
        if input.items.is_empty()
            && (input.subtotal != 0.0
                || input.tax != 0.0
                || input.shipping_cost != 0.0
                || input.total != 0.0)
        {
            return Err(StoreOrderError::InvalidAmount);
        }
        for item in &input.items {
            if item.product_id <= 0 || item.quantity <= 0 || item.price < 0.0 || item.total < 0.0 {
                return Err(StoreOrderError::InvalidAmount);
            }
        }
        Ok(())
    }

    pub async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: StoreOrderInput,
    ) -> Result<i64, StoreOrderError> {
        Self::validate_order(&input)?;
        self.repository.create(owner_id, business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: StoreOrderInput,
    ) -> Result<(), StoreOrderError> {
        self.repository.update(business_id, id, input).await
    }
}
