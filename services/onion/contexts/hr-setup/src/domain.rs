use chrono::NaiveDateTime;

pub const VALID_STEP_KEYS: [&str; 8] = [
    "company_profile",
    "work_schedule",
    "org_structure",
    "locations",
    "roles_permissions",
    "payroll",
    "notifications",
    "employees",
];

pub fn is_valid_step_key(step_key: &str) -> bool {
    VALID_STEP_KEYS.contains(&step_key)
}

#[derive(Debug, Clone, Default)]
pub struct SetupStep {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub step_key: String,
    pub completed_at: Option<chrono::NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct HrConfigState {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub setup_completed_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}
