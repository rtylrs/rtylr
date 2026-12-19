use chrono::{NaiveDate, NaiveDateTime};

pub const ENTRY_STATUS_DRAFT: &str = "draft";
pub const ENTRY_STATUS_APPROVED: &str = "approved";
pub const ENTRY_STATUS_REJECTED: &str = "rejected";
pub const TIMESHEET_STATUS_DRAFT: &str = "draft";
pub const TIMESHEET_STATUS_SUBMITTED: &str = "submitted";
pub const TIMESHEET_STATUS_LOCKED: &str = "locked";
pub const ENTRY_SOURCE_MANUAL: &str = "manual";
pub const PERMISSION_MANAGE_EMPLOYEES: &str = "manage_employees";
pub const PERMISSION_APPROVE_TIME_OFF: &str = "approve_time_off";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeError {
    TimesheetNotFound,
    TimesheetAlreadySubmitted,
    TimesheetNotPending,
    TimesheetAccessDenied,
    TimesheetApproverNotAllowed,
    TimesheetSelfApproval,
    TimeEntryNotFound,
    TimeEntryAccessDenied,
    InvoiceNotFound,
    ApprovalChainNotConfigured,
    InvalidDuration,
    DateInLockedPeriod,
    EmployeeNotFound,
    Other(String),
}

impl From<String> for TimeError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct TimeEntryRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub timesheet_id: i64,
    pub project_id: i64,
    pub task_id: i64,
    pub category_id: i64,
    pub date: String,
    pub duration_minutes: i32,
    pub start_time: String,
    pub end_time: String,
    pub description: String,
    pub is_billable: bool,
    pub status: String,
    pub rejection_reason: String,
    pub approved_by: i64,
    pub source: String,
    pub billable_invoice_id: i64,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct TimeEntryPatch {
    pub employee_id: Option<i64>,
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
    pub category_id: Option<i64>,
    pub date: Option<String>,
    pub duration_minutes: Option<i32>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub description: Option<String>,
    pub is_billable: Option<bool>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TimesheetRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub period_start: String,
    pub period_end: String,
    pub status: String,
    pub current_approval_level: i32,
    pub submitted_at: Option<NaiveDateTime>,
    pub total_minutes: i32,
    pub rejection_reason: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalLevelInfo {
    pub level_order: i32,
    pub approver_type: String,
    pub approver_role_id: i64,
    pub approver_employee_id: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalChainInfo {
    pub total_levels: i32,
    pub levels: Vec<ApprovalLevelInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct ListTimeEntriesParams {
    pub employee_id: Option<i64>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub project_id: Option<i64>,
    pub is_billable: Option<bool>,
    pub status: Option<String>,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct ListTimesheetsParams {
    pub employee_id: Option<i64>,
    pub status: Option<String>,
    pub limit: i32,
    pub offset: i32,
}

pub fn parse_date_strict(value: &str) -> Option<NaiveDate> {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}
