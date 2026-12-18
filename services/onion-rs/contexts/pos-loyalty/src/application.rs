use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    EarnPointsInput, LoyaltyConfig, LoyaltyError, LoyaltyTransaction, RedeemPointsInput,
    UpdateLoyaltyConfigInput,
};

#[async_trait]
pub trait LoyaltyRepository: Send + Sync {
    async fn create_balance_transaction(
        &self,
        business_id: i64,
        customer_id: i64,
        order_id: Option<i64>,
        transaction_type: &str,
        points: i32,
        note: &str,
    ) -> Result<i64, LoyaltyError>;
    async fn get_balance(&self, business_id: i64, customer_id: i64) -> Result<i32, LoyaltyError>;
    async fn get_config(&self, business_id: i64) -> Result<LoyaltyConfig, LoyaltyError>;
    async fn get_paid_order_total(
        &self,
        business_id: i64,
        customer_id: i64,
        order_id: i64,
    ) -> Result<f64, LoyaltyError>;
    async fn list_transactions(
        &self,
        business_id: i64,
        customer_id: i64,
    ) -> Result<Vec<LoyaltyTransaction>, LoyaltyError>;
    async fn upsert_config(&self, input: &UpdateLoyaltyConfigInput) -> Result<(), LoyaltyError>;
}

#[async_trait]
pub trait LoyaltyTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct LoyaltyService {
    repository: Arc<dyn LoyaltyRepository>,
    tenant: Arc<dyn LoyaltyTenantResolver>,
}

impl LoyaltyService {
    pub fn new(
        repository: Arc<dyn LoyaltyRepository>,
        tenant: Arc<dyn LoyaltyTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_config(&self, business_id: i64) -> Result<LoyaltyConfig, LoyaltyError> {
        self.repository.get_config(business_id).await
    }

    pub async fn update_config(
        &self,
        input: &UpdateLoyaltyConfigInput,
    ) -> Result<(), LoyaltyError> {
        self.repository.upsert_config(input).await
    }

    pub async fn list_transactions(
        &self,
        business_id: i64,
        customer_id: i64,
    ) -> Result<Vec<LoyaltyTransaction>, LoyaltyError> {
        self.repository
            .list_transactions(business_id, customer_id)
            .await
    }

    pub async fn get_balance(
        &self,
        business_id: i64,
        customer_id: i64,
    ) -> Result<i32, LoyaltyError> {
        self.repository.get_balance(business_id, customer_id).await
    }

    pub async fn earn_points(&self, input: &EarnPointsInput) -> Result<i64, LoyaltyError> {
        if input.business_id == 0 {
            return Err(LoyaltyError::Other("business id is required".to_string()));
        }
        if input.customer_id == 0 {
            return Err(LoyaltyError::Other("customer id is required".to_string()));
        }
        if input.points <= 0 {
            return Err(LoyaltyError::Other("points must be positive".to_string()));
        }
        let order_id = input
            .order_id
            .filter(|id| *id != 0)
            .ok_or(LoyaltyError::OrderRequired)?;
        let config = self.repository.get_config(input.business_id).await?;
        if !config.is_enabled {
            return Err(LoyaltyError::LoyaltyNotEnabled);
        }
        let order_total = self
            .repository
            .get_paid_order_total(input.business_id, input.customer_id, order_id)
            .await?;
        let points = (order_total * config.points_per_dollar) as i32;
        if points <= 0 {
            return Err(LoyaltyError::OrderNotPaid);
        }
        self.repository
            .create_balance_transaction(
                input.business_id,
                input.customer_id,
                Some(order_id),
                "earn",
                points,
                "Points earned from paid order",
            )
            .await
    }

    pub async fn redeem_points(&self, input: &RedeemPointsInput) -> Result<i64, LoyaltyError> {
        if input.business_id == 0 {
            return Err(LoyaltyError::Other("business id is required".to_string()));
        }
        if input.customer_id == 0 {
            return Err(LoyaltyError::Other("customer id is required".to_string()));
        }
        if input.points <= 0 {
            return Err(LoyaltyError::Other(
                "points to redeem must be positive".to_string(),
            ));
        }
        let config = self.repository.get_config(input.business_id).await?;
        if !config.is_enabled {
            return Err(LoyaltyError::LoyaltyNotEnabled);
        }
        if input.points < config.min_redeem_points {
            return Err(LoyaltyError::MinRedeemNotReached);
        }
        let note = format!("Points redeemed at rate {:.4}", config.redemption_rate);
        self.repository
            .create_balance_transaction(
                input.business_id,
                input.customer_id,
                None,
                "redeem",
                -input.points,
                &note,
            )
            .await
    }
}
