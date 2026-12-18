use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{BenefitEnrollment, BenefitError, BenefitPlan, BenefitPlanInput};

#[async_trait]
pub trait BenefitRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<BenefitPlan>, BenefitError>;
    async fn create(&self, business_id: i64, input: &BenefitPlanInput)
        -> Result<i64, BenefitError>;
    async fn create_enrollment(
        &self,
        business_id: i64,
        employee_id: i64,
        plan_id: i64,
    ) -> Result<BenefitEnrollment, BenefitError>;
    async fn list_enrollments_by_employee(
        &self,
        business_id: i64,
        employee_id: i64,
        limit: i32,
        offset: i64,
    ) -> Result<(Vec<BenefitEnrollment>, i64), BenefitError>;
    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, BenefitError>;
}

#[async_trait]
pub trait BenefitsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct BenefitsService {
    repository: Arc<dyn BenefitRepository>,
    tenant: Arc<dyn BenefitsTenantResolver>,
}

impl BenefitsService {
    pub fn new(
        repository: Arc<dyn BenefitRepository>,
        tenant: Arc<dyn BenefitsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<BenefitPlan>, BenefitError> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        business_id: i64,
        input: &BenefitPlanInput,
    ) -> Result<i64, BenefitError> {
        self.repository.create(business_id, input).await
    }

    pub async fn resolve_employee_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, BenefitError> {
        self.repository
            .get_employee_id_by_user_id(business_id, user_id)
            .await
    }

    pub async fn enroll(
        &self,
        business_id: i64,
        employee_id: i64,
        plan_id: i64,
    ) -> Result<BenefitEnrollment, BenefitError> {
        self.repository
            .create_enrollment(business_id, employee_id, plan_id)
            .await
    }

    pub async fn list_my_enrollments(
        &self,
        business_id: i64,
        employee_id: i64,
        page: i32,
        limit: i32,
    ) -> Result<(Vec<BenefitEnrollment>, i64), BenefitError> {
        let limit = if limit <= 0 {
            50
        } else if limit > 500 {
            500
        } else {
            limit
        };
        let page = if page < 1 { 1 } else { page };
        let offset = i64::from(page - 1) * i64::from(limit);
        self.repository
            .list_enrollments_by_employee(business_id, employee_id, limit, offset)
            .await
    }
}
