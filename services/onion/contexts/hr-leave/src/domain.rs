use std::collections::HashMap;
use std::fmt;

use chrono::{Duration, NaiveDate, NaiveDateTime};

pub const LEAVE_STATUS_PENDING: &str = "pending";
pub const LEAVE_STATUS_APPROVED: &str = "approved";
pub const LEAVE_STATUS_REJECTED: &str = "rejected";
pub const LEAVE_STATUS_CANCELED: &str = "canceled";

pub const ACCRUAL_RULE_NONE: &str = "none";
pub const ACCRUAL_RULE_MONTHLY: &str = "monthly";
pub const ACCRUAL_RULE_ANNUAL: &str = "annual";

pub const PERMISSION_REQUEST_TIME_OFF: &str = "request_time_off";
pub const PERMISSION_APPROVE_TIME_OFF: &str = "approve_time_off";
pub const DASH_PERMISSION_APPROVE_TIME_OFF: &str = "hr:time_off:approve";

pub const LEAVE_NOTICE_REQUESTED: &str = "requested";
pub const LEAVE_NOTICE_APPROVED: &str = "approved";
pub const LEAVE_NOTICE_REJECTED: &str = "rejected";

#[derive(Debug, Clone, PartialEq)]
pub struct LeaveBalanceError {
    pub insufficiency: bool,
    pub leave_type_name: String,
    pub year: i32,
    pub entitled_days: f64,
    pub remaining_days: f64,
    pub requested_days: f64,
}

impl LeaveBalanceError {
    pub fn insufficient(
        year: i32,
        entitled_days: f64,
        remaining_days: f64,
        requested_days: f64,
    ) -> Self {
        Self {
            insufficiency: true,
            leave_type_name: String::new(),
            year,
            entitled_days,
            remaining_days,
            requested_days,
        }
    }

    pub fn not_found(year: i32, requested_days: f64) -> Self {
        Self {
            insufficiency: false,
            leave_type_name: String::new(),
            year,
            entitled_days: 0.0,
            remaining_days: 0.0,
            requested_days,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LeaveError {
    LeaveTypeNotFound,
    InsufficientLeaveBalance,
    LeaveNotConfigured,
    LeaveRequestNotFound,
    LeaveRequestNotPending,
    LeaveBalanceNotFound,
    LeaveConflict,
    ApprovalChainNotConfigured,
    LeaveAccessDenied,
    LeaveApproverNotAllowed,
    LeaveSelfApproval,
    InvalidDateRange,
    InsufficientNotice,
    NegativeLeavePolicyLimit,
    InvalidCalendarLocation,
    EmptyLeaveTypeUpdate,
    EmptyLeaveTypeName,
    NegativeAccrual,
    InvalidAccrualRule,
    Balance(LeaveBalanceError),
    Other(String),
}

impl fmt::Display for LeaveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LeaveTypeNotFound => formatter.write_str("leave type not found"),
            Self::InsufficientLeaveBalance => formatter.write_str("insufficient leave balance"),
            Self::LeaveNotConfigured => {
                formatter.write_str("leave types not configured for this company")
            }
            Self::LeaveRequestNotFound => formatter.write_str("leave request not found"),
            Self::LeaveRequestNotPending => {
                formatter.write_str("leave request is no longer pending")
            }
            Self::LeaveBalanceNotFound => formatter.write_str("leave balance not found"),
            Self::LeaveConflict => formatter
                .write_str("leave request overlaps with existing approved or pending leave"),
            Self::ApprovalChainNotConfigured => {
                formatter.write_str("approval chain not configured for leave requests")
            }
            Self::LeaveAccessDenied => formatter.write_str("leave access denied"),
            Self::LeaveApproverNotAllowed => {
                formatter.write_str("approver is not allowed by the leave approval chain")
            }
            Self::LeaveSelfApproval => {
                formatter.write_str("employees cannot approve their own leave requests")
            }
            Self::InvalidDateRange => {
                formatter.write_str("start date must be before or equal to end date")
            }
            Self::InsufficientNotice => {
                formatter.write_str("insufficient notice period for this leave type")
            }
            Self::NegativeLeavePolicyLimit => {
                formatter.write_str("leave policy day limits must be non-negative")
            }
            Self::InvalidCalendarLocation => {
                formatter.write_str("location_id must be non-negative")
            }
            Self::EmptyLeaveTypeUpdate => {
                formatter.write_str("at least one leave type field is required")
            }
            Self::EmptyLeaveTypeName => formatter.write_str("leave type name is required"),
            Self::NegativeAccrual => formatter.write_str("accrual amount must be non-negative"),
            Self::InvalidAccrualRule => formatter.write_str("invalid accrual rule"),
            Self::Balance(error) => write!(
                formatter,
                "{}: {} {}",
                if error.insufficiency {
                    "insufficient leave balance"
                } else {
                    "leave balance not found"
                },
                error.leave_type_name,
                error.year
            ),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for LeaveError {}

impl From<String> for LeaveError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct LeaveTypeRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub is_paid: bool,
    pub requires_approval: bool,
    pub accrual_rule: String,
    pub accrual_amount: f64,
    pub max_carryover_days: i32,
    pub min_notice_days: i32,
    pub requires_documentation_after_days: i32,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct LeaveTypePatch {
    pub name: Option<String>,
    pub is_paid: Option<bool>,
    pub requires_approval: Option<bool>,
    pub accrual_rule: Option<String>,
    pub accrual_amount: Option<f64>,
    pub max_carryover_days: Option<i32>,
    pub min_notice_days: Option<i32>,
    pub requires_documentation_after_days: Option<i32>,
    pub is_active: Option<bool>,
}

impl LeaveTypePatch {
    pub fn empty(&self) -> bool {
        self.name.is_none()
            && self.is_paid.is_none()
            && self.requires_approval.is_none()
            && self.accrual_rule.is_none()
            && self.accrual_amount.is_none()
            && self.max_carryover_days.is_none()
            && self.min_notice_days.is_none()
            && self.requires_documentation_after_days.is_none()
            && self.is_active.is_none()
    }
}

pub fn apply_leave_type_patch(
    mut current: LeaveTypeRecord,
    patch: &LeaveTypePatch,
) -> LeaveTypeRecord {
    if let Some(value) = &patch.name {
        current.name = value.clone();
    }
    if let Some(value) = patch.is_paid {
        current.is_paid = value;
    }
    if let Some(value) = patch.requires_approval {
        current.requires_approval = value;
    }
    if let Some(value) = &patch.accrual_rule {
        current.accrual_rule = value.clone();
    }
    if let Some(value) = patch.accrual_amount {
        current.accrual_amount = value;
    }
    if let Some(value) = patch.max_carryover_days {
        current.max_carryover_days = value;
    }
    if let Some(value) = patch.min_notice_days {
        current.min_notice_days = value;
    }
    if let Some(value) = patch.requires_documentation_after_days {
        current.requires_documentation_after_days = value;
    }
    if let Some(value) = patch.is_active {
        current.is_active = value;
    }
    current
}

#[derive(Debug, Clone, Default)]
pub struct LeaveRequestRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub leave_type_id: i64,
    pub start_date: String,
    pub end_date: String,
    pub total_days: f64,
    pub notes: String,
    pub status: String,
    pub current_approval_level: i32,
    pub rejection_reason: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub employee_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct LeaveBalanceRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub leave_type_id: i64,
    pub year: i32,
    pub entitled_days: f64,
    pub used_days: f64,
    pub pending_days: f64,
    pub last_accrual_month: i32,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub employee_name: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LeaveDayAllocation {
    pub year: i32,
    pub days: f64,
}

#[derive(Debug, Clone, Default)]
pub struct ListLeaveTypesParams {
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct ListLeaveRequestsParams {
    pub employee_id: i64,
    pub status: String,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct LeaveCalendarParams {
    pub location_id: i64,
    pub date_from: String,
    pub date_to: String,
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

#[derive(Debug, Clone, Default)]
pub struct EmployeeRef {
    pub id: i64,
    pub user_id: i64,
}

#[derive(Debug, Clone)]
pub struct FutureYearSeed {
    pub year: i32,
    pub allowances: HashMap<i64, f64>,
}

pub fn yearly_allowance(leave_type: &LeaveTypeRecord) -> Option<f64> {
    if leave_type.accrual_amount <= 0.0 {
        return None;
    }
    match leave_type.accrual_rule.as_str() {
        ACCRUAL_RULE_ANNUAL => Some(leave_type.accrual_amount),
        ACCRUAL_RULE_MONTHLY => Some(12.0 * leave_type.accrual_amount),
        _ => None,
    }
}

pub fn validate_leave_type(leave_type: &LeaveTypeRecord) -> Result<(), LeaveError> {
    if leave_type.name.trim().is_empty() {
        return Err(LeaveError::EmptyLeaveTypeName);
    }
    if leave_type.accrual_amount < 0.0 {
        return Err(LeaveError::NegativeAccrual);
    }
    if leave_type.max_carryover_days < 0
        || leave_type.min_notice_days < 0
        || leave_type.requires_documentation_after_days < 0
    {
        return Err(LeaveError::NegativeLeavePolicyLimit);
    }
    let rule = leave_type.accrual_rule.trim().to_lowercase();
    if !rule.is_empty() && !is_valid_accrual_rule(&rule) {
        return Err(LeaveError::InvalidAccrualRule);
    }
    Ok(())
}

pub fn parse_leave_date(value: &str) -> Result<NaiveDate, LeaveError> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| LeaveError::InvalidDateRange)
}

pub fn validate_date_range(start_date: &str, end_date: &str) -> Result<(), LeaveError> {
    let start = parse_leave_date(start_date)?;
    let end = parse_leave_date(end_date)?;
    if end < start {
        return Err(LeaveError::InvalidDateRange);
    }
    Ok(())
}

pub fn is_valid_leave_status(status: &str) -> bool {
    matches!(
        status,
        LEAVE_STATUS_PENDING
            | LEAVE_STATUS_APPROVED
            | LEAVE_STATUS_REJECTED
            | LEAVE_STATUS_CANCELED
    )
}

pub fn is_valid_accrual_rule(rule: &str) -> bool {
    matches!(
        rule,
        ACCRUAL_RULE_NONE | ACCRUAL_RULE_MONTHLY | ACCRUAL_RULE_ANNUAL
    )
}

pub fn remaining_balance(balance: &LeaveBalanceRecord) -> f64 {
    balance.entitled_days - balance.used_days - balance.pending_days
}

pub fn leave_day_allocations(start: NaiveDate, end: NaiveDate) -> Vec<LeaveDayAllocation> {
    let mut allocations = Vec::new();
    let mut current = start;
    while current <= end {
        let year_end = NaiveDate::from_ymd_opt(current.year(), 12, 31).unwrap_or(end);
        let segment_end = if end < year_end { end } else { year_end };
        let days = (segment_end - current).num_days() + 1;
        allocations.push(LeaveDayAllocation {
            year: current.year(),
            days: days as f64,
        });
        let Some(next) = segment_end.checked_add_signed(Duration::days(1)) else {
            break;
        };
        current = next;
    }
    allocations
}

pub fn total_allocated_days(allocations: &[LeaveDayAllocation]) -> f64 {
    allocations.iter().map(|allocation| allocation.days).sum()
}

pub fn format_leave_days(days: f64) -> String {
    let days = if days < 0.0 { 0.0 } else { days };
    if days == 0.0 {
        return "0".to_string();
    }
    format!("{days}")
}

use chrono::Datelike;
