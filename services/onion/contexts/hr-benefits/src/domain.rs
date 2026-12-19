use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenefitError {
    PlanNotFound,
    AlreadyEnrolled,
    Other(String),
}

impl From<String> for BenefitError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct BenefitPlan {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub plan_type: String,
    pub provider: String,
    pub cost_employer_cents: i64,
    pub cost_employee_cents: i64,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct BenefitPlanInput {
    pub name: String,
    pub plan_type: String,
    pub provider: String,
    pub cost_employer: f64,
    pub cost_employee: f64,
    pub is_active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BenefitEnrollment {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub plan_id: i64,
    pub status: String,
    pub enrolled_at: Option<NaiveDateTime>,
    pub cancelled_at: Option<NaiveDateTime>,
}
