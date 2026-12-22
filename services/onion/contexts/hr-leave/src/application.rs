use onion_platform::tenant::TenantResolver;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Datelike, Duration, NaiveDateTime, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;

use crate::domain::{
    apply_leave_type_patch, format_leave_days, leave_day_allocations, parse_leave_date,
    remaining_balance, total_allocated_days, validate_date_range, validate_leave_type,
    ApprovalChainInfo, ApprovalLevelInfo, EmployeeRef, LeaveBalanceError, LeaveBalanceRecord,
    LeaveCalendarParams, LeaveDayAllocation, LeaveError, LeaveRequestRecord, LeaveTypePatch,
    LeaveTypeRecord, ListLeaveRequestsParams, ListLeaveTypesParams, ACCRUAL_RULE_ANNUAL,
    ACCRUAL_RULE_MONTHLY, DASH_PERMISSION_APPROVE_TIME_OFF, LEAVE_NOTICE_APPROVED,
    LEAVE_NOTICE_REJECTED, LEAVE_NOTICE_REQUESTED, LEAVE_STATUS_APPROVED, LEAVE_STATUS_CANCELED,
    LEAVE_STATUS_PENDING, PERMISSION_APPROVE_TIME_OFF,
};

const MAX_LEAVE_APPROVER_SCAN: i64 = 500;
const ACCRUAL_BATCH_SIZE: usize = 500;
pub const MAX_LISTED_LEAVE_BALANCES: usize = 500;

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
        future_years: &[i32],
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
    async fn prepare_future_balances(
        &self,
        business_id: i64,
        employee_id: i64,
        year: i32,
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
        employee_ids: &[i64],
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
    async fn roles_with_permission(
        &self,
        owner_id: i64,
        permission_key: &str,
    ) -> Result<Vec<i64>, LeaveError>;
    async fn employees_with_roles(
        &self,
        owner_id: i64,
        employee_ids: &[i64],
        role_ids: &[i64],
    ) -> Result<HashSet<i64>, LeaveError>;
    async fn active_employees(
        &self,
        owner_id: i64,
        limit: i64,
    ) -> Result<Vec<EmployeeRef>, LeaveError>;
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

        let current_year = current_leave_year();
        let mut future_years = Vec::new();
        for allocation in &allocations {
            if allocation.year > current_year {
                future_years.push(allocation.year);
            } else if allocation.year == current_year {
                self.ensure_leave_balances(owner_id, request.employee_id)
                    .await?;
            }
        }

        let created = match self
            .repository
            .create_leave_request_with_balance(owner_id, &request, &allocations, &future_years)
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
                if year > current_year {
                    return Err(error);
                }
            }
        }
        let items = self
            .repository
            .list_leave_balances(business_id, scoped_employee_id, year)
            .await?;
        if items.len() < MAX_LISTED_LEAVE_BALANCES {
            let total = items.len() as i64;
            return Ok((items, total));
        }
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
        levels: &[ApprovalLevelInfo],
    ) -> Result<bool, LeaveError> {
        if levels.is_empty() {
            return Ok(true);
        }
        let Some(level) = approval_level(current_level, levels) else {
            return Ok(false);
        };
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
        self.repository
            .prepare_future_balances(business_id, employee_id, year)
            .await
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
            let Some(type_balances) = balances_by_type.get(&leave_type.id) else {
                continue;
            };
            for grant in accrual_grants(&leave_type, type_balances, month) {
                for employee_ids in grant.employee_ids.chunks(ACCRUAL_BATCH_SIZE) {
                    if let Err(error) = repository
                        .add_to_entitled_days(
                            owner_id,
                            employee_ids,
                            leave_type.id,
                            year,
                            grant.days,
                            grant.month,
                        )
                        .await
                    {
                        errors.push(format!(
                            "add entitled days for owner {owner_id}, {} employees, leave type {}: {error}",
                            employee_ids.len(),
                            leave_type.id
                        ));
                    }
                }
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
        let level = if levels.is_empty() {
            None
        } else {
            match approval_level(request.current_approval_level, &levels) {
                Some(level) => Some(level),
                None => return Vec::new(),
            }
        };
        let Ok(employees) = self
            .repository
            .active_employees(owner_id, MAX_LEAVE_APPROVER_SCAN)
            .await
        else {
            return Vec::new();
        };
        let employee_ids: Vec<i64> = employees.iter().map(|employee| employee.id).collect();
        let Ok(permitted_roles) = self
            .repository
            .roles_with_permission(owner_id, PERMISSION_APPROVE_TIME_OFF)
            .await
        else {
            return Vec::new();
        };
        let Ok(permitted) = self
            .repository
            .employees_with_roles(owner_id, &employee_ids, &permitted_roles)
            .await
        else {
            return Vec::new();
        };
        let mut level_role_holders = HashSet::new();
        if let Some(level) = level.filter(|level| level.approver_role_id > 0) {
            level_role_holders = self
                .repository
                .employees_with_roles(owner_id, &employee_ids, &[level.approver_role_id])
                .await
                .unwrap_or_default();
        }
        employees
            .into_iter()
            .filter(|employee| {
                employee.id != request.employee_id
                    && employee.user_id > 0
                    && permitted.contains(&employee.id)
                    && level.is_none_or(|level| {
                        level.approver_employee_id == employee.id
                            || level_role_holders.contains(&employee.id)
                    })
            })
            .map(|employee| employee.user_id)
            .collect()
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

fn approval_level(current_level: i32, levels: &[ApprovalLevelInfo]) -> Option<&ApprovalLevelInfo> {
    let target_level = current_level.wrapping_add(1);
    levels
        .iter()
        .find(|level| level.level_order == target_level)
        .or_else(|| levels.get(usize::try_from(current_level).ok()?))
}

#[derive(Debug, PartialEq)]
struct AccrualGrant {
    days: f64,
    month: i32,
    employee_ids: Vec<i64>,
}

/// Groups the employees owed the same number of days, so each group is one update.
fn accrual_grants(
    leave_type: &LeaveTypeRecord,
    balances: &[LeaveBalanceRecord],
    month: i32,
) -> Vec<AccrualGrant> {
    let monthly = leave_type.accrual_rule == ACCRUAL_RULE_MONTHLY;
    if leave_type.accrual_amount <= 0.0
        || !(monthly || leave_type.accrual_rule == ACCRUAL_RULE_ANNUAL)
    {
        return Vec::new();
    }
    // One update covers every balance an employee has for the type, so a second
    // balance must not grant the days again.
    let mut granted = HashSet::new();
    let mut employees_by_months_owed: BTreeMap<i32, Vec<i64>> = BTreeMap::new();
    for balance in balances {
        let months_owed = if monthly {
            month - balance.last_accrual_month.max(0)
        } else {
            i32::from(balance.last_accrual_month <= 0)
        };
        if months_owed > 0 && granted.insert(balance.employee_id) {
            employees_by_months_owed
                .entry(months_owed)
                .or_default()
                .push(balance.employee_id);
        }
    }
    employees_by_months_owed
        .into_iter()
        .map(|(months_owed, employee_ids)| AccrualGrant {
            days: f64::from(months_owed) * leave_type.accrual_amount,
            month: if monthly { month } else { 12 },
            employee_ids,
        })
        .collect()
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

#[cfg(test)]
mod future_tests;
