use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Department, DepartmentInput};

#[async_trait]
pub trait DepartmentRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Department>, String>;
    async fn create(&self, input: &DepartmentInput) -> Result<i64, String>;
    async fn update(&self, business_id: i64, input: &DepartmentInput) -> Result<(), String>;
    async fn delete(&self, business_id: i64, department_id: i64) -> Result<(), String>;
    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, String>;
    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, String>;
}

#[async_trait]
pub trait DepartmentsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct DepartmentsService {
    repository: Arc<dyn DepartmentRepository>,
    tenant: Arc<dyn DepartmentsTenantResolver>,
}

impl DepartmentsService {
    pub fn new(
        repository: Arc<dyn DepartmentRepository>,
        tenant: Arc<dyn DepartmentsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Department>, String> {
        self.repository.list(business_id).await
    }

    pub async fn create(&self, input: &DepartmentInput) -> Result<i64, String> {
        self.repository.create(input).await
    }

    pub async fn update(&self, business_id: i64, input: &DepartmentInput) -> Result<(), String> {
        self.repository.update(business_id, input).await
    }

    pub async fn delete(&self, business_id: i64, department_id: i64) -> Result<(), String> {
        self.repository.delete(business_id, department_id).await
    }

    pub async fn has_internal_department_permission(&self, business_id: i64, user_id: i64) -> bool {
        let Ok(employee_id) = self
            .repository
            .get_employee_id_by_user_id(business_id, user_id)
            .await
        else {
            return false;
        };
        if employee_id <= 0 {
            return false;
        }
        for key in ["manage_departments", "manage_employees"] {
            if matches!(
                self.repository
                    .has_permission(business_id, employee_id, key)
                    .await,
                Ok(true)
            ) {
                return true;
            }
        }
        false
    }
}
