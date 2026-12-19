use chrono::NaiveDate;
use serde_json::{Map, Value};

pub const REPORT_TYPE_HEADCOUNT: &str = "headcount";
pub const REPORT_TYPE_ATTENDANCE_SUMMARY: &str = "attendance_summary";
pub const REPORT_TYPE_LEAVE_SUMMARY: &str = "leave_summary";
pub const REPORT_TYPE_PAYROLL_SUMMARY: &str = "payroll_summary";
pub const REPORT_TYPE_OVERTIME_SUMMARY: &str = "overtime_summary";
pub const REPORT_TYPE_TIMESHEET_SUMMARY: &str = "timesheet_summary";

pub const MAX_REPORT_ROWS: usize = 5000;

pub fn is_supported_report_type(report_type: &str) -> bool {
    matches!(
        report_type,
        REPORT_TYPE_HEADCOUNT
            | REPORT_TYPE_ATTENDANCE_SUMMARY
            | REPORT_TYPE_LEAVE_SUMMARY
            | REPORT_TYPE_PAYROLL_SUMMARY
            | REPORT_TYPE_OVERTIME_SUMMARY
            | REPORT_TYPE_TIMESHEET_SUMMARY
    )
}

#[derive(Debug, Clone, Default)]
pub struct ReportParams {
    pub actor_id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub date_from: Option<NaiveDate>,
    pub date_to: Option<NaiveDate>,
    pub location_id: Option<i64>,
    pub department_id: Option<i64>,
    pub employee_id: Option<i64>,
    pub format: String,
}

pub type ReportRow = Map<String, Value>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
    UnsupportedReportType,
    GenerationFailed,
    ReportTooLarge,
}

impl std::fmt::Display for ReportError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedReportType => formatter.write_str("unsupported report type"),
            Self::GenerationFailed => formatter.write_str("report generation failed"),
            Self::ReportTooLarge => {
                formatter.write_str("report exceeds the maximum interactive row limit")
            }
        }
    }
}

impl std::error::Error for ReportError {}
