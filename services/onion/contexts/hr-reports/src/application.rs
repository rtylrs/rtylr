use std::sync::Arc;

use async_trait::async_trait;
use onion_hr_core::application::CoreService;
use onion_platform::tenant::TenantResolver;

use crate::domain::{
    is_supported_report_type, ReportError, ReportParams, ReportRow, MAX_REPORT_ROWS,
    REPORT_TYPE_ATTENDANCE_SUMMARY, REPORT_TYPE_HEADCOUNT, REPORT_TYPE_LEAVE_SUMMARY,
    REPORT_TYPE_OVERTIME_SUMMARY, REPORT_TYPE_PAYROLL_SUMMARY, REPORT_TYPE_TIMESHEET_SUMMARY,
};

#[async_trait]
pub trait ReportRepository: Send + Sync {
    async fn generate_headcount_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError>;
    async fn generate_attendance_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError>;
    async fn generate_leave_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError>;
    async fn generate_payroll_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError>;
    async fn generate_overtime_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError>;
    async fn generate_timesheet_summary_report(
        &self,
        business_id: i64,
        params: &ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError>;
}

pub struct ReportService {
    repository: Arc<dyn ReportRepository>,
    tenant: Arc<dyn TenantResolver>,
    core: Option<Arc<CoreService>>,
}

impl ReportService {
    pub fn new(
        repository: Arc<dyn ReportRepository>,
        tenant: Arc<dyn TenantResolver>,
        core: Option<Arc<CoreService>>,
    ) -> Self {
        Self {
            repository,
            tenant,
            core,
        }
    }

    pub fn core(&self) -> Option<&Arc<CoreService>> {
        self.core.as_ref()
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn generate_report(
        &self,
        business_id: i64,
        report_type: &str,
        params: ReportParams,
    ) -> Result<Vec<ReportRow>, ReportError> {
        if !is_supported_report_type(report_type) {
            return Err(ReportError::UnsupportedReportType);
        }
        let rows = match report_type {
            REPORT_TYPE_HEADCOUNT => {
                self.repository
                    .generate_headcount_report(business_id, &params)
                    .await?
            }
            REPORT_TYPE_ATTENDANCE_SUMMARY => {
                self.repository
                    .generate_attendance_summary_report(business_id, &params)
                    .await?
            }
            REPORT_TYPE_LEAVE_SUMMARY => {
                self.repository
                    .generate_leave_summary_report(business_id, &params)
                    .await?
            }
            REPORT_TYPE_PAYROLL_SUMMARY => {
                self.repository
                    .generate_payroll_summary_report(business_id, &params)
                    .await?
            }
            REPORT_TYPE_OVERTIME_SUMMARY => {
                self.repository
                    .generate_overtime_summary_report(business_id, &params)
                    .await?
            }
            REPORT_TYPE_TIMESHEET_SUMMARY => {
                self.repository
                    .generate_timesheet_summary_report(business_id, &params)
                    .await?
            }
            _ => return Err(ReportError::UnsupportedReportType),
        };
        if rows.len() > MAX_REPORT_ROWS {
            return Err(ReportError::ReportTooLarge);
        }
        Ok(rows)
    }
}
