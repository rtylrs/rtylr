use onion_platform::tenant::TenantResolver;
use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Datelike, Duration, NaiveDateTime, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;

use crate::domain::{
    apply_leave_type_patch, format_leave_days, leave_day_allocations, parse_leave_date,
    remaining_balance, total_allocated_days, validate_date_range, validate_leave_type,
    yearly_allowance, ApprovalChainInfo, EmployeeRef, FutureYearSeed, LeaveBalanceError,
    LeaveBalanceRecord, LeaveCalendarParams, LeaveDayAllocation, LeaveError, LeaveRequestRecord,
    LeaveTypePatch, LeaveTypeRecord, ListLeaveRequestsParams, ListLeaveTypesParams,
    ACCRUAL_RULE_ANNUAL, ACCRUAL_RULE_MONTHLY, ACCRUAL_RULE_NONE, DASH_PERMISSION_APPROVE_TIME_OFF,
    LEAVE_NOTICE_APPROVED, LEAVE_NOTICE_REJECTED, LEAVE_NOTICE_REQUESTED, LEAVE_STATUS_APPROVED,
    LEAVE_STATUS_CANCELED, LEAVE_STATUS_PENDING, PERMISSION_APPROVE_TIME_OFF,
};

const MAX_LEAVE_APPROVER_SCAN: usize = 500;

#[async_trait]
pub trait LeaveRepository: Send + Sync {
    async fn list_leave_types(
        &self,
        owner_id: i64,
        params: &ListLeaveTypesParams,
    ) -> Result<(Vec<LeaveTypeRecord>, i64), LeaveError>;
    async fn get_leave_type(
        &self,
        owner_id: i64,
        leave_type_id: i64,
    ) -> Result<LeaveTypeRecord, LeaveError>;
    async fn create_leave_type(
        &self,
        owner_id: i64,
        leave_type: &LeaveTypeRecord,
    ) -> Result<LeaveTypeRecord, LeaveError>;
    async fn update_leave_type(
        &self,
        owner_id: i64,
        leave_type: &LeaveTypeRecord,
    ) -> Result<(), LeaveError>;
    async fn update_leave_type_patch(
        &self,
        owner_id: i64,
        leave_type_id: i64,
        patch: &LeaveTypePatch,
    ) -> Result<(), LeaveError>;
    async fn list_all_active_leave_types_for_owner(
        &self,
        owner_id: i64,
    ) -> Result<Vec<LeaveTypeRecord>, LeaveError>;
    async fn list_distinct_owner_ids(&self) -> Result<Vec<i64>, LeaveError>;

    async fn list_leave_requests(
        &self,
        owner_id: i64,
        params: &ListLeaveRequestsParams,
    ) -> Result<(Vec<LeaveRequestRecord>, i64), LeaveError>;
    async fn get_leave_request(
        &self,
        owner_id: i64,
        request_id: i64,
    ) -> Result<LeaveRequestRecord, LeaveError>;
    async fn create_leave_request(
        &self,
        owner_id: i64,
        request: &LeaveRequestRecord,
    ) -> Result<LeaveRequestRecord, LeaveError>;
    async fn create_leave_request_with_balance(
        &self,
        owner_id: i64,
        request: &LeaveRequestRecord,
        allocations: &[LeaveDayAllocation],
        seeds: &[FutureYearSeed],
    ) -> Result<LeaveRequestRecord, LeaveError>;
    async fn approve_leave_request(&self, owner_id: i64, request_id: i64)
        -> Result<(), LeaveError>;
    async fn approve_leave_request_with_allocations(
        &self,
        owner_id: i64,
        request_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        allocations: &[LeaveDayAllocation],
    ) -> Result<(), LeaveError>;
    async fn advance_leave_approval_level(
        &self,
        owner_id: i64,
        request_id: i64,
        current_level: i32,
    ) -> Result<(), LeaveError>;
    async fn reject_leave_request(
        &self,
        owner_id: i64,
        request_id: i64,
        reason: &str,
    ) -> Result<bool, LeaveError>;
    async fn reject_leave_request_with_balance(
        &self,
        owner_id: i64,
        request_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        allocations: &[LeaveDayAllocation],
        reason: &str,
    ) -> Result<(), LeaveError>;
    async fn cancel_leave_request(
        &self,
        owner_id: i64,
        request_id: i64,
    ) -> Result<bool, LeaveError>;
    async fn cancel_leave_request_with_balance(
        &self,
        owner_id: i64,
        request_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        allocations: &[LeaveDayAllocation],
    ) -> Result<(), LeaveError>;
    async fn list_overlapping_leave_requests(
        &self,
        owner_id: i64,
        employee_id: i64,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<LeaveRequestRecord>, LeaveError>;
    async fn list_leave_calendar(
        &self,
        business_id: i64,
        location_id: i64,
        date_from: &str,
        date_to: &str,
    ) -> Result<Vec<LeaveRequestRecord>, LeaveError>;

    async fn list_leave_balances(
        &self,
        owner_id: i64,
        employee_id: i64,
        year: i32,
    ) -> Result<Vec<LeaveBalanceRecord>, LeaveError>;
    async fn count_leave_balances(
        &self,
        owner_id: i64,
        employee_id: i64,
        year: i32,
    ) -> Result<i64, LeaveError>;
    async fn get_leave_balance(
        &self,
        owner_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
    ) -> Result<LeaveBalanceRecord, LeaveError>;
    async fn upsert_leave_balance(
        &self,
        owner_id: i64,
        balance: &LeaveBalanceRecord,
    ) -> Result<(), LeaveError>;
    async fn add_to_used_days(
        &self,
        owner_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
        days: f64,
    ) -> Result<(), LeaveError>;
    async fn add_to_pending_days(
        &self,
        owner_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
        days: f64,
    ) -> Result<(), LeaveError>;
    async fn subtract_pending_days(
        &self,
        owner_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
        days: f64,
    ) -> Result<(), LeaveError>;
    async fn seed_missing_leave_balances(
        &self,
        business_id: i64,
        employee_id: i64,
        year: i32,
    ) -> Result<i64, LeaveError>;
    async fn list_balances_for_accrual(
        &self,
        owner_id: i64,
        year: i32,
        current_month: i32,
    ) -> Result<Vec<LeaveBalanceRecord>, LeaveError>;
    async fn add_to_entitled_days(
        &self,
        owner_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
        days: f64,
        month: i32,
    ) -> Result<(), LeaveError>;
    async fn apply_year_end_carryover(
        &self,
        owner_id: i64,
        previous_year: i32,
        current_year: i32,
    ) -> Result<(), LeaveError>;

    async fn get_approval_chain(
        &self,
        owner_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainInfo>, LeaveError>;
    async fn get_employee_id_by_user_id(
        &self,
        owner_id: i64,
        user_id: i64,
    ) -> Result<i64, LeaveError>;
    async fn has_permission(
        &self,
        owner_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, LeaveError>;
    async fn has_role(
        &self,
        owner_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, LeaveError>;
    async fn active_employees(&self, owner_id: i64) -> Result<Vec<EmployeeRef>, LeaveError>;
    async fn employee_user_id(&self, owner_id: i64, employee_id: i64) -> Result<i64, LeaveError>;
}

#[derive(Debug, Clone, Default)]
pub struct LeaveNotice {
    pub business_id: i64,
    pub event: String,
    pub actor_id: i64,
    pub request_id: i64,
    pub leave_type: String,
    pub start_date: String,
    pub end_date: String,
    pub reason: String,
    pub needs_action: bool,
    pub recipients: Vec<i64>,
}

#[async_trait]
pub trait LeaveNotifier: Send + Sync {
    async fn notify(&self, notice: LeaveNotice) -> Result<(), String>;
    async fn resolve(&self, business_id: i64, request_id: i64) -> Result<(), String>;
}

pub struct LeaveService {
    repository: Arc<dyn LeaveRepository>,
    tenant: Arc<dyn TenantResolver>,
    notifier: Option<Arc<dyn LeaveNotifier>>,
}

impl LeaveService {
    pub fn new(repository: Arc<dyn LeaveRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            notifier: None,
        }
    }

    pub fn with_notifier(mut self, notifier: Arc<dyn LeaveNotifier>) -> Self {
        self.notifier = Some(notifier);
        self
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_leave_types(
        &self,
        business_id: i64,
        mut params: ListLeaveTypesParams,
    ) -> Result<(Vec<LeaveTypeRecord>, i64), LeaveError> {
        if business_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        if params.offset < 0 {
            params.offset = 0;
        }
        let (types, total) = self
            .repository
            .list_leave_types(business_id, &params)
            .await?;
        if total == 0 {
            return Err(LeaveError::LeaveNotConfigured);
        }
        Ok((types, total))
    }

    pub async fn create_leave_type(
        &self,
        business_id: i64,
        mut leave_type: LeaveTypeRecord,
    ) -> Result<LeaveTypeRecord, LeaveError> {
        if business_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        if leave_type.name.is_empty() {
            leave_type.name = "Unnamed Leave Type".to_string();
        }
        leave_type.accrual_rule = leave_type.accrual_rule.trim().to_lowercase();
        leave_type.is_active = true;
        validate_leave_type(&leave_type)?;
        let created = self
            .repository
            .create_leave_type(business_id, &leave_type)
            .await?;
        let _ = self.ensure_leave_balances(business_id, 0).await;
        Ok(created)
    }

    pub async fn get_leave_type(
        &self,
        business_id: i64,
        leave_type_id: i64,
    ) -> Result<LeaveTypeRecord, LeaveError> {
        if business_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        self.repository
            .get_leave_type(business_id, leave_type_id)
            .await
    }

    pub async fn update_leave_type(
        &self,
        business_id: i64,
        leave_type: &LeaveTypeRecord,
    ) -> Result<(), LeaveError> {
        if business_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        validate_leave_type(leave_type)?;
        let _ = self
            .repository
            .get_leave_type(business_id, leave_type.id)
            .await?;
        self.repository
            .update_leave_type(business_id, leave_type)
            .await
    }

    pub async fn update_leave_type_patch(
        &self,
        business_id: i64,
        leave_type_id: i64,
        mut patch: LeaveTypePatch,
    ) -> Result<LeaveTypeRecord, LeaveError> {
        if business_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        if leave_type_id <= 0 || patch.empty() {
            return Err(LeaveError::EmptyLeaveTypeUpdate);
        }
        let current = self
            .repository
            .get_leave_type(business_id, leave_type_id)
            .await?;
        if let Some(name) = &patch.name {
            patch.name = Some(name.trim().to_string());
        }
        if let Some(rule) = &patch.accrual_rule {
            patch.accrual_rule = Some(rule.trim().to_lowercase());
        }
        let mut updated = apply_leave_type_patch(current, &patch);
        updated.name = updated.name.trim().to_string();
        updated.accrual_rule = updated.accrual_rule.trim().to_lowercase();
        validate_leave_type(&updated)?;
        self.repository
            .update_leave_type_patch(business_id, leave_type_id, &patch)
            .await?;
        if patch.accrual_rule.is_some()
            || patch.accrual_amount.is_some()
            || patch.is_active.is_some()
        {
            let _ = self.refresh_leave_entitlements(business_id).await;
        }
        self.repository
            .get_leave_type(business_id, leave_type_id)
            .await
    }

    pub async fn create_leave_request(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        caller_user_id: i64,
        mut request: LeaveRequestRecord,
    ) -> Result<LeaveRequestRecord, LeaveError> {
        self.authorize_leave_subject(auth_user, owner_id, caller_user_id, request.employee_id)
            .await?;

        let (leave_types, _) = self
            .repository
            .list_leave_types(
                owner_id,
                &ListLeaveTypesParams {
                    limit: 1,
                    offset: 0,
                },
            )
            .await?;
        if leave_types.is_empty() {
            return Err(LeaveError::LeaveNotConfigured);
        }

        let leave_type = self
            .repository
            .get_leave_type(owner_id, request.leave_type_id)
            .await?;
        if !leave_type.is_active {
            return Err(LeaveError::LeaveTypeNotFound);
        }

        let start_date = parse_leave_date(&request.start_date)?;
        let end_date = parse_leave_date(&request.end_date)?;
        if end_date < start_date {
            return Err(LeaveError::InvalidDateRange);
        }

        if leave_type.min_notice_days > 0 {
            let min_start =
                Utc::now().naive_utc() + Duration::days(leave_type.min_notice_days as i64);
            let start_at = start_date
                .and_hms_opt(0, 0, 0)
                .unwrap_or_else(|| NaiveDateTime::default());
            if start_at < min_start {
                return Err(LeaveError::InsufficientNotice);
            }
        }

        let allocations = leave_day_allocations(start_date, end_date);
        request.total_days = total_allocated_days(&allocations);
        request.status = LEAVE_STATUS_PENDING.to_string();
        request.current_approval_level = 0;

        let seeds = self
            .leave_balance_seeds(owner_id, request.employee_id, &allocations)
            .await?;

        let created = match self
            .repository
            .create_leave_request_with_balance(owner_id, &request, &allocations, &seeds)
            .await
        {
            Ok(created) => created,
            Err(LeaveError::Balance(mut balance_error)) => {
                balance_error.leave_type_name = leave_type.name.clone();
                return Err(LeaveError::Balance(balance_error));
            }
            Err(error) => return Err(error),
        };

        self.ask_approvers(owner_id, caller_user_id, &created, &leave_type)
            .await;
        Ok(created)
    }

    pub async fn list_leave_requests(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        caller_user_id: i64,
        mut params: ListLeaveRequestsParams,
    ) -> Result<(Vec<LeaveRequestRecord>, i64), LeaveError> {
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        let effective_employee_id = self
            .scope_leave_requests(auth_user, owner_id, caller_user_id, params.employee_id)
            .await?;
        params.employee_id = effective_employee_id;
        params.status = params.status.trim().to_lowercase();
        self.repository.list_leave_requests(owner_id, &params).await
    }

    pub async fn approve_leave(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        request_id: i64,
        approver_user_id: i64,
    ) -> Result<(), LeaveError> {
        let (request, leave_type) = self
            .authorized_leave_decision(auth_user, owner_id, request_id, approver_user_id)
            .await?;

        if leave_type.requires_approval {
            let chain = self
                .repository
                .get_approval_chain(owner_id, "leave")
                .await?;
            match chain {
                None => {
                    if !has_dash_leave_approve_permission(auth_user) {
                        return Err(LeaveError::ApprovalChainNotConfigured);
                    }
                }
                Some(chain) => {
                    if request.current_approval_level.wrapping_add(1) < chain.total_levels {
                        self.repository
                            .advance_leave_approval_level(
                                owner_id,
                                request_id,
                                request.current_approval_level,
                            )
                            .await?;
                        self.resolve(owner_id, request_id).await;
                        let mut next = request.clone();
                        next.current_approval_level = next.current_approval_level.wrapping_add(1);
                        self.ask_approvers(owner_id, approver_user_id, &next, &leave_type)
                            .await;
                        return Ok(());
                    }
                }
            }
        }

        let start_date = parse_leave_date(&request.start_date)
            .map_err(|_| LeaveError::Other("invalid start_date".to_string()))?;
        let end_date = parse_leave_date(&request.end_date)
            .map_err(|_| LeaveError::Other("invalid end_date".to_string()))?;
        let allocations = leave_day_allocations(start_date, end_date);

        self.repository
            .approve_leave_request_with_allocations(
                owner_id,
                request_id,
                request.employee_id,
                request.leave_type_id,
                &allocations,
            )
            .await?;
        self.announce_decision(
            owner_id,
            approver_user_id,
            &request,
            LEAVE_NOTICE_APPROVED,
            "",
        )
        .await;
        Ok(())
    }

    pub async fn reject_leave(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        request_id: i64,
        approver_user_id: i64,
        reason: &str,
    ) -> Result<(), LeaveError> {
        let (request, _) = self
            .authorized_leave_decision(auth_user, owner_id, request_id, approver_user_id)
            .await?;

        let start_date = parse_leave_date(&request.start_date)
            .map_err(|_| LeaveError::Other("invalid start_date".to_string()))?;
        let end_date = parse_leave_date(&request.end_date)
            .map_err(|_| LeaveError::Other("invalid end_date".to_string()))?;
        let allocations = leave_day_allocations(start_date, end_date);

        self.repository
            .reject_leave_request_with_balance(
                owner_id,
                request_id,
                request.employee_id,
                request.leave_type_id,
                &allocations,
                reason,
            )
            .await?;
        self.announce_decision(
            owner_id,
            approver_user_id,
            &request,
            LEAVE_NOTICE_REJECTED,
            reason,
        )
        .await;
        Ok(())
    }

    pub async fn cancel_leave_request(
        &self,
        owner_id: i64,
        caller_user_id: i64,
        request_id: i64,
    ) -> Result<(), LeaveError> {
        if caller_user_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        let employee_id = match self
            .repository
            .get_employee_id_by_user_id(owner_id, caller_user_id)
            .await
        {
            Ok(employee_id) if employee_id > 0 => employee_id,
            _ => return Err(LeaveError::LeaveAccessDenied),
        };

        let request = self
            .repository
            .get_leave_request(owner_id, request_id)
            .await?;
        if request.employee_id != employee_id {
            return Err(LeaveError::LeaveAccessDenied);
        }
        if request.status != LEAVE_STATUS_PENDING {
            return Err(LeaveError::LeaveRequestNotPending);
        }

        let start_date = parse_leave_date(&request.start_date)
            .map_err(|_| LeaveError::Other("invalid start_date".to_string()))?;
        let end_date = parse_leave_date(&request.end_date)
            .map_err(|_| LeaveError::Other("invalid end_date".to_string()))?;
        let allocations = leave_day_allocations(start_date, end_date);

        self.repository
            .cancel_leave_request_with_balance(
                owner_id,
                request_id,
                request.employee_id,
                request.leave_type_id,
                &allocations,
            )
            .await?;
        self.resolve(owner_id, request_id).await;
        Ok(())
    }

    pub async fn get_leave_balances(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        employee_id: i64,
        year: i32,
    ) -> Result<Vec<LeaveBalanceRecord>, LeaveError> {
        let (balances, _) = self
            .get_leave_balances_with_total(
                auth_user,
                business_id,
                caller_user_id,
                employee_id,
                year,
            )
            .await?;
        Ok(balances)
    }

    pub async fn get_leave_balances_with_total(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        employee_id: i64,
        mut year: i32,
    ) -> Result<(Vec<LeaveBalanceRecord>, i64), LeaveError> {
        if business_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        let scoped_employee_id = self
            .scope_leave_requests(auth_user, business_id, caller_user_id, employee_id)
            .await?;
        if year == 0 {
            year = Utc::now().year();
        }
        let current_year = current_leave_year();
        if year >= current_year && year <= current_year + 5 {
            if let Err(error) = self
                .ensure_leave_balances_for_year(business_id, scoped_employee_id, year)
                .await
            {
                eprintln!("Failed to prepare leave balances for business {business_id}, year {year}: {error:?}");
            }
        }
        let items = self
            .repository
            .list_leave_balances(business_id, scoped_employee_id, year)
            .await?;
        let total = self
            .repository
            .count_leave_balances(business_id, scoped_employee_id, year)
            .await?;
        Ok((items, total))
    }

    pub async fn get_leave_calendar(
        &self,
        business_id: i64,
        params: LeaveCalendarParams,
    ) -> Result<Vec<LeaveRequestRecord>, LeaveError> {
        if business_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        let normalized = normalize_leave_calendar_params(params)?;
        self.repository
            .list_leave_calendar(
                business_id,
                normalized.location_id,
                &normalized.date_from,
                &normalized.date_to,
            )
            .await
    }

    pub async fn get_leave_calendar_for_caller(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        params: LeaveCalendarParams,
    ) -> Result<Vec<LeaveRequestRecord>, LeaveError> {
        let requests = self.get_leave_calendar(business_id, params).await?;
        Ok(self
            .redact_calendar_for_caller(auth_user, business_id, caller_user_id, requests)
            .await)
    }

    pub async fn run_monthly_accrual(repository: &dyn LeaveRepository) -> Result<(), LeaveError> {
        let now = Utc::now();
        let current_month = now.month() as i32;
        let current_year = now.year();
        let owner_ids = repository.list_distinct_owner_ids().await?;
        let mut errors = Vec::new();
        for owner_id in owner_ids {
            if let Err(error) =
                Self::accrue_for_owner(repository, owner_id, current_year, current_month).await
            {
                errors.push(format!(
                    "leave accrual failed for owner {owner_id}: {error}"
                ));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(LeaveError::Other(errors.join("\n")))
        }
    }

    async fn scope_leave_requests(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        caller_user_id: i64,
        requested_employee_id: i64,
    ) -> Result<i64, LeaveError> {
        if caller_user_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        if has_dash_leave_approve_permission(auth_user) {
            return Ok(requested_employee_id);
        }
        let employee_id = match self
            .repository
            .get_employee_id_by_user_id(owner_id, caller_user_id)
            .await
        {
            Ok(employee_id) if employee_id > 0 => employee_id,
            _ => return Err(LeaveError::LeaveAccessDenied),
        };
        match self
            .repository
            .has_permission(owner_id, employee_id, PERMISSION_APPROVE_TIME_OFF)
            .await
        {
            Ok(true) => Ok(requested_employee_id),
            _ => Ok(employee_id),
        }
    }

    async fn authorize_leave_subject(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        caller_user_id: i64,
        requested_employee_id: i64,
    ) -> Result<(), LeaveError> {
        if caller_user_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }
        if has_dash_leave_approve_permission(auth_user) {
            return Ok(());
        }
        let employee_id = match self
            .repository
            .get_employee_id_by_user_id(owner_id, caller_user_id)
            .await
        {
            Ok(employee_id) if employee_id > 0 => employee_id,
            _ => return Err(LeaveError::LeaveAccessDenied),
        };
        if employee_id == requested_employee_id {
            return Ok(());
        }
        match self
            .repository
            .has_permission(owner_id, employee_id, PERMISSION_APPROVE_TIME_OFF)
            .await
        {
            Ok(true) => Ok(()),
            _ => Err(LeaveError::LeaveAccessDenied),
        }
    }

    async fn authorized_leave_decision(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        request_id: i64,
        approver_user_id: i64,
    ) -> Result<(LeaveRequestRecord, LeaveTypeRecord), LeaveError> {
        let dash_can_approve = has_dash_leave_approve_permission(auth_user);
        if approver_user_id <= 0 {
            return Err(LeaveError::LeaveAccessDenied);
        }

        let mut employee_id = 0_i64;
        match self
            .repository
            .get_employee_id_by_user_id(owner_id, approver_user_id)
            .await
        {
            Ok(found) => {
                employee_id = found;
                if !dash_can_approve && found <= 0 {
                    return Err(LeaveError::LeaveAccessDenied);
                }
            }
            Err(_) => {
                if !dash_can_approve {
                    return Err(LeaveError::LeaveAccessDenied);
                }
            }
        }

        if !dash_can_approve {
            let allowed = self
                .repository
                .has_permission(owner_id, employee_id, PERMISSION_APPROVE_TIME_OFF)
                .await?;
            if !allowed {
                return Err(LeaveError::LeaveApproverNotAllowed);
            }
        }

        let request = self
            .repository
            .get_leave_request(owner_id, request_id)
            .await?;
        if employee_id > 0 && request.employee_id == employee_id {
            return Err(LeaveError::LeaveSelfApproval);
        }
        let leave_type = self
            .repository
            .get_leave_type(owner_id, request.leave_type_id)
            .await?;

        if !leave_type.requires_approval {
            return Ok((request, leave_type));
        }

        let chain = self
            .repository
            .get_approval_chain(owner_id, "leave")
            .await?;
        let Some(chain) = chain else {
            if dash_can_approve {
                return Ok((request, leave_type));
            }
            return Err(LeaveError::ApprovalChainNotConfigured);
        };
        if chain.levels.is_empty() || dash_can_approve {
            return Ok((request, leave_type));
        }
        let matched = self
            .approver_matches_chain(
                owner_id,
                employee_id,
                request.current_approval_level,
                &chain.levels,
            )
            .await?;
        if !matched {
            return Err(LeaveError::LeaveApproverNotAllowed);
        }
        Ok((request, leave_type))
    }

    async fn approver_matches_chain(
        &self,
        owner_id: i64,
        employee_id: i64,
        current_level: i32,
        levels: &[crate::domain::ApprovalLevelInfo],
    ) -> Result<bool, LeaveError> {
        if levels.is_empty() {
            return Ok(true);
        }
        let target_level = current_level.wrapping_add(1);
        let mut level_index = levels
            .iter()
            .position(|level| level.level_order == target_level);
        if level_index.is_none() && current_level >= 0 && (current_level as usize) < levels.len() {
            level_index = Some(current_level as usize);
        }
        let Some(index) = level_index else {
            return Ok(false);
        };
        let level = &levels[index];
        if level.approver_employee_id > 0 && level.approver_employee_id == employee_id {
            return Ok(true);
        }
        if level.approver_role_id <= 0 {
            return Ok(false);
        }
        self.repository
            .has_role(owner_id, employee_id, level.approver_role_id)
            .await
    }

    async fn redact_calendar_for_caller(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        requests: Vec<LeaveRequestRecord>,
    ) -> Vec<LeaveRequestRecord> {
        if has_dash_leave_approve_permission(auth_user) {
            return requests;
        }
        let mut own_employee_id = 0_i64;
        if caller_user_id > 0 {
            if let Ok(employee_id) = self
                .repository
                .get_employee_id_by_user_id(business_id, caller_user_id)
                .await
            {
                if employee_id > 0 {
                    own_employee_id = employee_id;
                    if let Ok(true) = self
                        .repository
                        .has_permission(business_id, employee_id, PERMISSION_APPROVE_TIME_OFF)
                        .await
                    {
                        return requests;
                    }
                }
            }
        }
        requests
            .into_iter()
            .map(|mut request| {
                if own_employee_id == 0 || request.employee_id != own_employee_id {
                    request.notes.clear();
                    request.rejection_reason.clear();
                }
                request
            })
            .collect()
    }

    async fn leave_balance_seeds(
        &self,
        owner_id: i64,
        employee_id: i64,
        allocations: &[LeaveDayAllocation],
    ) -> Result<Vec<FutureYearSeed>, LeaveError> {
        let current_year = current_leave_year();
        let mut seeds = Vec::new();
        let mut allowances: Option<HashMap<i64, f64>> = None;
        for allocation in allocations {
            if allocation.year <= current_year {
                self.ensure_leave_balances_for_year(owner_id, employee_id, allocation.year)
                    .await?;
                continue;
            }
            if allowances.is_none() {
                let leave_types = self
                    .repository
                    .list_all_active_leave_types_for_owner(owner_id)
                    .await?;
                let mut map = HashMap::with_capacity(leave_types.len());
                for leave_type in leave_types {
                    if let Some(days) = yearly_allowance(&leave_type) {
                        map.insert(leave_type.id, days);
                    }
                }
                allowances = Some(map);
            }
            seeds.push(FutureYearSeed {
                year: allocation.year,
                allowances: allowances.clone().unwrap_or_default(),
            });
        }
        Ok(seeds)
    }

    async fn ensure_leave_balances_for_year(
        &self,
        business_id: i64,
        employee_id: i64,
        year: i32,
    ) -> Result<(), LeaveError> {
        let current_year = current_leave_year();
        if year < current_year {
            return Ok(());
        }
        if year == current_year {
            return self.ensure_leave_balances(business_id, employee_id).await;
        }
        let seeded = self
            .repository
            .seed_missing_leave_balances(business_id, employee_id, year)
            .await?;
        if seeded == 0 {
            return Ok(());
        }
        self.grant_yearly_allowance_for_future_year(business_id, year)
            .await
    }

    async fn grant_yearly_allowance_for_future_year(
        &self,
        owner_id: i64,
        year: i32,
    ) -> Result<(), LeaveError> {
        let leave_types = self
            .repository
            .list_all_active_leave_types_for_owner(owner_id)
            .await?;
        let balances = self
            .repository
            .list_balances_for_accrual(owner_id, year, 12)
            .await?;
        let mut balances_by_type: HashMap<i64, Vec<LeaveBalanceRecord>> = HashMap::new();
        for balance in balances {
            balances_by_type
                .entry(balance.leave_type_id)
                .or_default()
                .push(balance);
        }
        let mut errors = Vec::new();
        for leave_type in leave_types {
            let Some(yearly_allowance) = yearly_allowance(&leave_type) else {
                continue;
            };
            let Some(type_balances) = balances_by_type.get(&leave_type.id) else {
                continue;
            };
            for balance in type_balances {
                if balance.last_accrual_month > 0 {
                    continue;
                }
                if let Err(error) = self
                    .repository
                    .add_to_entitled_days(
                        owner_id,
                        balance.employee_id,
                        leave_type.id,
                        year,
                        yearly_allowance,
                        12,
                    )
                    .await
                {
                    errors.push(format!(
                        "grant future-year allowance for owner {owner_id}, employee {}, leave type {}, year {year}: {error}",
                        balance.employee_id, leave_type.id
                    ));
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(LeaveError::Other(errors.join("\n")))
        }
    }

    async fn ensure_leave_balances(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<(), LeaveError> {
        let now = Utc::now();
        let year = now.year();
        let seeded = self
            .repository
            .seed_missing_leave_balances(business_id, employee_id, year)
            .await?;
        if seeded == 0 {
            return Ok(());
        }
        Self::accrue_for_owner(
            self.repository.as_ref(),
            business_id,
            year,
            now.month() as i32,
        )
        .await
    }

    async fn refresh_leave_entitlements(&self, business_id: i64) -> Result<(), LeaveError> {
        let now = Utc::now();
        let year = now.year();
        let _ = self
            .repository
            .seed_missing_leave_balances(business_id, 0, year)
            .await?;
        Self::accrue_for_owner(
            self.repository.as_ref(),
            business_id,
            year,
            now.month() as i32,
        )
        .await
    }

    async fn accrue_for_owner(
        repository: &dyn LeaveRepository,
        owner_id: i64,
        year: i32,
        month: i32,
    ) -> Result<(), LeaveError> {
        if month == 1 {
            repository
                .apply_year_end_carryover(owner_id, year - 1, year)
                .await?;
        }
        let leave_types = repository
            .list_all_active_leave_types_for_owner(owner_id)
            .await?;
        let balances = repository
            .list_balances_for_accrual(owner_id, year, month)
            .await?;
        let mut balances_by_type: HashMap<i64, Vec<LeaveBalanceRecord>> = HashMap::new();
        for balance in balances {
            balances_by_type
                .entry(balance.leave_type_id)
                .or_default()
                .push(balance);
        }
        let mut errors = Vec::new();
        for leave_type in leave_types {
            if leave_type.accrual_rule.is_empty()
                || leave_type.accrual_rule == ACCRUAL_RULE_NONE
                || leave_type.accrual_amount <= 0.0
            {
                continue;
            }
            match leave_type.accrual_rule.as_str() {
                ACCRUAL_RULE_MONTHLY => {
                    let Some(type_balances) = balances_by_type.get(&leave_type.id) else {
                        continue;
                    };
                    for balance in type_balances {
                        let last_month = if balance.last_accrual_month < 0 {
                            0
                        } else {
                            balance.last_accrual_month
                        };
                        let months_owed = month - last_month;
                        if months_owed <= 0 {
                            continue;
                        }
                        let amount = months_owed as f64 * leave_type.accrual_amount;
                        if let Err(error) = repository
                            .add_to_entitled_days(
                                owner_id,
                                balance.employee_id,
                                leave_type.id,
                                year,
                                amount,
                                month,
                            )
                            .await
                        {
                            errors.push(format!(
                                "add entitled days for owner {owner_id}, employee {}, leave type {}: {error}",
                                balance.employee_id, leave_type.id
                            ));
                        }
                    }
                }
                ACCRUAL_RULE_ANNUAL => {
                    let Some(type_balances) = balances_by_type.get(&leave_type.id) else {
                        continue;
                    };
                    for balance in type_balances {
                        if balance.last_accrual_month > 0 {
                            continue;
                        }
                        if let Err(error) = repository
                            .add_to_entitled_days(
                                owner_id,
                                balance.employee_id,
                                leave_type.id,
                                year,
                                leave_type.accrual_amount,
                                12,
                            )
                            .await
                        {
                            errors.push(format!(
                                "add annual entitled days for owner {owner_id}, employee {}, leave type {}: {error}",
                                balance.employee_id, leave_type.id
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(LeaveError::Other(errors.join("\n")))
        }
    }

    async fn leave_approvers(
        &self,
        owner_id: i64,
        request: &LeaveRequestRecord,
        leave_type: &LeaveTypeRecord,
    ) -> Vec<i64> {
        let mut levels = Vec::new();
        if leave_type.requires_approval {
            match self.repository.get_approval_chain(owner_id, "leave").await {
                Ok(Some(chain)) => levels = chain.levels,
                _ => return Vec::new(),
            }
        }
        let mut employees = match self.repository.active_employees(owner_id).await {
            Ok(employees) => employees,
            Err(_) => return Vec::new(),
        };
        if employees.len() > MAX_LEAVE_APPROVER_SCAN {
            employees.truncate(MAX_LEAVE_APPROVER_SCAN);
        }
        let mut approvers = Vec::new();
        for employee in employees {
            if employee.id == request.employee_id || employee.user_id <= 0 {
                continue;
            }
            let allowed = match self
                .repository
                .has_permission(owner_id, employee.id, PERMISSION_APPROVE_TIME_OFF)
                .await
            {
                Ok(allowed) => allowed,
                Err(_) => continue,
            };
            if !allowed {
                continue;
            }
            let matched = match self
                .approver_matches_chain(
                    owner_id,
                    employee.id,
                    request.current_approval_level,
                    &levels,
                )
                .await
            {
                Ok(matched) => matched,
                Err(_) => continue,
            };
            if !matched {
                continue;
            }
            approvers.push(employee.user_id);
        }
        approvers
    }

    async fn employee_user(&self, owner_id: i64, employee_id: i64) -> i64 {
        self.repository
            .employee_user_id(owner_id, employee_id)
            .await
            .unwrap_or(0)
    }

    async fn leave_type_name(&self, owner_id: i64, leave_type_id: i64) -> String {
        self.repository
            .get_leave_type(owner_id, leave_type_id)
            .await
            .map(|leave_type| leave_type.name)
            .unwrap_or_default()
    }

    async fn ask_approvers(
        &self,
        owner_id: i64,
        caller_user_id: i64,
        request: &LeaveRequestRecord,
        leave_type: &LeaveTypeRecord,
    ) {
        if self.notifier.is_none() {
            return;
        }
        let approvers = self.leave_approvers(owner_id, request, leave_type).await;
        let recipients: Vec<i64> = approvers
            .into_iter()
            .filter(|id| *id != caller_user_id)
            .collect();
        if recipients.is_empty() {
            return;
        }
        let mut actor = self.employee_user(owner_id, request.employee_id).await;
        if actor <= 0 {
            actor = caller_user_id;
        }
        self.notify(LeaveNotice {
            business_id: owner_id,
            event: LEAVE_NOTICE_REQUESTED.to_string(),
            actor_id: actor,
            request_id: request.id,
            leave_type: leave_type.name.clone(),
            start_date: request.start_date.clone(),
            end_date: request.end_date.clone(),
            reason: String::new(),
            needs_action: true,
            recipients,
        })
        .await;
    }

    async fn announce_decision(
        &self,
        owner_id: i64,
        approver_user_id: i64,
        request: &LeaveRequestRecord,
        event: &str,
        reason: &str,
    ) {
        if self.notifier.is_none() {
            return;
        }
        self.resolve(owner_id, request.id).await;
        let employee = self.employee_user(owner_id, request.employee_id).await;
        if employee <= 0 || employee == approver_user_id {
            return;
        }
        let leave_type = self.leave_type_name(owner_id, request.leave_type_id).await;
        self.notify(LeaveNotice {
            business_id: owner_id,
            event: event.to_string(),
            actor_id: approver_user_id,
            request_id: request.id,
            leave_type,
            start_date: request.start_date.clone(),
            end_date: request.end_date.clone(),
            reason: reason.to_string(),
            needs_action: false,
            recipients: vec![employee],
        })
        .await;
    }

    async fn resolve(&self, owner_id: i64, request_id: i64) {
        if let Some(notifier) = &self.notifier {
            let _ = notifier.resolve(owner_id, request_id).await;
        }
    }

    async fn notify(&self, notice: LeaveNotice) {
        if let Some(notifier) = &self.notifier {
            let _ = notifier.notify(notice).await;
        }
    }
}

pub fn has_dash_leave_approve_permission(auth_user: &AuthUser) -> bool {
    auth_user.has_app_permission(APP_HR, DASH_PERMISSION_APPROVE_TIME_OFF)
        && auth_user.has_any_app_scope(APP_HR)
}

pub fn leave_balance_refusal(error: &LeaveBalanceError) -> String {
    let leave_type = if error.leave_type_name.is_empty() {
        "this leave type".to_string()
    } else {
        error.leave_type_name.clone()
    };
    if !error.insufficiency {
        return format!(
            "No {} allowance is set up for this employee in {}.",
            leave_type, error.year
        );
    }
    format!(
        "Not enough {} in {}: {} of {} days left, {} requested.",
        leave_type,
        error.year,
        format_leave_days(error.remaining_days),
        format_leave_days(error.entitled_days),
        format_leave_days(error.requested_days)
    )
}

pub fn normalize_leave_calendar_params(
    params: LeaveCalendarParams,
) -> Result<LeaveCalendarParams, LeaveError> {
    if params.location_id < 0 {
        return Err(LeaveError::InvalidCalendarLocation);
    }
    let from = params.date_from.trim().to_string();
    let to = params.date_to.trim().to_string();
    validate_date_range(&from, &to)?;
    Ok(LeaveCalendarParams {
        location_id: params.location_id,
        date_from: from,
        date_to: to,
    })
}

fn current_leave_year() -> i32 {
    Utc::now().year()
}

pub fn leave_request_status_allows_balance_change(status: &str) -> bool {
    status == LEAVE_STATUS_PENDING
}

pub fn leave_status_approved() -> &'static str {
    LEAVE_STATUS_APPROVED
}

pub fn leave_status_canceled() -> &'static str {
    LEAVE_STATUS_CANCELED
}

pub fn remaining_balance_days(balance: &LeaveBalanceRecord) -> f64 {
    remaining_balance(balance)
}
