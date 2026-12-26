use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, Default)]
pub struct EmployeeRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub user_id: i64,
    pub department_id: i64,
    pub location_id: i64,
    pub work_schedule_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub employment_type: String,
    pub status: String,
    pub salary_cents: i64,
    pub hourly_rate_cents: i64,
    pub overtime_rate_cents: i64,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub address: String,
    pub emergency_contact_name: String,
    pub emergency_contact_phone: String,
    pub notes: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ListEmployeesParams {
    pub limit: i32,
    pub offset: i32,
    pub department_id: Option<i64>,
    pub location_id: Option<i64>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DepartmentRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub parent_department_id: i64,
    pub name: String,
    pub default_work_schedule_id: i64,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct LocationRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub slug: String,
    pub address: String,
    pub city: String,
    pub country: String,
    pub timezone: String,
    pub latitude: f64,
    pub longitude: f64,
    pub is_default: bool,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct RoleRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub permissions: String,
    pub is_system: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone)]
pub struct PermissionRecord {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub category: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct HrConfigRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub company_name: String,
    pub fiscal_year_start_month: i32,
    pub default_currency: String,
    pub default_timezone: String,
    pub default_work_schedule_id: i64,
    pub overtime_enabled: bool,
    pub overtime_multiplier: f64,
    pub directory_enabled: bool,
    pub work_week_start: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalChainRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub request_type: String,
    pub name: String,
    pub levels: Vec<ApprovalChainLevelRecord>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalChainLevelRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub approval_chain_id: i64,
    pub level_order: i32,
    pub approver_type: String,
    pub approver_role_id: i64,
    pub approver_employee_id: i64,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct InviteRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub token: String,
    pub expires_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    EmployeeNotFound,
    DepartmentNotFound,
    LocationNotFound,
    RoleNotFound,
    InviteTokenInvalid,
    InviteTokenExpired,
    InviteRecipientMismatch,
    SetupNotComplete,
    UserAlreadyLinked,
    PermissionDenied,
    Other(String),
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmployeeNotFound => formatter.write_str("employee not found"),
            Self::DepartmentNotFound => formatter.write_str("department not found"),
            Self::LocationNotFound => formatter.write_str("location not found"),
            Self::RoleNotFound => formatter.write_str("role not found"),
            Self::InviteTokenInvalid => formatter.write_str("invite token invalid or expired"),
            Self::InviteTokenExpired => formatter.write_str("invite token expired"),
            Self::InviteRecipientMismatch => {
                formatter.write_str("invite was not addressed to this account")
            }
            Self::SetupNotComplete => formatter.write_str("hr setup not complete"),
            Self::UserAlreadyLinked => {
                formatter.write_str("user is already linked to another employee record")
            }
            Self::PermissionDenied => formatter.write_str("permission denied"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<String> for CoreError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

pub const PERMISSION_VIEW_OWN_PROFILE: &str = "view_own_profile";
pub const PERMISSION_VIEW_OWN_SCHEDULE: &str = "view_own_schedule";
pub const PERMISSION_REQUEST_TIME_OFF: &str = "request_time_off";
pub const PERMISSION_VIEW_TEAM: &str = "view_team";
pub const PERMISSION_APPROVE_TIME_OFF: &str = "approve_time_off";
pub const PERMISSION_APPROVE_OVERTIME: &str = "approve_overtime";
pub const PERMISSION_MANAGE_SCHEDULES: &str = "manage_schedules";
pub const PERMISSION_MANAGE_EMPLOYEES: &str = "manage_employees";
pub const PERMISSION_MANAGE_ROLES: &str = "manage_roles";
pub const PERMISSION_MANAGE_DEPARTMENTS: &str = "manage_departments";
pub const PERMISSION_MANAGE_LOCATIONS: &str = "manage_locations";
pub const PERMISSION_MANAGE_HR_CONFIG: &str = "manage_hr_config";
pub const PERMISSION_VIEW_REPORTS: &str = "view_reports";
pub const PERMISSION_MANAGE_PAYROLL: &str = "manage_payroll";
pub const PERMISSION_MANAGE_BENEFITS: &str = "manage_benefits";
pub const PERMISSION_MANAGE_APPROVAL_CHAINS: &str = "manage_approval_chains";
pub const PERMISSION_VIEW_DIRECTORY: &str = "view_directory";

pub fn all_permissions() -> Vec<PermissionRecord> {
    vec![
        PermissionRecord {
            key: PERMISSION_VIEW_OWN_PROFILE,
            label: "View own profile",
            description: "See your own employee profile",
            category: "general",
        },
        PermissionRecord {
            key: PERMISSION_VIEW_OWN_SCHEDULE,
            label: "View own schedule",
            description: "See your own work schedule",
            category: "general",
        },
        PermissionRecord {
            key: PERMISSION_REQUEST_TIME_OFF,
            label: "Request time off",
            description: "Submit time-off requests",
            category: "time_off",
        },
        PermissionRecord {
            key: PERMISSION_VIEW_TEAM,
            label: "View team",
            description: "See other employees on the team",
            category: "employees",
        },
        PermissionRecord {
            key: PERMISSION_APPROVE_TIME_OFF,
            label: "Approve time off",
            description: "Approve or reject time-off requests",
            category: "time_off",
        },
        PermissionRecord {
            key: PERMISSION_APPROVE_OVERTIME,
            label: "Approve overtime",
            description: "Approve or reject overtime requests",
            category: "payroll",
        },
        PermissionRecord {
            key: PERMISSION_MANAGE_SCHEDULES,
            label: "Manage schedules",
            description: "Create and edit work schedules",
            category: "scheduling",
        },
        PermissionRecord {
            key: PERMISSION_MANAGE_EMPLOYEES,
            label: "Manage employees",
            description: "Create and edit employee records",
            category: "employees",
        },
        PermissionRecord {
            key: PERMISSION_MANAGE_ROLES,
            label: "Manage roles",
            description: "Create and edit roles and what they can do",
            category: "administration",
        },
        PermissionRecord {
            key: PERMISSION_MANAGE_DEPARTMENTS,
            label: "Manage departments",
            description: "Create and edit departments",
            category: "administration",
        },
        PermissionRecord {
            key: PERMISSION_MANAGE_LOCATIONS,
            label: "Manage locations",
            description: "Create and edit locations",
            category: "administration",
        },
        PermissionRecord {
            key: PERMISSION_MANAGE_HR_CONFIG,
            label: "Manage HR configuration",
            description: "Edit company-wide HR settings",
            category: "administration",
        },
        PermissionRecord {
            key: PERMISSION_VIEW_REPORTS,
            label: "View reports",
            description: "Access HR reports",
            category: "reports",
        },
        PermissionRecord {
            key: PERMISSION_MANAGE_PAYROLL,
            label: "Manage payroll",
            description: "Run and edit payroll",
            category: "payroll",
        },
        PermissionRecord {
            key: PERMISSION_MANAGE_BENEFITS,
            label: "Manage benefits",
            description: "Edit employee benefits",
            category: "payroll",
        },
        PermissionRecord {
            key: PERMISSION_MANAGE_APPROVAL_CHAINS,
            label: "Manage approval chains",
            description: "Configure approval chains for requests",
            category: "administration",
        },
        PermissionRecord {
            key: PERMISSION_VIEW_DIRECTORY,
            label: "View directory",
            description: "See the company directory",
            category: "general",
        },
    ]
}

pub fn same_email_address(left: &str, right: &str) -> bool {
    let left = left.trim();
    let right = right.trim();
    !left.is_empty() && !right.is_empty() && left.eq_ignore_ascii_case(right)
}

pub fn is_valid_job_date(value: &str) -> bool {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

pub fn default_roles() -> Vec<RoleRecord> {
    let json = |value: serde_json::Value| value.to_string();
    vec![
        RoleRecord {
            name: "Employee".to_string(),
            description: "Standard employee with basic access".to_string(),
            is_system: true,
            permissions: json(serde_json::json!({
                "view_own_profile": true,
                "view_own_schedule": true,
                "request_time_off": true,
                "view_directory": true,
            })),
            ..Default::default()
        },
        RoleRecord {
            name: "Manager".to_string(),
            description: "Team manager with approval rights".to_string(),
            is_system: true,
            permissions: json(serde_json::json!({
                "view_own_profile": true,
                "view_own_schedule": true,
                "request_time_off": true,
                "view_team": true,
                "approve_time_off": true,
                "approve_overtime": true,
                "manage_schedules": true,
                "view_directory": true,
            })),
            ..Default::default()
        },
        RoleRecord {
            name: "HR Admin".to_string(),
            description: "Full HR administration access".to_string(),
            is_system: true,
            permissions: json(serde_json::json!({
                "view_own_profile": true,
                "view_own_schedule": true,
                "request_time_off": true,
                "view_team": true,
                "approve_time_off": true,
                "approve_overtime": true,
                "manage_schedules": true,
                "manage_employees": true,
                "manage_roles": true,
                "manage_departments": true,
                "manage_locations": true,
                "manage_hr_config": true,
                "view_reports": true,
                "view_directory": true,
            })),
            ..Default::default()
        },
        RoleRecord {
            name: "Finance/Payroll Manager".to_string(),
            description: "Payroll and finance operations".to_string(),
            is_system: true,
            permissions: json(serde_json::json!({
                "view_own_profile": true,
                "view_team": true,
                "manage_payroll": true,
                "view_reports": true,
                "manage_benefits": true,
                "view_directory": true,
            })),
            ..Default::default()
        },
        RoleRecord {
            name: "Executive".to_string(),
            description: "Executive-level oversight".to_string(),
            is_system: true,
            permissions: json(serde_json::json!({
                "view_own_profile": true,
                "view_team": true,
                "approve_time_off": true,
                "approve_overtime": true,
                "manage_employees": true,
                "manage_roles": true,
                "manage_departments": true,
                "manage_locations": true,
                "manage_hr_config": true,
                "manage_payroll": true,
                "view_reports": true,
                "manage_benefits": true,
                "manage_approval_chains": true,
                "view_directory": true,
            })),
            ..Default::default()
        },
    ]
}
