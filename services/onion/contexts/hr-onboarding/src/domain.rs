use std::fmt;

use chrono::NaiveDateTime;
use url::Url;

pub const TRIGGER_TYPE_HIRE: &str = "hire";
pub const TRIGGER_TYPE_TERMINATE: &str = "terminate";
pub const TRIGGER_TYPE_TERMINATION: &str = "termination";
pub const TRIGGER_TYPE_TRANSFER: &str = "transfer";
pub const TRIGGER_TYPE_PROMOTION: &str = "promotion";
pub const TRIGGER_TYPE_ONBOARDING: &str = "onboarding";
pub const TRIGGER_TYPE_OFFBOARDING: &str = "offboarding";

pub const CHECKLIST_STATUS_PENDING: &str = "pending";
pub const CHECKLIST_STATUS_IN_PROGRESS: &str = "in_progress";
pub const CHECKLIST_STATUS_COMPLETED: &str = "completed";
pub const CHECKLIST_STATUS_CANCELED: &str = "canceled";

pub const ITEM_STATUS_PENDING: &str = "pending";
pub const ITEM_STATUS_COMPLETED: &str = "complete";
pub const ITEM_STATUS_COMPLETED_LEGACY: &str = "completed";
pub const ITEM_STATUS_SKIPPED: &str = "skipped";

pub const ASSIGNEE_ROLE_HR: &str = "hr";
pub const ASSIGNEE_ROLE_MANAGER: &str = "manager";
pub const ASSIGNEE_ROLE_EMPLOYEE: &str = "employee";
pub const ASSIGNEE_ROLE_IT: &str = "it";
pub const ASSIGNEE_ROLE_FINANCE: &str = "finance";

pub const PERMISSION_MANAGE_EMPLOYEES: &str = "hr:employees:manage";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnboardingError {
    TemplateNotFound,
    ChecklistNotFound,
    ChecklistItemNotFound,
    ChecklistAlreadyCompleted,
    ChecklistAccessDenied,
    EmployeeNotFound,
    InvalidAttachmentURL,
    EmptyTemplateName,
    InvalidTriggerType,
    EmptyItemTitle,
    InvalidChecklistStatus,
    InvalidItemStatus,
    InvalidAssigneeRole,
    Other(String),
}

impl fmt::Display for OnboardingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TemplateNotFound => formatter.write_str("checklist template not found"),
            Self::ChecklistNotFound => formatter.write_str("employee checklist not found"),
            Self::ChecklistItemNotFound => formatter.write_str("checklist item not found"),
            Self::ChecklistAlreadyCompleted => {
                formatter.write_str("checklist item is already completed")
            }
            Self::ChecklistAccessDenied => formatter.write_str("checklist item access denied"),
            Self::EmployeeNotFound => formatter.write_str("employee not found in business"),
            Self::InvalidAttachmentURL => formatter.write_str("invalid checklist attachment URL"),
            Self::EmptyTemplateName => formatter.write_str("checklist template name is required"),
            Self::InvalidTriggerType => formatter.write_str("invalid trigger type"),
            Self::EmptyItemTitle => formatter.write_str("checklist item title is required"),
            Self::InvalidChecklistStatus => formatter.write_str("invalid checklist status"),
            Self::InvalidItemStatus => formatter.write_str("invalid checklist item status"),
            Self::InvalidAssigneeRole => formatter.write_str("invalid assignee role"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for OnboardingError {}

impl From<String> for OnboardingError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ChecklistTemplateRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub trigger_type: String,
    pub role_id: i64,
    pub items: Vec<ChecklistItemRecord>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ChecklistItemRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub template_id: i64,
    pub title: String,
    pub description: String,
    pub assignee_role: String,
    pub due_offset_days: i32,
    pub requires_attachment: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct EmployeeChecklistRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub template_id: i64,
    pub status: String,
    pub triggered_at: Option<NaiveDateTime>,
    pub items: Vec<EmployeeChecklistItemRecord>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct EmployeeChecklistItemRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_checklist_id: i64,
    pub checklist_item_id: i64,
    pub assigned_to_employee_id: i64,
    pub due_date: String,
    pub status: String,
    pub completed_at: Option<NaiveDateTime>,
    pub completed_by: i64,
    pub attachment_url: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ListTemplatesParams {
    pub limit: i32,
    pub offset: i32,
    pub trigger_type: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ListEmployeeChecklistsParams {
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct CreateTemplateParams {
    pub name: String,
    pub trigger_type: String,
    pub role_id: i64,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateTemplateParams {
    pub name: String,
    pub trigger_type: Option<String>,
    pub role_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct CreateTemplateItemParams {
    pub title: String,
    pub description: String,
    pub assignee_role: String,
    pub due_offset_days: i32,
    pub requires_attachment: bool,
}

pub fn is_valid_trigger_type(value: &str) -> bool {
    matches!(
        value,
        TRIGGER_TYPE_HIRE
            | TRIGGER_TYPE_TERMINATE
            | TRIGGER_TYPE_TERMINATION
            | TRIGGER_TYPE_TRANSFER
            | TRIGGER_TYPE_PROMOTION
            | TRIGGER_TYPE_ONBOARDING
            | TRIGGER_TYPE_OFFBOARDING
    )
}

pub fn validate_attachment_url(raw: &str) -> Result<(), OnboardingError> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 2048 {
        return Err(OnboardingError::InvalidAttachmentURL);
    }
    let parsed = Url::parse(raw).map_err(|_| OnboardingError::InvalidAttachmentURL)?;
    if parsed.host_str().map(str::is_empty).unwrap_or(true)
        || (parsed.scheme() != "http" && parsed.scheme() != "https")
    {
        return Err(OnboardingError::InvalidAttachmentURL);
    }
    Ok(())
}

pub fn is_valid_checklist_status(status: &str) -> bool {
    matches!(
        status,
        CHECKLIST_STATUS_PENDING
            | CHECKLIST_STATUS_IN_PROGRESS
            | CHECKLIST_STATUS_COMPLETED
            | CHECKLIST_STATUS_CANCELED
    )
}

pub fn is_valid_item_status(status: &str) -> bool {
    matches!(
        status,
        ITEM_STATUS_PENDING
            | ITEM_STATUS_COMPLETED
            | ITEM_STATUS_COMPLETED_LEGACY
            | ITEM_STATUS_SKIPPED
    )
}

pub fn is_valid_assignee_role(role: &str) -> bool {
    matches!(
        role,
        ASSIGNEE_ROLE_HR
            | ASSIGNEE_ROLE_MANAGER
            | ASSIGNEE_ROLE_EMPLOYEE
            | ASSIGNEE_ROLE_IT
            | ASSIGNEE_ROLE_FINANCE
    )
}

pub fn validate_create_template_params(
    name: &str,
    trigger_type: &str,
) -> Result<(), OnboardingError> {
    if name.trim().is_empty() {
        return Err(OnboardingError::EmptyTemplateName);
    }
    if !trigger_type.is_empty() && !is_valid_trigger_type(trigger_type) {
        return Err(OnboardingError::InvalidTriggerType);
    }
    Ok(())
}

pub fn validate_create_template_item_params(
    params: &CreateTemplateItemParams,
) -> Result<(), OnboardingError> {
    if params.title.trim().is_empty() {
        return Err(OnboardingError::EmptyItemTitle);
    }
    if !params.assignee_role.is_empty() && !is_valid_assignee_role(&params.assignee_role) {
        return Err(OnboardingError::InvalidAssigneeRole);
    }
    Ok(())
}
