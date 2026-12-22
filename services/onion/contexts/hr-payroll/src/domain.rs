use chrono::{Datelike, NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, Default)]
pub struct PayrollConfigRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub period_type: String,
    pub pay_day_of_month: i32,
    pub overtime_enabled: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct PayrollRunRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub period_start: String,
    pub period_end: String,
    pub status: String,
    pub created_by: i64,
    pub approved_by: i64,
    pub exported_at: Option<NaiveDateTime>,
    pub total_gross_cents: i64,
    pub total_net_cents: i64,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct PayrollEntryRecord {
    pub id: i64,
    pub owner_id: i64,
    pub payroll_run_id: i64,
    pub employee_id: i64,
    pub hours_worked: f64,
    pub overtime_hours: f64,
    pub base_pay_cents: i64,
    pub overtime_pay_cents: i64,
    pub bonuses_cents: i64,
    pub deductions_cents: i64,
    pub net_pay_cents: i64,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct TimesheetSummary {
    pub employee_id: i64,
    pub total_minutes: i32,
}

#[derive(Debug, Clone, Default)]
pub struct OvertimeSummary {
    pub employee_id: i64,
    pub total_minutes: i32,
    pub weighted_minutes: f64,
    pub unweighted_minutes: f64,
}

#[derive(Debug, Clone, Default)]
pub struct EmployeePayInfo {
    pub employee_id: i64,
    pub pay_type: String,
    pub hourly_rate_cents: i64,
    pub monthly_salary_cents: i64,
}

#[derive(Debug, Clone, Default)]
pub struct LegacyPayrollRecord {
    pub id: i64,
    pub owner_id: i64,
    pub staff_id: i64,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub period_label: String,
    pub regular_hours: f64,
    pub overtime_hours: f64,
    pub base_pay: f64,
    pub overtime_pay: f64,
    pub bonuses: f64,
    pub deductions: f64,
    pub tax_withheld: f64,
    pub net_pay: f64,
    pub status: String,
    pub paid_at: Option<NaiveDateTime>,
    pub notes: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ShiftSummary {
    pub staff_id: i64,
    pub total_hours: f64,
    pub total_overtime_hours: f64,
}

#[derive(Debug, Clone, Default)]
pub struct StaffPayRates {
    pub salary: f64,
    pub hourly_rate: f64,
    pub overtime_rate: f64,
}

#[derive(Debug, Clone, Default)]
pub struct PayrollRecordInput {
    pub staff_id: i64,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub period_label: String,
    pub regular_hours: f64,
    pub overtime_hours: f64,
    pub base_pay: f64,
    pub overtime_pay: f64,
    pub net_pay: f64,
}

#[derive(Debug, Clone, Default)]
pub struct PayrollJournalEntry {
    pub owner_id: i64,
    pub business_id: i64,
    pub run_id: i64,
    pub period_start: String,
    pub period_end: String,
    pub total_gross: f64,
    pub total_net: f64,
}

#[derive(Debug, Clone, Default)]
pub struct NotificationEvent {
    pub owner_id: i64,
    pub event_type: String,
    pub subject: String,
    pub payload: serde_json::Map<String, serde_json::Value>,
    pub user_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayrollError {
    PayrollNotConfigured,
    PayrollRunNotFound,
    PayrollAlreadyExported,
    PayrollExportInProgress,
    PayrollRunAlreadyExists,
    OvertimeConfigMissing,
    OvertimeRateMissing,
    ApprovalChainNotConfigured,
    PayrollApprovalChainInvalid,
    PayrollSelfApproval,
    PayrollApproverNotAllowed,
    PayrollRunNotApprovable,
    PayrollEmployeeInactive,
    InvalidDateRange,
    PayrollRunNotApproved,
    FinanceIntegrationUnavailable,
    PayrollAccountUnavailable,
    PayrollNothingToPost,
    PeriodAlreadyPaid,
    PeriodConflict,
    RecordNotFound,
    RecordAlreadyPaid,
    RecordHasPaidSibling,
    Other(String),
}

impl std::fmt::Display for PayrollError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PayrollNotConfigured => {
                formatter.write_str("payroll not configured for this company")
            }
            Self::PayrollRunNotFound => formatter.write_str("payroll run not found"),
            Self::PayrollAlreadyExported => {
                formatter.write_str("payroll run has already been exported")
            }
            Self::PayrollExportInProgress => {
                formatter.write_str("payroll run export is already in progress")
            }
            Self::PayrollRunAlreadyExists => {
                formatter.write_str("a payroll run already exists for this period")
            }
            Self::OvertimeConfigMissing => {
                formatter.write_str("overtime is enabled but overtime rates are not configured")
            }
            Self::OvertimeRateMissing => {
                formatter.write_str("approved overtime has no hourly rate")
            }
            Self::ApprovalChainNotConfigured => {
                formatter.write_str("approval chain not configured for payroll")
            }
            Self::PayrollApprovalChainInvalid => formatter
                .write_str("payroll approval requires exactly one configured approval level"),
            Self::PayrollSelfApproval => {
                formatter.write_str("payroll run creator cannot approve the same run")
            }
            Self::PayrollApproverNotAllowed => {
                formatter.write_str("approver is not allowed by the payroll approval chain")
            }
            Self::PayrollRunNotApprovable => {
                formatter.write_str("payroll run is not in an approvable state")
            }
            Self::PayrollEmployeeInactive => {
                formatter.write_str("payroll run contains an inactive or missing employee")
            }
            Self::InvalidDateRange => formatter.write_str("period start must be before period end"),
            Self::PayrollRunNotApproved => {
                formatter.write_str("payroll run must be approved before export")
            }
            Self::FinanceIntegrationUnavailable => {
                formatter.write_str("finance integration is unavailable")
            }
            Self::PayrollAccountUnavailable => {
                formatter.write_str("a payroll account is missing or inactive")
            }
            Self::PayrollNothingToPost => formatter.write_str("payroll run has no pay to post"),
            Self::PeriodAlreadyPaid => formatter.write_str(
                "payroll for this period has already been paid and cannot be recalculated",
            ),
            Self::PeriodConflict => formatter.write_str(
                "payroll for this period changed while it was being written; retry the run",
            ),
            Self::RecordNotFound => formatter.write_str("payroll record not found"),
            Self::RecordAlreadyPaid => formatter.write_str("payroll record is already paid"),
            Self::RecordHasPaidSibling => formatter.write_str(
                "another payroll record for this staff member and period is already paid",
            ),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for PayrollError {}

impl From<String> for PayrollError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

pub fn dollars_to_cents(dollars: f64) -> i64 {
    (dollars * 100.0).round() as i64
}

pub fn cents_to_dollars(cents: i64) -> f64 {
    cents as f64 / 100.0
}

pub fn round_to_cents(amount: f64) -> f64 {
    (amount * 100.0).round() / 100.0
}

pub fn calculate_overtime_pay(
    hourly_rate_dollars: f64,
    weighted_minutes: f64,
    unweighted_minutes: f64,
    default_multiplier: f64,
) -> f64 {
    (weighted_minutes + unweighted_minutes * default_multiplier) / 60.0 * hourly_rate_dollars
}

pub fn calculate_pay_cents(base_pay: f64, overtime_pay: f64) -> (i64, i64, i64) {
    let base = dollars_to_cents(base_pay);
    let overtime = dollars_to_cents(overtime_pay);
    (base, overtime, base + overtime)
}

fn month_end(year: i32, month: u32) -> Option<NaiveDate> {
    let first_next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)?
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)?
    };
    first_next.pred_opt()
}

pub fn calculate_monthly_base_pay(
    monthly_salary: f64,
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> f64 {
    if end_date < start_date {
        return 0.0;
    }
    let mut base_pay = 0.0;
    let mut current = start_date;
    while current <= end_date {
        let Some(month_end_date) = month_end(current.year(), current.month()) else {
            break;
        };
        let segment_end = if end_date < month_end_date {
            end_date
        } else {
            month_end_date
        };
        let inclusive_days = (segment_end - current).num_days() + 1;
        base_pay += monthly_salary * inclusive_days as f64 / month_end_date.day() as f64;
        let Some(next) = segment_end.succ_opt() else {
            break;
        };
        current = next;
    }
    base_pay
}

fn days_in_year(year: i32) -> f64 {
    if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
        366.0
    } else {
        365.0
    }
}

pub fn calculate_annual_base_pay(
    annual_salary: f64,
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> f64 {
    if annual_salary <= 0.0 || end_date < start_date {
        return 0.0;
    }
    let mut base_pay = 0.0;
    let mut current = start_date;
    while current <= end_date {
        let Some(month_end_date) = month_end(current.year(), current.month()) else {
            break;
        };
        let segment_end = if end_date < month_end_date {
            end_date
        } else {
            month_end_date
        };
        let inclusive_days = (segment_end - current).num_days() + 1;
        base_pay += annual_salary * inclusive_days as f64 / days_in_year(current.year());
        let Some(next) = segment_end.succ_opt() else {
            break;
        };
        current = next;
    }
    base_pay
}
