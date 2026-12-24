use onion_platform::backplane::Backplane;
use onion_platform::tenant::TenantResolver;
use onion_pos_orders::application::OrderObserver;
use std::sync::Arc;

use crate::domain::{KdsError, KdsOrder, UpdateItemStatusInput};
use async_trait::async_trait;

#[async_trait]
pub trait KdsRepository: Send + Sync {
    async fn list_active_orders(&self, business_id: i64) -> Result<Vec<KdsOrder>, KdsError>;
    async fn update_item_status(&self, input: &UpdateItemStatusInput) -> Result<i64, KdsError>;
}

pub struct KdsService {
    observer: Arc<dyn OrderObserver>,
    backplane: Arc<Backplane>,
    repository: Arc<dyn KdsRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl KdsService {
    pub fn new(
        repository: Arc<dyn KdsRepository>,
        tenant: Arc<dyn TenantResolver>,
        observer: Arc<dyn OrderObserver>,
        backplane: Arc<Backplane>,
    ) -> Self {
        Self {
            repository,
            tenant,
            observer,
            backplane,
        }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_active_orders(&self, business_id: i64) -> Result<Vec<KdsOrder>, KdsError> {
        self.repository.list_active_orders(business_id).await
    }

    pub async fn update_item_status(&self, input: &UpdateItemStatusInput) -> Result<i64, KdsError> {
        let order = self.repository.update_item_status(input).await?;
        let business = input.business_id;
        self.backplane
            .invalidate(&[
                format!("cache:pos_kds:{business}:*"),
                format!("cache:order:{business}:list"),
            ])
            .await;
        let topic = format!("business:{business}");
        self.backplane
            .publish(&topic, "pos:kds:item:updated", input.item_id)
            .await;
        if input.order_id > 0 {
            self.backplane
                .publish(&topic, "pos:order:updated", input.order_id)
                .await;
        }
        self.observer.changed(business, order).await;
        Ok(order)
    }
}
