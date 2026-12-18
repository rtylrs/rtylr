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
