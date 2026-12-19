use std::sync::Arc;

use async_trait::async_trait;
use onion_hub_user::application::UserService;
use onion_hub_user::domain::OnboardError;
use onion_platform::tenant::TenantResolver;

use crate::domain::{is_reserved_slug, OwnedBusiness, PublicBusiness, SlugLookupResult};

#[derive(Debug, Clone)]
pub enum BusinessError {
    SlugReserved,
    Duplicate,
    NotOwned,
    NameRequired,
    LogoRequired,
    CannotDeleteOnly,
    ParentNotFound,
    Other(String),
}

impl std::fmt::Display for BusinessError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SlugReserved => formatter.write_str("this slug is reserved"),
            Self::Duplicate => formatter.write_str("duplicate"),
            Self::NotOwned => formatter.write_str("business not found or not owned by user"),
            Self::NameRequired => formatter.write_str("business name is required"),
            Self::LogoRequired => formatter.write_str("logo url is required"),
            Self::CannotDeleteOnly => {
                formatter.write_str("cannot delete the only remaining business")
            }
            Self::ParentNotFound => {
                formatter.write_str("parent business not found or not owned by user")
            }
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for BusinessError {}

#[async_trait]
pub trait BusinessRepository: Send + Sync {
    async fn get_profile(
        &self,
        business_id: i64,
    ) -> Result<Option<crate::domain::BusinessProfile>, String>;
    async fn get_public_business(&self, business_id: i64)
        -> Result<Option<PublicBusiness>, String>;
    async fn lookup_by_slug(&self, slug: &str) -> Result<Option<SlugLookupResult>, String>;
    async fn update_slug(
        &self,
        business_id: i64,
        owner_user_id: i64,
        slug: &str,
    ) -> Result<bool, String>;
    async fn list_user_businesses(&self, user_id: i64) -> Result<Vec<OwnedBusiness>, String>;
    async fn create_sub_business(
        &self,
        name: &str,
        owner_user_id: i64,
        parent_business_id: i64,
    ) -> Result<i64, String>;
    async fn check_sub_business_ownership(
        &self,
        owner_user_id: i64,
        parent_business_id: i64,
    ) -> Result<bool, String>;
    async fn rename_business(
        &self,
        business_id: i64,
        owner_user_id: i64,
        name: &str,
    ) -> Result<bool, String>;
    async fn set_business_logo(
        &self,
        business_id: i64,
        owner_user_id: i64,
        logo_url: &str,
    ) -> Result<bool, String>;
    async fn deactivate_business(
        &self,
        business_id: i64,
        owner_user_id: i64,
    ) -> Result<bool, String>;
    async fn count_active_owned_businesses(&self, owner_user_id: i64) -> Result<i64, String>;
}

pub struct BusinessService {
    repository: Arc<dyn BusinessRepository>,
    user_service: Arc<UserService>,
    tenant: Arc<dyn TenantResolver>,
}

impl BusinessService {
    pub fn new(
        repository: Arc<dyn BusinessRepository>,
        user_service: Arc<UserService>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self {
            repository,
            user_service,
            tenant,
        }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_profile(
        &self,
        business_id: i64,
    ) -> Result<Option<crate::domain::BusinessProfile>, String> {
        self.repository.get_profile(business_id).await
    }

    pub async fn get_public_business(
        &self,
        business_id: i64,
    ) -> Result<Option<PublicBusiness>, String> {
        self.repository.get_public_business(business_id).await
    }

    pub async fn lookup_by_slug(&self, slug: &str) -> Result<Option<SlugLookupResult>, String> {
        self.repository.lookup_by_slug(slug).await
    }

    pub async fn update_slug(
        &self,
        business_id: i64,
        owner_user_id: i64,
        slug: &str,
    ) -> Result<(), BusinessError> {
        if is_reserved_slug(slug) {
            return Err(BusinessError::SlugReserved);
        }
        let updated = self
            .repository
            .update_slug(business_id, owner_user_id, slug)
            .await
            .map_err(map_repo_error)?;
        if !updated {
            return Err(BusinessError::NotOwned);
        }
        Ok(())
    }

    pub async fn list_user_businesses(&self, user_id: i64) -> Result<Vec<OwnedBusiness>, String> {
        self.repository.list_user_businesses(user_id).await
    }

    pub async fn create_sub_business(
        &self,
        name: &str,
        owner_user_id: i64,
        parent_business_id: i64,
    ) -> Result<i64, BusinessError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(BusinessError::NameRequired);
        }
        let owned = self
            .repository
            .check_sub_business_ownership(owner_user_id, parent_business_id)
            .await
            .map_err(BusinessError::Other)?;
        if !owned {
            return Err(BusinessError::ParentNotFound);
        }
        self.repository
            .create_sub_business(name, owner_user_id, parent_business_id)
            .await
            .map_err(BusinessError::Other)
    }

    pub async fn rename_business(
        &self,
        business_id: i64,
        owner_user_id: i64,
        name: &str,
    ) -> Result<(), BusinessError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(BusinessError::NameRequired);
        }
        let updated = self
            .repository
            .rename_business(business_id, owner_user_id, name)
            .await
            .map_err(map_repo_error)?;
        if !updated {
            return Err(BusinessError::NotOwned);
        }
        Ok(())
    }

    pub async fn set_logo(
        &self,
        business_id: i64,
        owner_user_id: i64,
        logo_url: &str,
    ) -> Result<(), BusinessError> {
        let logo_url = logo_url.trim();
        if logo_url.is_empty() {
            return Err(BusinessError::LogoRequired);
        }
        let updated = self
            .repository
            .set_business_logo(business_id, owner_user_id, logo_url)
            .await
            .map_err(map_repo_error)?;
        if !updated {
            return Err(BusinessError::NotOwned);
        }
        Ok(())
    }

    pub async fn delete_business(
        &self,
        business_id: i64,
        owner_user_id: i64,
    ) -> Result<(), BusinessError> {
        let count = self
            .repository
            .count_active_owned_businesses(owner_user_id)
            .await
            .map_err(BusinessError::Other)?;
        if count <= 1 {
            return Err(BusinessError::CannotDeleteOnly);
        }
        let deleted = self
            .repository
            .deactivate_business(business_id, owner_user_id)
            .await
            .map_err(BusinessError::Other)?;
        if !deleted {
            return Err(BusinessError::NotOwned);
        }
        Ok(())
    }

    pub async fn onboard_business(
        &self,
        user_id: i64,
        session_id: i64,
        name: &str,
    ) -> Result<String, OnboardError> {
        self.user_service
            .onboard_create_business(user_id, session_id, name)
            .await
    }

    pub async fn business_name_exists(&self, name: &str) -> Result<bool, String> {
        self.user_service.business_name_exists(name).await
    }
}

fn map_repo_error(error: String) -> BusinessError {
    if error.to_ascii_lowercase().contains("duplicate") {
        BusinessError::Duplicate
    } else {
        BusinessError::Other(error)
    }
}
