use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;

use crate::domain::{
    is_valid_asset_condition, parse_date_strict, ApprovalChainInfo, AssetRecord, CreateAssetParams,
    CreateEquipmentRequestParams, EquipmentError, EquipmentRequestRecord, ListAssetsParams,
    ListEquipmentRequestsParams, ASSET_CONDITION_GOOD, EQUIPMENT_STATUS_APPROVED,
    EQUIPMENT_STATUS_PENDING, EQUIPMENT_STATUS_REJECTED,
};

#[async_trait]
pub trait EquipmentRepository: Send + Sync {
    async fn create_equipment_request(
        &self,
        business_id: i64,
        params: &CreateEquipmentRequestParams,
    ) -> Result<EquipmentRequestRecord, EquipmentError>;
    async fn get_equipment_request(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<EquipmentRequestRecord, EquipmentError>;
    async fn list_equipment_requests(
        &self,
        business_id: i64,
        params: &ListEquipmentRequestsParams,
    ) -> Result<(Vec<EquipmentRequestRecord>, i64), EquipmentError>;
    async fn update_equipment_request_status(
        &self,
        business_id: i64,
        id: i64,
        expected_level: i32,
        status: &str,
        level: i32,
        approved_by: i64,
        reason: &str,
    ) -> Result<(), EquipmentError>;
    async fn create_asset(
        &self,
        business_id: i64,
        params: &CreateAssetParams,
    ) -> Result<AssetRecord, EquipmentError>;
    async fn get_asset(&self, business_id: i64, id: i64) -> Result<AssetRecord, EquipmentError>;
    async fn list_assets(
        &self,
        business_id: i64,
        params: &ListAssetsParams,
    ) -> Result<(Vec<AssetRecord>, i64), EquipmentError>;
    async fn assign_asset_to_employee(
        &self,
        business_id: i64,
        asset_id: i64,
        employee_id: i64,
    ) -> Result<(), EquipmentError>;
    async fn unassign_asset(&self, business_id: i64, asset_id: i64) -> Result<(), EquipmentError>;
    async fn employee_belongs_to_business(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<bool, EquipmentError>;
    async fn employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, EquipmentError>;
    async fn employee_has_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, EquipmentError>;
    async fn get_approval_chain(
        &self,
        business_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainInfo>, EquipmentError>;
}

pub struct EquipmentService {
    repository: Arc<dyn EquipmentRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl EquipmentService {
    pub fn new(repository: Arc<dyn EquipmentRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn create_equipment_request(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        mut params: CreateEquipmentRequestParams,
    ) -> Result<EquipmentRequestRecord, EquipmentError> {
        self.authorize_equipment_subject(auth_user, business_id, params.employee_id)
            .await?;

        params.item_name = params.item_name.trim().to_string();
        if params.item_name.is_empty() {
            return Err(EquipmentError::EmptyItemName);
        }
        if params.quantity < 1 {
            return Err(EquipmentError::NonPositiveQuantity);
        }
        if !params.needed_by_date.is_empty() {
            let trimmed = params.needed_by_date.trim();
            let parsed = parse_date_strict(trimmed).ok_or(EquipmentError::InvalidNeededByDate)?;
            params.needed_by_date = parsed.format("%Y-%m-%d").to_string();
        }

        self.repository
            .create_equipment_request(business_id, &params)
            .await
    }

    async fn authorize_equipment_subject(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        requested_employee_id: i64,
    ) -> Result<i64, EquipmentError> {
        if auth_user.user_id <= 0 || business_id <= 0 {
            return Err(EquipmentError::AccessDenied);
        }
        if requested_employee_id <= 0 {
            return Err(EquipmentError::EmployeeNotFound);
        }
        if !self
            .repository
            .employee_belongs_to_business(business_id, requested_employee_id)
            .await?
        {
            return Err(EquipmentError::EmployeeNotFound);
        }

        match self
            .employee_id_for_user(business_id, auth_user.user_id)
            .await
        {
            Ok(actor_employee_id) if actor_employee_id == requested_employee_id => {
                return Ok(actor_employee_id)
            }
            Ok(_) => {}
            Err(EquipmentError::EmployeeNotFound) => {}
            Err(error) => return Err(error),
        }
        if !equipment_user_can_manage(auth_user) {
            return Err(EquipmentError::AccessDenied);
        }
        Ok(0)
    }

    async fn employee_id_for_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, EquipmentError> {
        let employee_id = self
            .repository
            .employee_id_by_user_id(business_id, user_id)
            .await?;
        if employee_id <= 0 {
            return Err(EquipmentError::EmployeeNotFound);
        }
        Ok(employee_id)
    }

    pub async fn list_equipment_requests(
        &self,
        business_id: i64,
        mut params: ListEquipmentRequestsParams,
    ) -> Result<(Vec<EquipmentRequestRecord>, i64), EquipmentError> {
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
            .list_equipment_requests(business_id, &params)
            .await
    }

    pub async fn approve_equipment_request(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        request_id: i64,
        approve: bool,
        reason: String,
    ) -> Result<(), EquipmentError> {
        let req = self
            .repository
            .get_equipment_request(business_id, request_id)
            .await?;
        if req.status != EQUIPMENT_STATUS_PENDING {
            return Err(EquipmentError::RequestNotPending);
        }

        if auth_user.user_id <= 0 {
            return Err(EquipmentError::AccessDenied);
        }
        let actor_employee_id = match self
            .employee_id_for_user(business_id, auth_user.user_id)
            .await
        {
            Ok(employee_id) => employee_id,
            Err(_) => return Err(EquipmentError::AccessDenied),
        };
        if actor_employee_id == req.employee_id {
            return Err(EquipmentError::SelfApproval);
        }
        if !equipment_user_can_manage(auth_user) {
            return Err(EquipmentError::ApproverNotAllowed);
        }

        let chain = self
            .repository
            .get_approval_chain(business_id, "equipment")
            .await?;
        let Some(chain) = chain else {
            let status = if approve {
                EQUIPMENT_STATUS_APPROVED
            } else {
                EQUIPMENT_STATUS_REJECTED
            };
            return self
                .repository
                .update_equipment_request_status(
                    business_id,
                    request_id,
                    req.current_approval_level,
                    status,
                    req.current_approval_level,
                    actor_employee_id,
                    &reason,
                )
                .await;
        };

        let approver_matches = self
            .equipment_approver_matches_level(
                business_id,
                actor_employee_id,
                req.current_approval_level,
                &chain.levels,
            )
            .await?;
        if !approver_matches {
            return Err(EquipmentError::ApproverNotAllowed);
        }
        if req.current_approval_level == i32::MAX {
            return Err(EquipmentError::RequestNotPending);
        }
        if !approve {
            return self
                .repository
                .update_equipment_request_status(
                    business_id,
                    request_id,
                    req.current_approval_level,
                    EQUIPMENT_STATUS_REJECTED,
                    req.current_approval_level,
                    actor_employee_id,
                    &reason,
                )
                .await;
        }

        let next_level = req.current_approval_level + 1;
        let total_levels = if chain.total_levels <= 0 {
            chain.levels.len() as i32
        } else {
            chain.total_levels
        };
        if next_level < total_levels {
            self.repository
                .update_equipment_request_status(
                    business_id,
                    request_id,
                    req.current_approval_level,
                    EQUIPMENT_STATUS_PENDING,
                    next_level,
                    0,
                    "",
                )
                .await
        } else {
            self.repository
                .update_equipment_request_status(
                    business_id,
                    request_id,
                    req.current_approval_level,
                    EQUIPMENT_STATUS_APPROVED,
                    next_level,
                    actor_employee_id,
                    "",
                )
                .await
        }
    }

    async fn equipment_approver_matches_level(
        &self,
        business_id: i64,
        employee_id: i64,
        current_level: i32,
        levels: &[crate::domain::ApprovalLevelInfo],
    ) -> Result<bool, EquipmentError> {
        if levels.is_empty() {
            return Ok(false);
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
        if level.approver_employee_id > 0 {
            return Ok(level.approver_employee_id == employee_id);
        }
        if level.approver_role_id <= 0 {
            return Ok(false);
        }
        self.repository
            .employee_has_role(business_id, employee_id, level.approver_role_id)
            .await
    }

    pub async fn create_asset(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        mut params: CreateAssetParams,
    ) -> Result<AssetRecord, EquipmentError> {
        require_equipment_manager(auth_user)?;
        params.condition = params.condition.trim().to_string();
        if params.condition.is_empty() {
            params.condition = ASSET_CONDITION_GOOD.to_string();
        }
        if !is_valid_asset_condition(&params.condition) {
            return Err(EquipmentError::InvalidAssetCondition);
        }
        self.repository.create_asset(business_id, &params).await
    }

    pub async fn list_assets(
        &self,
        business_id: i64,
        mut params: ListAssetsParams,
    ) -> Result<(Vec<AssetRecord>, i64), EquipmentError> {
        if let Some(condition) = params.condition.as_deref() {
            let trimmed = condition.trim();
            if trimmed.is_empty() {
                params.condition = None;
            } else {
                if !is_valid_asset_condition(trimmed) {
                    return Err(EquipmentError::InvalidAssetCondition);
                }
                params.condition = Some(trimmed.to_string());
            }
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
        self.repository.list_assets(business_id, &params).await
    }

    pub async fn assign_asset(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        asset_id: i64,
        employee_id: i64,
    ) -> Result<(), EquipmentError> {
        require_equipment_manager(auth_user)?;
        let asset = self.repository.get_asset(business_id, asset_id).await?;
        if asset.status == "assigned" {
            return Err(EquipmentError::AssetAlreadyAssigned);
        }
        self.repository
            .assign_asset_to_employee(business_id, asset_id, employee_id)
            .await
    }

    pub async fn unassign_asset(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        asset_id: i64,
    ) -> Result<(), EquipmentError> {
        require_equipment_manager(auth_user)?;
        self.repository.get_asset(business_id, asset_id).await?;
        self.repository.unassign_asset(business_id, asset_id).await
    }
}

fn equipment_user_can_manage(auth_user: &AuthUser) -> bool {
    if auth_user.is_business_admin() {
        return true;
    }
    if !auth_user.has_any_app_scope(APP_HR) {
        return false;
    }
    auth_user.has_app_permission(APP_HR, "hr:employees:manage")
        || auth_user.has_app_permission(APP_HR, "hr:time_off:approve")
}

fn require_equipment_manager(auth_user: &AuthUser) -> Result<(), EquipmentError> {
    if auth_user.user_id <= 0 || !equipment_user_can_manage(auth_user) {
        return Err(EquipmentError::AccessDenied);
    }
    Ok(())
}
