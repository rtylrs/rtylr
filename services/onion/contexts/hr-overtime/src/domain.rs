use chrono::{NaiveDate, NaiveDateTime};

pub const OVERTIME_STATUS_PENDING: &str = "pending";
pub const OVERTIME_STATUS_APPROVED: &str = "approved";
pub const OVERTIME_STATUS_REJECTED: &str = "rejected";

pub const PERMISSION_MANAGE_EMPLOYEES: &str = "manage_employees";
pub const PERMISSION_MANAGE_HR_CONFIG: &str = "manage_hr_config";
pub const PERMISSION_APPROVE_OVERTIME: &str = "approve_overtime";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OvertimeError {
    ConfigNotFound,
    PayrollConfigMissing,
    RequestNotFound,
    RequestNotPending,
    AccessDenied,
    ApproverNotAllowed,
    SelfApproval,
    ApprovalChainNotConfigured,
    RejectionReason,
    EmployeeNotFound,
    InvalidStatus,
    NegativeExtraMinutes,
    NegativeMultiplier,
    EmptyDate,
    Other(String),
}

impl From<String> for OvertimeError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

pub fn is_valid_overtime_status(status: &str) -> bool {
    matches!(
        status,
        OVERTIME_STATUS_PENDING | OVERTIME_STATUS_APPROVED | OVERTIME_STATUS_REJECTED
    )
}

pub fn validate_overtime_request(req: &OvertimeRequestRecord) -> Result<(), OvertimeError> {
    if req.date.trim().is_empty() {
        return Err(OvertimeError::EmptyDate);
    }
    if req.planned_extra_minutes <= 0 {
        return Err(OvertimeError::NegativeExtraMinutes);
    }
    if !is_valid_overtime_status(&req.status) {
        return Err(OvertimeError::InvalidStatus);
    }
    Ok(())
}

pub fn validate_overtime_config(cfg: &OvertimeConfigRecord) -> Result<(), OvertimeError> {
    if cfg.default_multiplier <= 0.0 {
        return Err(OvertimeError::NegativeMultiplier);
    }
    Ok(())
}

pub fn validate_overtime_decision(
    approved: bool,
    rejection_reason: &str,
) -> Result<(), OvertimeError> {
    if !approved && rejection_reason.trim().is_empty() {
        return Err(OvertimeError::RejectionReason);
    }
    Ok(())
}

pub fn normalize_overtime_list_params(
    mut params: ListOvertimeRequestsParams,
) -> ListOvertimeRequestsParams {
    if let Some(employee_id) = params.employee_id {
        params.employee_id = Some(employee_id);
    }
    if let Some(status) = params.status.as_deref() {
        let normalized = status.trim().to_lowercase();
        if normalized.is_empty() {
            params.status = None;
        } else {
            params.status = Some(normalized);
        }
    }
    if params.offset < 0 {
        params.offset = 0;
    }
    params
}

#[derive(Debug, Clone, Default)]
pub struct OvertimeRequestRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub date: String,
    pub planned_extra_minutes: i32,
    pub reason: String,
    pub status: String,
    pub current_approval_level: i32,
    pub rejection_reason: String,
    pub approved_by: i64,
    pub multiplier_applied: f64,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct OvertimeConfigRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub daily_threshold_minutes: i32,
    pub default_multiplier: f64,
    pub auto_detect_enabled: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct OvertimeDetectionCandidate {
    pub employee_id: i64,
    pub date: String,
    pub extra_minutes: i32,
}

#[derive(Debug, Clone, Default)]
pub struct ListOvertimeRequestsParams {
    pub employee_id: Option<i64>,
    pub status: Option<String>,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalChainInfo {
    pub total_levels: i32,
    pub levels: Vec<ApprovalLevelInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalLevelInfo {
    pub level_order: i32,
    pub approver_type: String,
    pub approver_role_id: i64,
    pub approver_employee_id: i64,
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
