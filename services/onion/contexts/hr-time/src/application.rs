use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Datelike;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::tenant::TenantResolver;

use crate::domain::{
    parse_date_strict, ApprovalChainInfo, ListTimeEntriesParams, ListTimesheetsParams,
    TimeEntryPatch, TimeEntryRecord, TimeError, TimesheetRecord, ENTRY_SOURCE_MANUAL,
    ENTRY_STATUS_DRAFT, PERMISSION_APPROVE_TIME_OFF, PERMISSION_MANAGE_EMPLOYEES,
    TIMESHEET_STATUS_DRAFT, TIMESHEET_STATUS_LOCKED, TIMESHEET_STATUS_SUBMITTED,
};

#[async_trait]
pub trait TimeRepository: Send + Sync {
    async fn list_time_entries(
        &self,
        business_id: i64,
        params: &ListTimeEntriesParams,
    ) -> Result<(Vec<TimeEntryRecord>, i64), TimeError>;
    async fn list_time_entries_in_periods(
        &self,
        business_id: i64,
        timesheets: &[TimesheetRecord],
    ) -> Result<Vec<TimeEntryRecord>, TimeError>;
    async fn get_time_entry(
        &self,
        business_id: i64,
        entry_id: i64,
    ) -> Result<TimeEntryRecord, TimeError>;
    async fn create_time_entry(
        &self,
        business_id: i64,
        entry: &TimeEntryRecord,
    ) -> Result<TimeEntryRecord, TimeError>;
    async fn update_time_entry(
        &self,
        business_id: i64,
        entry: &TimeEntryRecord,
    ) -> Result<TimeEntryRecord, TimeError>;
    async fn delete_time_entry(&self, business_id: i64, entry_id: i64) -> Result<(), TimeError>;

    async fn get_timesheet(
        &self,
        business_id: i64,
        timesheet_id: i64,
    ) -> Result<TimesheetRecord, TimeError>;
    async fn get_timesheet_for_period(
        &self,
        business_id: i64,
        employee_id: i64,
        period_start: &str,
    ) -> Result<Option<TimesheetRecord>, TimeError>;
    async fn create_timesheet(
        &self,
        business_id: i64,
        timesheet: &TimesheetRecord,
    ) -> Result<TimesheetRecord, TimeError>;
    async fn list_timesheets(
        &self,
        business_id: i64,
        params: &ListTimesheetsParams,
    ) -> Result<(Vec<TimesheetRecord>, i64), TimeError>;
    async fn submit_timesheet(
        &self,
        business_id: i64,
        timesheet_id: i64,
    ) -> Result<TimesheetRecord, TimeError>;
    async fn advance_approval_level(
        &self,
        business_id: i64,
        timesheet_id: i64,
        expected_level: i32,
        approver_id: i64,
    ) -> Result<TimesheetRecord, TimeError>;
    async fn lock_timesheet_with_approval_action(
        &self,
        business_id: i64,
        timesheet_id: i64,
        approver_id: i64,
        level: i32,
    ) -> Result<TimesheetRecord, TimeError>;
    async fn reject_timesheet(
        &self,
        business_id: i64,
        timesheet_id: i64,
        reason: &str,
    ) -> Result<TimesheetRecord, TimeError>;
    async fn mark_entries_invoiced(
        &self,
        business_id: i64,
        invoice_id: i64,
        entry_ids: &[i64],
    ) -> Result<i64, TimeError>;

    async fn employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, TimeError>;
    async fn employee_business_id(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<i64, TimeError>;
    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, TimeError>;
    async fn has_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, TimeError>;
    async fn get_approval_chain(
        &self,
        business_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainInfo>, TimeError>;
    async fn list_timesheet_business_ids(&self) -> Result<Vec<i64>, TimeError>;
    async fn list_unsubmitted_employees(
        &self,
        business_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<Vec<i64>, TimeError>;
}

#[async_trait]
pub trait InvoiceExistenceProvider: Send + Sync {
    async fn invoice_exists(&self, business_id: i64, invoice_id: i64) -> Result<bool, String>;
}

pub struct TimeService {
    repository: Arc<dyn TimeRepository>,
    tenant: Arc<dyn TenantResolver>,
    invoice_existence: Option<Arc<dyn InvoiceExistenceProvider>>,
}

pub async fn run_unsubmitted_timesheet_reminder(pool: &sqlx::MySqlPool) -> Result<(), TimeError> {
    let repository = crate::infrastructure::SqlxTimeRepository::new(pool.clone());
    run_unsubmitted_timesheet_reminder_with_repo(&repository).await
}

pub async fn run_unsubmitted_timesheet_reminder_with_repo(
    repository: &dyn TimeRepository,
) -> Result<(), TimeError> {
    let now = chrono::Utc::now().naive_utc();
    let today = now.date();
    let weekday = i64::from(today.weekday().number_from_monday());
    let this_monday = today - chrono::Duration::days(weekday - 1);
    let previous_monday = this_monday - chrono::Duration::days(7);
    let previous_sunday = previous_monday + chrono::Duration::days(6);
    let period_start = previous_monday.format("%Y-%m-%d").to_string();
    let period_end = previous_sunday.format("%Y-%m-%d").to_string();

    let business_ids = repository.list_timesheet_business_ids().await?;
    let business_count = business_ids.len();
    let mut candidate_count = 0usize;
    for business_id in business_ids {
        match repository
            .list_unsubmitted_employees(business_id, &period_start, &period_end)
            .await
        {
            Ok(employee_ids) => {
                if employee_ids.is_empty() {
                    continue;
                }
                candidate_count += employee_ids.len();
                eprintln!(
                    "timesheet reminders: unsubmitted employee candidates business_id={business_id} period_start={period_start} period_end={period_end} employee_ids={employee_ids:?} employee_count={}",
                    employee_ids.len()
                );
            }
            Err(error) => {
                eprintln!(
                    "timesheet reminders: failed to list unsubmitted employees business_id={business_id} period_start={period_start} period_end={period_end}: {error:?}"
                );
            }
        }
    }
    eprintln!(
        "timesheet reminders: scan completed business_count={business_count} candidate_count={candidate_count} period_start={period_start} period_end={period_end}"
    );
    Ok(())
}

impl TimeService {
    pub fn new(repository: Arc<dyn TimeRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            invoice_existence: None,
        }
    }

    pub fn set_invoice_existence_provider(&mut self, provider: Arc<dyn InvoiceExistenceProvider>) {
        self.invoice_existence = Some(provider);
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn run_unsubmitted_timesheet_reminder(&self) -> Result<(), TimeError> {
        run_unsubmitted_timesheet_reminder_with_repo(self.repository.as_ref()).await
    }

    pub async fn list_time_entries(
        &self,
        business_id: i64,
        mut params: ListTimeEntriesParams,
    ) -> Result<(Vec<TimeEntryRecord>, i64), TimeError> {
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        if params.offset < 0 {
            params.offset = 0;
        }
        self.repository
            .list_time_entries(business_id, &params)
            .await
    }

    /// The entries shown under each timesheet, in the order the timesheets were given.
    pub async fn list_timesheet_entries(
        &self,
        business_id: i64,
        timesheets: &[TimesheetRecord],
    ) -> Result<Vec<Vec<TimeEntryRecord>>, TimeError> {
        let entries = self
            .repository
            .list_time_entries_in_periods(business_id, timesheets)
            .await?;
        Ok(entries_by_timesheet(timesheets, &entries))
    }

    async fn caller_employee_id(
        &self,
        business_id: i64,
        caller_user_id: i64,
    ) -> Result<i64, TimeError> {
        if business_id <= 0 || caller_user_id <= 0 {
            return Err(TimeError::TimeEntryAccessDenied);
        }
        match self
            .repository
            .employee_id_by_user_id(business_id, caller_user_id)
            .await
        {
            Ok(employee_id) if employee_id > 0 => Ok(employee_id),
            _ => Err(TimeError::TimeEntryAccessDenied),
        }
    }

    fn has_dash_permission(auth_user: &AuthUser, permissions: &[&str]) -> bool {
        if !auth_user.has_any_app_scope(APP_HR) {
            return false;
        }
        permissions
            .iter()
            .any(|permission| auth_user.has_app_permission(APP_HR, permission))
    }

    async fn authorize_time_entry_target(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        target_employee_id: i64,
    ) -> Result<(), TimeError> {
        if Self::has_dash_permission(auth_user, &["hr:employees:manage"]) {
            let target_business = self
                .repository
                .employee_business_id(business_id, target_employee_id)
                .await
                .map_err(|_| TimeError::TimeEntryAccessDenied)?;
            if target_business != business_id {
                return Err(TimeError::TimeEntryAccessDenied);
            }
            return Ok(());
        }
        let caller_employee_id = self.caller_employee_id(business_id, caller_user_id).await?;
        if target_employee_id == caller_employee_id {
            return Ok(());
        }
        let allowed = self
            .repository
            .has_permission(business_id, caller_employee_id, PERMISSION_MANAGE_EMPLOYEES)
            .await?;
        if !allowed {
            return Err(TimeError::TimeEntryAccessDenied);
        }
        let target_business = self
            .repository
            .employee_business_id(business_id, target_employee_id)
            .await
            .map_err(|_| TimeError::TimeEntryAccessDenied)?;
        if target_business != business_id {
            return Err(TimeError::TimeEntryAccessDenied);
        }
        Ok(())
    }

    pub async fn create_time_entry(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        mut entry: TimeEntryRecord,
    ) -> Result<TimeEntryRecord, TimeError> {
        if entry.duration_minutes <= 0 {
            return Err(TimeError::InvalidDuration);
        }
        if parse_date_strict(&entry.date).is_none() {
            return Err(TimeError::Other("invalid date".to_string()));
        }
        self.authorize_time_entry_target(auth_user, business_id, caller_user_id, entry.employee_id)
            .await?;
        let period_start = format!("{}-01", &entry.date[..7]);
        let timesheet = self
            .repository
            .get_timesheet_for_period(business_id, entry.employee_id, &period_start)
            .await?;
        if let Some(timesheet) = timesheet {
            if timesheet.status == TIMESHEET_STATUS_LOCKED {
                return Err(TimeError::DateInLockedPeriod);
            }
        }
        if entry.status.is_empty() {
            entry.status = ENTRY_STATUS_DRAFT.to_string();
        }
        if entry.source.is_empty() {
            entry.source = ENTRY_SOURCE_MANUAL.to_string();
        }
        self.repository.create_time_entry(business_id, &entry).await
    }

    pub async fn update_time_entry(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        entry_id: i64,
        patch: TimeEntryPatch,
    ) -> Result<TimeEntryRecord, TimeError> {
        if let Some(duration) = patch.duration_minutes {
            if duration <= 0 {
                return Err(TimeError::InvalidDuration);
            }
        }
        if let Some(employee_id) = patch.employee_id {
            if employee_id <= 0 {
                return Err(TimeError::TimeEntryAccessDenied);
            }
        }
        if let Some(date) = &patch.date {
            if parse_date_strict(date).is_none() {
                return Err(TimeError::Other("invalid date".to_string()));
            }
        }
        let existing = self
            .repository
            .get_time_entry(business_id, entry_id)
            .await?;
        self.authorize_time_entry_target(
            auth_user,
            business_id,
            caller_user_id,
            existing.employee_id,
        )
        .await?;
        let mut merged = existing.clone();
        if let Some(value) = patch.employee_id {
            merged.employee_id = value;
        }
        if let Some(value) = patch.project_id {
            merged.project_id = value;
        }
        if let Some(value) = patch.task_id {
            merged.task_id = value;
        }
        if let Some(value) = patch.category_id {
            merged.category_id = value;
        }
        if let Some(value) = patch.date {
            merged.date = value;
        }
        if let Some(value) = patch.duration_minutes {
            merged.duration_minutes = value;
        }
        if let Some(value) = patch.start_time {
            merged.start_time = value;
        }
        if let Some(value) = patch.end_time {
            merged.end_time = value;
        }
        if let Some(value) = patch.description {
            merged.description = value;
        }
        if let Some(value) = patch.is_billable {
            merged.is_billable = value;
        }
        if let Some(value) = patch.source {
            merged.source = value;
        }
        if merged.duration_minutes <= 0 {
            return Err(TimeError::InvalidDuration);
        }
        if merged.employee_id != existing.employee_id {
            self.authorize_time_entry_target(
                auth_user,
                business_id,
                caller_user_id,
                merged.employee_id,
            )
            .await?;
        }
        if merged.employee_id <= 0 {
            return Err(TimeError::TimeEntryAccessDenied);
        }
        if parse_date_strict(&merged.date).is_none() {
            return Err(TimeError::Other("invalid date".to_string()));
        }
        if self
            .period_locked(business_id, existing.employee_id, &existing.date)
            .await?
        {
            return Err(TimeError::DateInLockedPeriod);
        }
        if merged.employee_id != existing.employee_id || merged.date != existing.date {
            if self
                .period_locked(business_id, merged.employee_id, &merged.date)
                .await?
            {
                return Err(TimeError::DateInLockedPeriod);
            }
        }
        self.repository
            .update_time_entry(business_id, &merged)
            .await
    }

    pub async fn delete_time_entry(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        entry_id: i64,
    ) -> Result<(), TimeError> {
        let existing = self
            .repository
            .get_time_entry(business_id, entry_id)
            .await?;
        self.authorize_time_entry_target(
            auth_user,
            business_id,
            caller_user_id,
            existing.employee_id,
        )
        .await?;
        if self
            .period_locked(business_id, existing.employee_id, &existing.date)
            .await?
        {
            return Err(TimeError::DateInLockedPeriod);
        }
        self.repository
            .delete_time_entry(business_id, entry_id)
            .await
    }

    async fn period_locked(
        &self,
        business_id: i64,
        employee_id: i64,
        date: &str,
    ) -> Result<bool, TimeError> {
        if date.len() < 7 {
            return Ok(false);
        }
        let timesheet = self
            .repository
            .get_timesheet_for_period(business_id, employee_id, &format!("{}-01", &date[..7]))
            .await?;
        Ok(timesheet.is_some_and(|value| value.status == "locked"))
    }

    pub async fn get_or_create_timesheet(
        &self,
        business_id: i64,
        employee_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<TimesheetRecord, TimeError> {
        if let Some(timesheet) = self
            .repository
            .get_timesheet_for_period(business_id, employee_id, period_start)
            .await?
        {
            return Ok(timesheet);
        }
        self.repository
            .create_timesheet(
                business_id,
                &TimesheetRecord {
                    employee_id,
                    period_start: period_start.to_string(),
                    period_end: period_end.to_string(),
                    status: TIMESHEET_STATUS_DRAFT.to_string(),
                    ..Default::default()
                },
            )
            .await
    }

    pub async fn get_or_create_timesheet_for_caller(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        employee_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<TimesheetRecord, TimeError> {
        self.authorize_time_entry_target(auth_user, business_id, caller_user_id, employee_id)
            .await
            .map_err(|_| TimeError::TimesheetAccessDenied)?;
        self.get_or_create_timesheet(business_id, employee_id, period_start, period_end)
            .await
    }

    pub async fn get_timesheet(
        &self,
        business_id: i64,
        timesheet_id: i64,
    ) -> Result<TimesheetRecord, TimeError> {
        self.repository
            .get_timesheet(business_id, timesheet_id)
            .await
    }

    pub async fn list_timesheets(
        &self,
        business_id: i64,
        mut params: ListTimesheetsParams,
    ) -> Result<(Vec<TimesheetRecord>, i64), TimeError> {
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        self.repository.list_timesheets(business_id, &params).await
    }

    async fn can_view_all_timesheets(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<bool, TimeError> {
        let allowed = self
            .repository
            .has_permission(business_id, employee_id, PERMISSION_APPROVE_TIME_OFF)
            .await?;
        if allowed {
            return Ok(true);
        }
        self.repository
            .has_permission(business_id, employee_id, PERMISSION_MANAGE_EMPLOYEES)
            .await
    }

    pub async fn list_timesheets_for_caller(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        mut params: ListTimesheetsParams,
    ) -> Result<(Vec<TimesheetRecord>, i64), TimeError> {
        if Self::has_dash_permission(auth_user, &["hr:time_off:approve", "hr:employees:manage"]) {
            return self.list_timesheets(business_id, params).await;
        }
        let employee_id = self
            .caller_employee_id(business_id, caller_user_id)
            .await
            .map_err(|_| TimeError::TimesheetAccessDenied)?;
        if !self
            .can_view_all_timesheets(business_id, employee_id)
            .await?
        {
            params.employee_id = Some(employee_id);
        }
        self.list_timesheets(business_id, params).await
    }

    pub async fn get_timesheet_for_caller(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        timesheet_id: i64,
    ) -> Result<TimesheetRecord, TimeError> {
        let timesheet = self
            .repository
            .get_timesheet(business_id, timesheet_id)
            .await?;
        if Self::has_dash_permission(auth_user, &["hr:time_off:approve", "hr:employees:manage"]) {
            return Ok(timesheet);
        }
        let employee_id = self
            .caller_employee_id(business_id, caller_user_id)
            .await
            .map_err(|_| TimeError::TimesheetAccessDenied)?;
        if timesheet.employee_id == employee_id {
            return Ok(timesheet);
        }
        if !self
            .can_view_all_timesheets(business_id, employee_id)
            .await?
        {
            return Err(TimeError::TimesheetAccessDenied);
        }
        Ok(timesheet)
    }

    pub async fn submit_timesheet_for_caller(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        timesheet_id: i64,
    ) -> Result<TimesheetRecord, TimeError> {
        self.get_timesheet_for_caller(auth_user, business_id, caller_user_id, timesheet_id)
            .await?;
        self.submit_timesheet(business_id, timesheet_id).await
    }

    pub async fn submit_timesheet(
        &self,
        business_id: i64,
        timesheet_id: i64,
    ) -> Result<TimesheetRecord, TimeError> {
        let timesheet = self
            .repository
            .get_timesheet(business_id, timesheet_id)
            .await?;
        if timesheet.status != TIMESHEET_STATUS_DRAFT && timesheet.status != "rejected" {
            return Err(TimeError::TimesheetAlreadySubmitted);
        }
        self.repository
            .submit_timesheet(business_id, timesheet_id)
            .await
    }

    async fn resolve_timesheet_approver(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        approver_user_id: i64,
    ) -> Result<i64, TimeError> {
        if Self::has_dash_permission(auth_user, &["hr:time_off:approve"]) {
            if approver_user_id <= 0 {
                return Err(TimeError::TimesheetAccessDenied);
            }
            if let Ok(employee_id) = self
                .repository
                .employee_id_by_user_id(business_id, approver_user_id)
                .await
            {
                if employee_id > 0 {
                    return Ok(employee_id);
                }
            }
            return Ok(0);
        }
        let employee_id = self
            .caller_employee_id(business_id, approver_user_id)
            .await
            .map_err(|_| TimeError::TimesheetAccessDenied)?;
        let allowed = self
            .repository
            .has_permission(business_id, employee_id, PERMISSION_APPROVE_TIME_OFF)
            .await?;
        if !allowed {
            return Err(TimeError::TimesheetApproverNotAllowed);
        }
        Ok(employee_id)
    }

    async fn authorize_timesheet_decision(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        timesheet: &TimesheetRecord,
        approver_employee_id: i64,
    ) -> Result<ApprovalChainInfo, TimeError> {
        if approver_employee_id > 0 && timesheet.employee_id == approver_employee_id {
            return Err(TimeError::TimesheetSelfApproval);
        }
        if Self::has_dash_permission(auth_user, &["hr:time_off:approve"]) {
            return Ok(ApprovalChainInfo {
                total_levels: timesheet.current_approval_level,
                levels: Vec::new(),
            });
        }
        let chain = self
            .repository
            .get_approval_chain(business_id, "timesheet")
            .await?;
        let Some(chain) = chain else {
            return Err(TimeError::ApprovalChainNotConfigured);
        };
        if chain.total_levels <= 0
            || chain.levels.is_empty()
            || chain.total_levels as usize != chain.levels.len()
        {
            return Err(TimeError::ApprovalChainNotConfigured);
        }
        if timesheet.current_approval_level < 1
            || timesheet.current_approval_level > chain.total_levels
        {
            return Err(TimeError::TimesheetApproverNotAllowed);
        }
        let mut level_index = chain
            .levels
            .iter()
            .position(|level| level.level_order == timesheet.current_approval_level);
        if level_index.is_none() {
            let fallback = timesheet.current_approval_level - 1;
            if fallback >= 0 && (fallback as usize) < chain.levels.len() {
                level_index = Some(fallback as usize);
            }
        }
        let Some(index) = level_index else {
            return Err(TimeError::TimesheetApproverNotAllowed);
        };
        let level = &chain.levels[index];
        if level.approver_employee_id > 0 {
            if level.approver_employee_id != approver_employee_id {
                return Err(TimeError::TimesheetApproverNotAllowed);
            }
            return Ok(chain);
        }
        if level.approver_role_id <= 0 {
            return Err(TimeError::TimesheetApproverNotAllowed);
        }
        let allowed = self
            .repository
            .has_role(business_id, approver_employee_id, level.approver_role_id)
            .await?;
        if !allowed {
            return Err(TimeError::TimesheetApproverNotAllowed);
        }
        Ok(chain)
    }

    pub async fn approve_timesheet(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        timesheet_id: i64,
        approver_user_id: i64,
    ) -> Result<TimesheetRecord, TimeError> {
        let approver_employee_id = self
            .resolve_timesheet_approver(auth_user, business_id, approver_user_id)
            .await?;
        let timesheet = self
            .repository
            .get_timesheet(business_id, timesheet_id)
            .await?;
        if timesheet.status != TIMESHEET_STATUS_SUBMITTED {
            return Err(TimeError::TimesheetNotPending);
        }
        let chain = self
            .authorize_timesheet_decision(auth_user, business_id, &timesheet, approver_employee_id)
            .await?;
        if timesheet.current_approval_level >= chain.total_levels {
            self.repository
                .lock_timesheet_with_approval_action(
                    business_id,
                    timesheet_id,
                    approver_user_id,
                    timesheet.current_approval_level,
                )
                .await
        } else {
            self.repository
                .advance_approval_level(
                    business_id,
                    timesheet_id,
                    timesheet.current_approval_level,
                    approver_user_id,
                )
                .await
        }
    }

    pub async fn reject_timesheet(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        timesheet_id: i64,
        approver_user_id: i64,
        reason: &str,
    ) -> Result<TimesheetRecord, TimeError> {
        let approver_employee_id = self
            .resolve_timesheet_approver(auth_user, business_id, approver_user_id)
            .await?;
        let timesheet = self
            .repository
            .get_timesheet(business_id, timesheet_id)
            .await?;
        if timesheet.status != TIMESHEET_STATUS_SUBMITTED {
            return Err(TimeError::TimesheetNotPending);
        }
        self.authorize_timesheet_decision(auth_user, business_id, &timesheet, approver_employee_id)
            .await?;
        self.repository
            .reject_timesheet(business_id, timesheet_id, reason)
            .await
    }

    pub async fn mark_entries_invoiced(
        &self,
        business_id: i64,
        invoice_id: i64,
        entry_ids: &[i64],
    ) -> Result<(i32, i32), TimeError> {
        if entry_ids.is_empty() {
            return Ok((0, 0));
        }
        let Some(provider) = &self.invoice_existence else {
            return Err(TimeError::Other(
                "invoice verification unavailable".to_string(),
            ));
        };
        let exists = provider
            .invoice_exists(business_id, invoice_id)
            .await
            .map_err(TimeError::Other)?;
        if !exists {
            return Err(TimeError::InvoiceNotFound);
        }
        let marked = self
            .repository
            .mark_entries_invoiced(business_id, invoice_id, entry_ids)
            .await?;
        let marked_count = marked as i32;
        let skipped_count = entry_ids.len() as i32 - marked_count;
        Ok((marked_count, skipped_count))
    }
}

fn entries_by_timesheet(
    timesheets: &[TimesheetRecord],
    entries: &[TimeEntryRecord],
) -> Vec<Vec<TimeEntryRecord>> {
    let mut by_employee: HashMap<i64, Vec<&TimeEntryRecord>> = HashMap::new();
    for entry in entries {
        by_employee
            .entry(entry.employee_id)
            .or_default()
            .push(entry);
    }
    timesheets
        .iter()
        .map(|timesheet| {
            by_employee
                .get(&timesheet.employee_id)
                .into_iter()
                .flatten()
                .filter(|entry| {
                    // ISO dates compare in calendar order.
                    (&timesheet.period_start..=&timesheet.period_end).contains(&&entry.date)
                        && (entry.timesheet_id == timesheet.id || entry.timesheet_id == 0)
                })
                .map(|entry| (*entry).clone())
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod reminder_tests;
#[cfg(test)]
mod timesheet_entry_tests;
