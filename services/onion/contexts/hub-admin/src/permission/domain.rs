use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct PermissionEntry {
    pub key: String,
    pub app_id: String,
    pub resource: String,
    pub action: String,
    pub is_sensitive: bool,
    pub is_high_risk: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Role {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub app_id: String,
    pub role_key: String,
    pub level: i32,
    pub parent_role_id: Option<i64>,
    pub scope_rules: Vec<String>,
    pub permissions: Option<Vec<String>>,
    pub is_system: bool,
    pub is_archived: bool,
    pub lifecycle: String,
    pub version: i64,
    pub member_count: i32,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct RoleFilter {
    pub app_id: String,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Default)]
pub struct RolePage {
    pub roles: Vec<Role>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Default)]
pub struct CreateRoleInput {
    pub name: String,
    pub description: String,
    pub app_id: String,
    pub role_key: String,
    pub level: i32,
    pub parent_role_id: Option<i64>,
    pub scope_rules: Vec<String>,
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateRoleInput {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub app_id: String,
    pub level: i32,
    pub parent_role_id: Option<i64>,
    pub scope_rules: Vec<String>,
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RoleAssignment {
    pub id: i64,
    pub role_id: i64,
    pub app_id: String,
    pub user_id: Option<i64>,
    pub group_id: Option<i64>,
    pub status: String,
    pub source: String,
    pub is_primary: bool,
    pub scopes: Vec<String>,
    pub granted_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct AssignmentFilter {
    pub role_id: Option<i64>,
    pub app_id: String,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Default)]
pub struct RoleAssignmentPage {
    pub assignments: Vec<RoleAssignment>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AssignRoleInput {
    pub role_id: i64,
    pub app_id: String,
    pub user_id: Option<i64>,
    pub group_id: Option<i64>,
    pub is_primary: bool,
    pub scopes: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AuditEvent {
    pub id: i64,
    pub action: String,
    pub app_id: String,
    pub role_id: Option<i64>,
    pub actor_user_id: Option<i64>,
    pub target_user_id: Option<i64>,
    pub target_group_id: Option<i64>,
    pub before_json: String,
    pub after_json: String,
    pub reason: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct AuditFilter {
    pub role_id: Option<i64>,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AuditPage {
    pub events: Vec<AuditEvent>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Default)]
pub struct PermissionImpact {
    pub added_permissions: Vec<String>,
    pub removed_permissions: Vec<String>,
    pub affected_member_count: i32,
}

#[derive(Debug, Clone)]
pub enum PermissionError {
    RoleNotFound,
    SystemRoleMutation,
    RoleArchived,
    InvalidPermission,
    InvalidAssignmentTarget,
    InvalidScope,
    ParentCircle,
    DelegationCeiling,
    SchemaUnavailable,
    Other(String),
}

impl std::fmt::Display for PermissionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RoleNotFound => formatter.write_str("role not found"),
            Self::SystemRoleMutation => formatter.write_str("system roles cannot be mutated"),
            Self::RoleArchived => formatter.write_str("role is archived"),
            Self::InvalidPermission => formatter.write_str("invalid permission"),
            Self::InvalidAssignmentTarget => {
                formatter.write_str("exactly one assignment target is required")
            }
            Self::InvalidScope => formatter.write_str("scope is not owned by the business"),
            Self::ParentCircle => formatter.write_str("role is above its own parent"),
            Self::DelegationCeiling => {
                formatter.write_str("authorization exceeds delegation ceiling")
            }
            Self::SchemaUnavailable => {
                formatter.write_str("normalized authorization schema unavailable")
            }
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for PermissionError {}

impl From<String> for PermissionError {
    fn from(message: String) -> Self {
        let lower = message.to_lowercase();
        if lower.contains("authorization_")
            && (lower.contains("doesn't exist") || lower.contains("no such table"))
        {
            return Self::SchemaUnavailable;
        }
        match message.as_str() {
            "role not found" => Self::RoleNotFound,
            "system roles cannot be mutated" => Self::SystemRoleMutation,
            "role is archived" => Self::RoleArchived,
            "invalid permission" => Self::InvalidPermission,
            "exactly one assignment target is required" => Self::InvalidAssignmentTarget,
            "scope is not owned by the business" => Self::InvalidScope,
            "authorization exceeds delegation ceiling" => Self::DelegationCeiling,
            _ => Self::Other(message),
        }
    }
}
