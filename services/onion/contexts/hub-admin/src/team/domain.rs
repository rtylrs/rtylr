use chrono::NaiveDateTime;
use onion_platform::authorization::{EffectiveAccess, RoleAssignment, Scope};

#[derive(Debug, Clone, Default)]
pub struct GroupSummary {
    pub id: i64,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, Default)]
pub struct Group {
    pub id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub color: String,
    pub licensed_app_ids: Vec<String>,
    pub permission_profile_assignments: Vec<RoleAssignment>,
    pub member_count: i32,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct GroupMember {
    pub user_id: i64,
    pub email: String,
    pub full_name: String,
    pub added_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct GroupDetail {
    pub group: Group,
    pub members: Vec<GroupMember>,
}

#[derive(Debug, Clone, Default)]
pub struct StaffUser {
    pub id: i64,
    pub member_type: String,
    pub email: String,
    pub full_name: String,
    pub created_at: Option<NaiveDateTime>,
    pub licensed_app_ids: Vec<String>,
    pub permission_profile_assignments: Vec<RoleAssignment>,
    pub effective_access: Option<EffectiveAccess>,
    pub is_active: bool,
    pub invitation_pending: bool,
    pub groups: Vec<GroupSummary>,
}

#[derive(Debug, Clone, Default)]
pub struct AccessRequest {
    pub id: i64,
    pub user_id: i64,
    pub app: String,
    pub requester_name: String,
    pub requester_email: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct InviteDetails {
    pub email: String,
    pub full_name: String,
    pub business_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct AppRoleAssignmentInput {
    pub app_id: String,
    pub role_ids: Vec<i64>,
    pub primary_role_id: Option<i64>,
    pub source: String,
    pub status: String,
    pub scopes: Vec<Scope>,
    pub group_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct InviteUserInput {
    pub email: String,
    pub username: String,
    pub full_name: String,
    pub password: String,
    pub member_type: String,
    pub licensed_app_ids: Vec<String>,
    pub provisioning_mode: String,
    pub permission_profile_assignments: Vec<AppRoleAssignmentInput>,
    pub group_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct BulkInviteInput {
    pub emails: Vec<String>,
    pub member_type: String,
    pub licensed_app_ids: Vec<String>,
    pub permission_profile_assignments: Vec<AppRoleAssignmentInput>,
    pub group_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct BulkInviteResult {
    pub email: String,
    pub user_id: i64,
    pub token: String,
    pub status: String,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct UpdatePermissionsInput {
    pub user_id: i64,
    pub member_type: String,
    pub licensed_app_ids: Option<Vec<String>>,
    pub permission_profile_assignments: Option<Vec<AppRoleAssignmentInput>>,
    pub full_name: Option<String>,
    pub group_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Default)]
pub struct DelegationCurrent {
    pub member_type: String,
    pub grants: Vec<crate::authorization::RoleGrant>,
    pub group_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
pub enum TeamError {
    UnknownApp(String),
    SeatLimitExceeded,
    Forbidden,
    UserNotFound,
    InactiveMember,
    PermissionNotFound,
    GroupNotFound,
    DelegationCeiling,
    InviteNotFound,
    TokenAlreadyUsed,
    TokenExpired,
    InviteRefused,
    AlreadyMember,
    AddressRefused,
    NoPendingInvitation,
    Other(String),
}

impl TeamError {
    pub fn is_refusal(&self) -> bool {
        matches!(
            self,
            Self::InviteNotFound
                | Self::TokenAlreadyUsed
                | Self::TokenExpired
                | Self::InviteRefused
        )
    }
}

impl std::fmt::Display for TeamError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownApp(app) => write!(formatter, "unknown app: {app}"),
            Self::SeatLimitExceeded => formatter.write_str("subscription seat limit exceeded"),
            Self::Forbidden => formatter.write_str("permission denied"),
            Self::UserNotFound => formatter.write_str("user not found"),
            Self::InactiveMember => formatter.write_str("not an active member of this business"),
            Self::PermissionNotFound => formatter.write_str("user app permission not found"),
            Self::GroupNotFound => formatter.write_str("group not found"),
            Self::DelegationCeiling => {
                formatter.write_str("authorization exceeds delegation ceiling")
            }
            Self::InviteNotFound => formatter.write_str("invitation not found"),
            Self::TokenAlreadyUsed => formatter.write_str("invite token already used"),
            Self::TokenExpired => formatter.write_str("invite token expired"),
            Self::InviteRefused => formatter.write_str("invitation refused"),
            Self::AlreadyMember => formatter.write_str("already a member of this business"),
            Self::AddressRefused => {
                formatter.write_str("This address cannot be invited. Check it for typing mistakes")
            }
            Self::NoPendingInvitation => formatter.write_str("no pending invitation"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for TeamError {}

impl From<String> for TeamError {
    fn from(message: String) -> Self {
        match message.as_str() {
            "permission denied" => Self::Forbidden,
            "user not found" => Self::UserNotFound,
            "group not found" => Self::GroupNotFound,
            "authorization exceeds delegation ceiling" => Self::DelegationCeiling,
            "invite token already used" => Self::TokenAlreadyUsed,
            "invite token expired" => Self::TokenExpired,
            "invitation not found" => Self::InviteNotFound,
            "user app permission not found" => Self::PermissionNotFound,
            _ => Self::Other(message),
        }
    }
}
