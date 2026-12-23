use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{MemberLocation, MemberLocationError, MyLocation, RosterEntry};

#[async_trait]
pub trait MemberLocationRepository: Send + Sync {
    async fn erase_user_data(&self, user_id: i64) -> Result<(), String>;
    async fn list_for_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<MemberLocation>, String>;
    async fn get_my_locations(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<MyLocation>, String>;
    async fn get_business_locations(&self, business_id: i64) -> Result<Vec<MyLocation>, String>;
    /// See [`crate::infrastructure::may_run_till_at`].
    async fn may_run_till_at(
        &self,
        business_id: i64,
        user_id: i64,
        location_id: i64,
    ) -> Result<bool, String>;
    /// The locations [`Self::may_run_till_at`] allows.
    async fn get_till_locations(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<MyLocation>, String>;
    async fn get_location_roster(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<RosterEntry>, String>;
    async fn is_assigned_to_location(
        &self,
        business_id: i64,
        user_id: i64,
        location_id: i64,
    ) -> Result<bool, String>;
    async fn user_belongs_to_business(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<bool, String>;
    async fn location_belongs_to_business(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<bool, String>;
    async fn assign(
        &self,
        business_id: i64,
        user_id: i64,
        location_id: i64,
        can_manage_pos_users: bool,
        can_manage_terminals: bool,
        can_view_reports: bool,
    ) -> Result<i64, String>;
    async fn remove(&self, business_id: i64, id: i64) -> Result<(), String>;
}

pub struct MemberLocationsService {
    repository: Arc<dyn MemberLocationRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl MemberLocationsService {
    pub fn new(
        repository: Arc<dyn MemberLocationRepository>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_for_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<MemberLocation>, String> {
        self.repository.list_for_user(business_id, user_id).await
    }

    pub async fn get_my_locations(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<MyLocation>, String> {
        self.repository.get_my_locations(business_id, user_id).await
    }

    pub async fn may_run_till_at(
        &self,
        business_id: i64,
        user_id: i64,
        location_id: i64,
    ) -> Result<bool, String> {
        self.repository
            .may_run_till_at(business_id, user_id, location_id)
            .await
    }

    pub async fn get_till_locations(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<MyLocation>, String> {
        self.repository
            .get_till_locations(business_id, user_id)
            .await
    }

    pub async fn get_business_locations(
        &self,
        business_id: i64,
    ) -> Result<Vec<MyLocation>, String> {
        self.repository.get_business_locations(business_id).await
    }

    pub async fn get_location_roster(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<RosterEntry>, String> {
        self.repository
            .get_location_roster(business_id, location_id)
            .await
    }

    pub async fn is_assigned_to_location(
        &self,
        business_id: i64,
        user_id: i64,
        location_id: i64,
    ) -> Result<bool, String> {
        self.repository
            .is_assigned_to_location(business_id, user_id, location_id)
            .await
    }

    pub async fn user_belongs_to_business(&self, business: i64, user: i64) -> Result<bool, String> {
        self.repository
            .user_belongs_to_business(business, user)
            .await
    }

    pub async fn location_belongs_to_business(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<bool, String> {
        self.repository
            .location_belongs_to_business(business_id, location_id)
            .await
    }

    pub async fn assign(
        &self,
        business_id: i64,
        user_id: i64,
        location_id: i64,
        can_manage_pos_users: bool,
        can_manage_terminals: bool,
        can_view_reports: bool,
    ) -> Result<i64, MemberLocationError> {
        if business_id <= 0 || user_id <= 0 || location_id <= 0 {
            return Err(MemberLocationError::InvalidAssignment);
        }
        let user_ok = self
            .repository
            .user_belongs_to_business(business_id, user_id)
            .await
            .map_err(MemberLocationError::Other)?;
        let location_ok = self
            .repository
            .location_belongs_to_business(business_id, location_id)
            .await
            .map_err(MemberLocationError::Other)?;
        if !user_ok || !location_ok {
            return Err(MemberLocationError::InvalidAssignment);
        }
        self.repository
            .assign(
                business_id,
                user_id,
                location_id,
                can_manage_pos_users,
                can_manage_terminals,
                can_view_reports,
            )
            .await
            .map_err(MemberLocationError::Other)
    }

    pub async fn remove(&self, business_id: i64, id: i64) -> Result<(), MemberLocationError> {
        self.repository
            .remove(business_id, id)
            .await
            .map_err(MemberLocationError::Other)
    }

    pub async fn erase_user_data(&self, user_id: i64) -> Result<(), String> {
        if user_id <= 0 {
            return Err(format!("erase user data: invalid user id {user_id}"));
        }
        self.repository.erase_user_data(user_id).await
    }
}
