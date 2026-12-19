use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberLocationError {
    InvalidAssignment,
    Other(String),
}

impl From<String> for MemberLocationError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

impl std::fmt::Display for MemberLocationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidAssignment => write!(formatter, "invalid POS location assignment"),
            Self::Other(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for MemberLocationError {}

#[derive(Debug, Clone, Default)]
pub struct MyLocation {
    pub location_id: i64,
    pub name: String,
    pub address: String,
    pub phone: String,
}

#[derive(Debug, Clone, Default)]
pub struct RosterEntry {
    pub user_id: i64,
    pub name: String,
    pub has_pin: bool,
    pub is_manager: bool,
    pub pos_role: String,
}

#[derive(Debug, Clone, Default)]
pub struct MemberLocation {
    pub id: i64,
    pub business_id: i64,
    pub user_id: i64,
    pub location_id: i64,
    pub can_manage_pos_users: bool,
    pub can_manage_terminals: bool,
    pub can_view_reports: bool,
    pub created_at: Option<NaiveDateTime>,
}

impl MemberLocation {
    pub fn has_management_privileges(&self) -> bool {
        self.can_manage_pos_users || self.can_manage_terminals
    }
}

#[derive(Debug, Clone, Default)]
pub struct MemberLocationInput {
    pub business_id: i64,
    pub user_id: i64,
    pub location_id: i64,
    pub can_manage_pos_users: bool,
    pub can_manage_terminals: bool,
    pub can_view_reports: bool,
}

impl MemberLocationInput {
    pub fn validate(&self) -> Result<(), String> {
        if self.business_id == 0 {
            return Err("business id is required".to_string());
        }
        if self.user_id == 0 {
            return Err("user id is required".to_string());
        }
        if self.location_id == 0 {
            return Err("location id is required".to_string());
        }
        Ok(())
    }
}
