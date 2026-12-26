use std::sync::Arc;

use async_trait::async_trait;
use onion_hr_core::application::CoreService;
use onion_platform::tenant::TenantResolver;

use crate::domain::{SelfContact, Staff, StaffError, StaffInput, StaffUpdateInput};

#[async_trait]
pub trait StaffRepository: Send + Sync {
    async fn list_staff(
        &self,
        business_id: i64,
        search: &str,
        department_id: &str,
        status: &str,
    ) -> Result<Vec<Staff>, StaffError>;
    async fn list_staff_directory(
        &self,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Staff>, StaffError>;
    async fn count_staff_directory(&self, business_id: i64) -> Result<i64, StaffError>;
    async fn create_staff(&self, input: &StaffInput) -> Result<i64, StaffError>;
    async fn update_staff(
        &self,
        business_id: i64,
        input: &StaffUpdateInput,
    ) -> Result<(), StaffError>;
    async fn get_staff_by_id(&self, business_id: i64, staff_id: i64) -> Result<Staff, StaffError>;
    async fn staff_assignments(
        &self,
        business_id: i64,
        staff_id: i64,
    ) -> Result<(Vec<String>, Vec<String>), StaffError>;
    async fn delete_staff(&self, business_id: i64, staff_id: i64) -> Result<(), StaffError>;
    async fn clock_in(&self, business_id: i64, staff_id: i64) -> Result<(), StaffError>;
    async fn clock_out(&self, business_id: i64, staff_id: i64) -> Result<(), StaffError>;
    async fn get_my_contact(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<SelfContact, StaffError>;
    async fn update_my_contact(
        &self,
        business_id: i64,
        user_id: i64,
        input: &SelfContact,
    ) -> Result<SelfContact, StaffError>;
}

pub struct StaffService {
    repository: Arc<dyn StaffRepository>,
    tenant: Arc<dyn TenantResolver>,
    core: Option<Arc<CoreService>>,
}

impl StaffService {
    pub fn new(
        repository: Arc<dyn StaffRepository>,
        tenant: Arc<dyn TenantResolver>,
        core: Option<Arc<CoreService>>,
    ) -> Self {
        Self {
            repository,
            tenant,
            core,
        }
    }

    pub fn core(&self) -> Option<&Arc<CoreService>> {
        self.core.as_ref()
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_staff(
        &self,
        business_id: i64,
        search: &str,
        department_id: &str,
        status: &str,
    ) -> Result<Vec<Staff>, StaffError> {
        self.repository
            .list_staff(business_id, search, department_id, status)
            .await
    }

    pub async fn list_staff_directory(
        &self,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Staff>, i64), StaffError> {
        let staff = self
            .repository
            .list_staff_directory(business_id, limit, offset)
            .await?;
        let total = self.repository.count_staff_directory(business_id).await?;
        Ok((staff, total))
    }

    pub async fn create_staff(&self, input: &StaffInput) -> Result<i64, StaffError> {
        self.repository.create_staff(input).await
    }

    pub async fn update_staff(
        &self,
        business_id: i64,
        input: &StaffUpdateInput,
    ) -> Result<(), StaffError> {
        self.repository.update_staff(business_id, input).await
    }

    pub async fn get_staff_by_id(
        &self,
        business_id: i64,
        staff_id: i64,
    ) -> Result<Staff, StaffError> {
        self.repository.get_staff_by_id(business_id, staff_id).await
    }

    pub async fn staff_assignments(
        &self,
        business_id: i64,
        staff_id: i64,
    ) -> Result<(Vec<String>, Vec<String>), StaffError> {
        self.repository.staff_assignments(business_id, staff_id).await
    }

    pub async fn delete_staff(&self, business_id: i64, staff_id: i64) -> Result<(), StaffError> {
        self.repository.delete_staff(business_id, staff_id).await
    }

    pub async fn clock_in(&self, business_id: i64, staff_id: i64) -> Result<(), StaffError> {
        self.repository.clock_in(business_id, staff_id).await
    }

    pub async fn clock_out(&self, business_id: i64, staff_id: i64) -> Result<(), StaffError> {
        self.repository.clock_out(business_id, staff_id).await
    }

    pub async fn get_my_contact(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<SelfContact, StaffError> {
        self.repository.get_my_contact(business_id, user_id).await
    }

    pub async fn update_my_contact(
        &self,
        business_id: i64,
        user_id: i64,
        input: &SelfContact,
    ) -> Result<SelfContact, StaffError> {
        self.repository
            .update_my_contact(business_id, user_id, input)
            .await
    }
}
