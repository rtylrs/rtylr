use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{WaitlistEntry, WaitlistError, WaitlistInput};

#[async_trait]
pub trait WaitlistRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<WaitlistEntry>, WaitlistError>;
    async fn create(&self, business_id: i64, input: &WaitlistInput) -> Result<i64, WaitlistError>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &WaitlistInput,
    ) -> Result<(), WaitlistError>;
    async fn service_belongs_to_owner(
        &self,
        business_id: i64,
        service_id: i64,
    ) -> Result<(), WaitlistError>;
}

#[async_trait]
pub trait BookingWaitlistTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct BookingWaitlistService {
    repository: Arc<dyn WaitlistRepository>,
    tenant: Arc<dyn BookingWaitlistTenantResolver>,
}

impl BookingWaitlistService {
    pub fn new(
        repository: Arc<dyn WaitlistRepository>,
        tenant: Arc<dyn BookingWaitlistTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<WaitlistEntry>, WaitlistError> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        business_id: i64,
        input: &WaitlistInput,
    ) -> Result<i64, WaitlistError> {
        if input.service_id != 0 {
            self.repository
                .service_belongs_to_owner(business_id, input.service_id)
                .await?;
        }
        self.repository.create(business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &WaitlistInput,
    ) -> Result<(), WaitlistError> {
        if input.service_id != 0 {
            self.repository
                .service_belongs_to_owner(business_id, input.service_id)
                .await?;
        }
        self.repository.update(business_id, id, input).await
    }
}
