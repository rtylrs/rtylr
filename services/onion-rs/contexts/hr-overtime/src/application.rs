use onion_platform::tenant::TenantResolver;
use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Duration, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;

use crate::domain::{
    normalize_overtime_list_params, validate_overtime_decision, ApprovalChainInfo,
    ListOvertimeRequestsParams, OvertimeConfigRecord, OvertimeDetectionCandidate, OvertimeError,
    OvertimeRequestRecord,
};

#[async_trait]
pub trait OvertimeRepository: Send + Sync {
    async fn list_overtime_requests(
        &self,
        business_id: i64,
        params: &ListOvertimeRequestsParams,
    ) -> Result<(Vec<OvertimeRequestRecord>, i64), OvertimeError>;
    async fn get_overtime_request(
        &self,
        business_id: i64,
        request_id: i64,
    ) -> Result<OvertimeRequestRecord, OvertimeError>;
    async fn create_overtime_request(
        &self,
        business_id: i64,
        req: &OvertimeRequestRecord,
    ) -> Result<OvertimeRequestRecord, OvertimeError>;
    async fn approve_overtime_request(
        &self,
        business_id: i64,
        request_id: i64,
        approver_id: i64,
        multiplier: f64,
    ) -> Result<(), OvertimeError>;
    async fn advance_overtime_approval_level(
        &self,
        business_id: i64,
        request_id: i64,
        current_level: i32,
    ) -> Result<(), OvertimeError>;
    async fn reject_overtime_request(
        &self,
        business_id: i64,
        request_id: i64,
        rejection_reason: &str,
    ) -> Result<(), OvertimeError>;
    async fn create_flagged_overtime_request(
        &self,
        business_id: i64,
        employee_id: i64,
        date: &str,
        extra_minutes: i32,
    ) -> Result<(), OvertimeError>;
    async fn list_flagged_for_date(
        &self,
        business_id: i64,
        date: &str,
    ) -> Result<Vec<OvertimeRequestRecord>, OvertimeError>;
    async fn list_overtime_candidates(
        &self,
        business_id: i64,
        date: &str,
        threshold_minutes: i32,
    ) -> Result<Vec<OvertimeDetectionCandidate>, OvertimeError>;
    async fn get_overtime_config(
        &self,
        business_id: i64,
    ) -> Result<OvertimeConfigRecord, OvertimeError>;
    async fn upsert_overtime_config(
        &self,
        business_id: i64,
        cfg: &OvertimeConfigRecord,
    ) -> Result<(), OvertimeError>;
    async fn list_all_configured_owner_ids(
        &self,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<i64>, OvertimeError>;
    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, OvertimeError>;
    async fn get_employee_business_id(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<i64, OvertimeError>;
    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, OvertimeError>;
    async fn has_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, OvertimeError>;
    async fn get_approval_chain(
        &self,
        business_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainInfo>, OvertimeError>;
}

pub struct OvertimeService {
    repository: Arc<dyn OvertimeRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl OvertimeService {
    pub fn new(repository: Arc<dyn OvertimeRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_overtime_requests(
        &self,
        business_id: i64,
        params: ListOvertimeRequestsParams,
    ) -> Result<(Vec<OvertimeRequestRecord>, i64), OvertimeError> {
        let mut params = normalize_overtime_list_params(params);
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        self.repository
            .list_overtime_requests(business_id, &params)
            .await
    }

    async fn caller_employee_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, OvertimeError> {
        if business_id <= 0 || user_id <= 0 {
            return Err(OvertimeError::AccessDenied);
        }
        match self
            .repository
            .get_employee_id_by_user_id(business_id, user_id)
            .await
        {
            Ok(employee_id) if employee_id > 0 => Ok(employee_id),
            _ => Err(OvertimeError::AccessDenied),
        }
    }

    async fn authorize_overtime_subject(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        target_employee_id: i64,
    ) -> Result<(), OvertimeError> {
        match self
            .repository
            .get_employee_business_id(business_id, target_employee_id)
            .await
        {
            Ok(target_business_id) if target_business_id == business_id => {}
            _ => return Err(OvertimeError::AccessDenied),
        }
        if has_dash_overtime_permission(auth_user, &["hr:employees:manage"]) {
            return Ok(());
        }

        let caller_employee_id = self.caller_employee_id(business_id, caller_user_id).await?;
        if target_employee_id == caller_employee_id {
            return Ok(());
        }

        let allowed = self
            .repository
            .has_permission(
                business_id,
                caller_employee_id,
                crate::domain::PERMISSION_MANAGE_EMPLOYEES,
            )
            .await
            .map_err(|_| OvertimeError::AccessDenied)?;
        if !allowed {
            return Err(OvertimeError::AccessDenied);
        }
        Ok(())
    }

    pub async fn create_overtime_request(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        mut req: OvertimeRequestRecord,
    ) -> Result<OvertimeRequestRecord, OvertimeError> {
        self.authorize_overtime_subject(auth_user, business_id, caller_user_id, req.employee_id)
            .await?;
        req.status = crate::domain::OVERTIME_STATUS_PENDING.to_string();
        req.current_approval_level = 0;
        self.repository
            .create_overtime_request(business_id, &req)
            .await
    }

    pub async fn approve_overtime(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        request_id: i64,
        mut multiplier: f64,
    ) -> Result<(), OvertimeError> {
        let (req, approver_employee_id, chain) = self
            .authorized_overtime_decision(auth_user, business_id, request_id, auth_user.user_id)
            .await?;

        if req.current_approval_level.wrapping_add(1) < chain.total_levels {
            return self
                .repository
                .advance_overtime_approval_level(
                    business_id,
                    request_id,
                    req.current_approval_level,
                )
                .await;
        }

        if multiplier <= 0.0 {
            let cfg = self.repository.get_overtime_config(business_id).await?;
            if cfg.default_multiplier <= 0.0 {
                return Err(OvertimeError::ConfigNotFound);
            }
            multiplier = cfg.default_multiplier;
        }

        self.repository
            .approve_overtime_request(business_id, request_id, approver_employee_id, multiplier)
            .await
    }

    pub async fn reject_overtime(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        request_id: i64,
        rejection_reason: &str,
    ) -> Result<(), OvertimeError> {
        validate_overtime_decision(false, rejection_reason)?;
        self.authorized_overtime_decision(auth_user, business_id, request_id, auth_user.user_id)
            .await?;
        self.repository
            .reject_overtime_request(business_id, request_id, rejection_reason.trim())
            .await
    }

    pub async fn get_overtime_config(
        &self,
        business_id: i64,
    ) -> Result<OvertimeConfigRecord, OvertimeError> {
        self.repository.get_overtime_config(business_id).await
    }

    pub async fn upsert_overtime_config(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        caller_user_id: i64,
        cfg: OvertimeConfigRecord,
    ) -> Result<(), OvertimeError> {
        if !has_dash_overtime_permission(auth_user, &["hr:employees:manage"]) {
            let employee_id = self.caller_employee_id(business_id, caller_user_id).await?;
            let allowed = self
                .repository
                .has_permission(
                    business_id,
                    employee_id,
                    crate::domain::PERMISSION_MANAGE_HR_CONFIG,
                )
                .await
                .map_err(|_| OvertimeError::AccessDenied)?;
            if !allowed {
                return Err(OvertimeError::AccessDenied);
            }
        }
        self.repository
            .upsert_overtime_config(business_id, &cfg)
            .await
    }

    async fn detect_and_flag_overtime(
        repository: &dyn OvertimeRepository,
        business_id: i64,
        date: &str,
    ) -> Result<(), OvertimeError> {
        let cfg = match repository.get_overtime_config(business_id).await {
            Ok(cfg) => cfg,
            Err(OvertimeError::ConfigNotFound) => return Ok(()),
            Err(error) => return Err(error),
        };
        if !cfg.auto_detect_enabled {
            return Ok(());
        }

        let existing = repository.list_flagged_for_date(business_id, date).await?;
        let existing_employees: HashSet<i64> = existing
            .into_iter()
            .map(|request| request.employee_id)
            .collect();

        let candidates = repository
            .list_overtime_candidates(business_id, date, cfg.daily_threshold_minutes)
            .await?;
        for candidate in &candidates {
            if existing_employees.contains(&candidate.employee_id) {
                continue;
            }
            repository
                .create_flagged_overtime_request(
                    business_id,
                    candidate.employee_id,
                    &candidate.date,
                    candidate.extra_minutes,
                )
                .await?;
        }
        Ok(())
    }

    pub async fn run_daily_detection(
        repository: &dyn OvertimeRepository,
    ) -> Result<(), OvertimeError> {
        const PAGE_SIZE: i32 = 100;
        const MAX_PAGES: i32 = 100;

        let mut business_ids = Vec::new();
        for page in 0..MAX_PAGES {
            let ids = repository
                .list_all_configured_owner_ids(PAGE_SIZE, page * PAGE_SIZE)
                .await?;
            let count = ids.len();
            business_ids.extend(ids);
            if count < PAGE_SIZE as usize {
                break;
            }
        }

        let yesterday = (Utc::now().date_naive() - Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();
        for business_id in business_ids {
            if let Err(error) =
                Self::detect_and_flag_overtime(repository, business_id, &yesterday).await
            {
                eprintln!("overtime detection failed for business {business_id}: {error:?}");
            }
        }
        Ok(())
    }

    async fn authorized_overtime_decision(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        request_id: i64,
        approver_user_id: i64,
    ) -> Result<(OvertimeRequestRecord, i64, ApprovalChainInfo), OvertimeError> {
        let dash_can_approve = has_dash_overtime_permission(auth_user, &["hr:time_off:approve"]);
        if approver_user_id <= 0 {
            return Err(OvertimeError::AccessDenied);
        }
        let mut approver_employee_id = 0_i64;
        match self
            .repository
            .get_employee_id_by_user_id(business_id, approver_user_id)
            .await
        {
            Ok(employee_id) => {
                approver_employee_id = employee_id;
                if !dash_can_approve && approver_employee_id <= 0 {
                    return Err(OvertimeError::AccessDenied);
                }
            }
            Err(_) => {
                if !dash_can_approve {
                    return Err(OvertimeError::AccessDenied);
                }
            }
        }
        if !dash_can_approve {
            let allowed = self
                .repository
                .has_permission(
                    business_id,
                    approver_employee_id,
                    crate::domain::PERMISSION_APPROVE_OVERTIME,
                )
                .await?;
            if !allowed {
                return Err(OvertimeError::ApproverNotAllowed);
            }
        }
        let req = self
            .repository
            .get_overtime_request(business_id, request_id)
            .await?;
        if approver_employee_id > 0 && req.employee_id == approver_employee_id {
            return Err(OvertimeError::SelfApproval);
        }
        if dash_can_approve {
            return Ok((
                req.clone(),
                approver_employee_id,
                ApprovalChainInfo {
                    total_levels: req.current_approval_level.wrapping_add(1),
                    levels: Vec::new(),
                },
            ));
        }
        let chain = self
            .repository
            .get_approval_chain(business_id, "overtime")
            .await?
            .ok_or(OvertimeError::ApprovalChainNotConfigured)?;
        if chain.total_levels <= 0 || chain.levels.is_empty() {
            return Err(OvertimeError::ApprovalChainNotConfigured);
        }
        let matched = self
            .approver_matches_chain(
                business_id,
                approver_employee_id,
                req.current_approval_level,
                &chain.levels,
            )
            .await?;
        if !matched {
            return Err(OvertimeError::ApproverNotAllowed);
        }
        Ok((req, approver_employee_id, chain))
    }

    async fn approver_matches_chain(
        &self,
        business_id: i64,
        employee_id: i64,
        current_level: i32,
        levels: &[crate::domain::ApprovalLevelInfo],
    ) -> Result<bool, OvertimeError> {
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
        if level.approver_employee_id > 0 {
            return Ok(level.approver_employee_id == employee_id);
        }
        if level.approver_role_id <= 0 {
            return Ok(false);
        }
        self.repository
            .has_role(business_id, employee_id, level.approver_role_id)
            .await
    }
}

fn has_dash_overtime_permission(auth_user: &AuthUser, permissions: &[&str]) -> bool {
    if !auth_user.has_any_app_scope(APP_HR) {
        return false;
    }
    permissions
        .iter()
        .any(|permission| auth_user.has_app_permission(APP_HR, permission))
}
