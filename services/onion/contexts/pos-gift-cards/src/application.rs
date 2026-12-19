use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    validate_gift_card_input, validate_redeem_input, GiftCard, GiftCardError, GiftCardInput,
    RedeemInput,
};

#[async_trait]
pub trait GiftCardRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<GiftCard>, GiftCardError>;
    async fn create_for_owner(
        &self,
        business_id: i64,
        owner_id: i64,
        input: &GiftCardInput,
    ) -> Result<i64, GiftCardError>;
    async fn get_by_code(&self, business_id: i64, code: &str) -> Result<GiftCard, GiftCardError>;
    async fn redeem_for_order(
        &self,
        business_id: i64,
        actor_id: i64,
        input: &RedeemInput,
    ) -> Result<GiftCard, GiftCardError>;
}

pub struct GiftCardsService {
    repository: Arc<dyn GiftCardRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl GiftCardsService {
    pub fn new(repository: Arc<dyn GiftCardRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<GiftCard>, GiftCardError> {
        self.repository.list(business_id).await
    }

    pub async fn create_for_owner(
        &self,
        business_id: i64,
        owner_id: i64,
        input: GiftCardInput,
    ) -> Result<i64, GiftCardError> {
        validate_gift_card_input(&input)?;
        self.repository
            .create_for_owner(business_id, owner_id, &input)
            .await
    }

    pub async fn get_by_code(
        &self,
        business_id: i64,
        code: &str,
    ) -> Result<GiftCard, GiftCardError> {
        self.repository.get_by_code(business_id, code).await
    }

    pub async fn redeem_for_order(
        &self,
        business_id: i64,
        actor_id: i64,
        input: RedeemInput,
    ) -> Result<GiftCard, GiftCardError> {
        validate_redeem_input(&input)?;
        self.repository
            .redeem_for_order(business_id, actor_id, &input)
            .await
    }
}
