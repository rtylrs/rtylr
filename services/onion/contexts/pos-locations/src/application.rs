use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    validate_location_input, validate_location_update_input, Location, LocationError,
    LocationInput, LocationUpdateInput,
};

#[async_trait]
pub trait LocationRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Location>, LocationError>;
    async fn create(&self, input: &LocationInput) -> Result<i64, LocationError>;
    async fn update(&self, input: &LocationUpdateInput) -> Result<(), LocationError>;
}

#[async_trait]
pub trait LocationCreatedHook: Send + Sync {
    async fn on_location_created(&self, business_id: i64, creator_user_id: i64, location_id: i64);
}

pub struct LocationsService {
    repository: Arc<dyn LocationRepository>,
    tenant: Arc<dyn TenantResolver>,
    on_location_created: Option<Arc<dyn LocationCreatedHook>>,
}

impl LocationsService {
    pub fn new(repository: Arc<dyn LocationRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            on_location_created: None,
        }
    }

    pub fn with_on_location_created(mut self, hook: Arc<dyn LocationCreatedHook>) -> Self {
        self.on_location_created = Some(hook);
        self
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Location>, LocationError> {
        self.repository.list(business_id).await
    }

    pub async fn create(&self, input: &LocationInput) -> Result<i64, LocationError> {
        validate_location_input(input).map_err(LocationError::Validation)?;
        let id = self.repository.create(input).await?;
        if let Some(hook) = &self.on_location_created {
            hook.on_location_created(input.business_id, input.owner_id, id)
                .await;
        }
        Ok(id)
    }

    pub async fn update(&self, input: &LocationUpdateInput) -> Result<(), LocationError> {
        validate_location_update_input(input).map_err(LocationError::Validation)?;
        self.repository.update(input).await
    }
}
