use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{PriceList, PriceListInput};

pub const DEFAULT_CURRENCY: &str = "USD";

#[async_trait]
pub trait PriceListRepository: Send + Sync {
    async fn list_price_lists(&self, business_id: i64) -> Result<Vec<PriceList>, String>;
    async fn create_price_list(
        &self,
        business_id: i64,
        input: &PriceListInput,
    ) -> Result<i64, String>;
}

#[async_trait]
pub trait PriceListTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct PriceListService {
    repository: Arc<dyn PriceListRepository>,
    tenant: Arc<dyn PriceListTenantResolver>,
}

impl PriceListService {
    pub fn new(
        repository: Arc<dyn PriceListRepository>,
        tenant: Arc<dyn PriceListTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_price_lists(&self, business_id: i64) -> Result<Vec<PriceList>, String> {
        self.repository.list_price_lists(business_id).await
    }

    pub async fn create_price_list(
        &self,
        business_id: i64,
        mut input: PriceListInput,
    ) -> Result<i64, String> {
        input.name = input.name.trim().to_string();
        input.currency = input.currency.trim().to_uppercase();
        if input.currency.is_empty() {
            input.currency = DEFAULT_CURRENCY.to_string();
        }
        self.repository.create_price_list(business_id, &input).await
    }
}
