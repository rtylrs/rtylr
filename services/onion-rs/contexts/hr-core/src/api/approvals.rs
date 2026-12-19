use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::hr::approval_chain::v1::types::{
    ApprovalChainLevelPayload, ApprovalChainPayload, UpsertApprovalChainRequest,
    UpsertApprovalChainResponse,
};

use super::{
    decode_contract_json, nonzero_i64, read_body_bytes, require_authenticated, resolve_business,
    unix_time, validation_failed, CoreService,
};
use crate::domain::{ApprovalChainLevelRecord, ApprovalChainRecord};

fn chain_payload(chain: &ApprovalChainRecord) -> ApprovalChainPayload {
    ApprovalChainPayload {
        id: chain.id,
        owner_id: chain.owner_id,
        request_type: chain.request_type.clone(),
        name: chain.name.clone(),
        delegation_enabled: false,
        levels: chain
            .levels
            .iter()
            .map(|level| ApprovalChainLevelPayload {
                id: level.id,
                owner_id: level.owner_id,
                chain_id: level.approval_chain_id,
                level_order: level.level_order,
                approver_type: level.approver_type.clone(),
                approver_role_id: nonzero_i64(level.approver_role_id),
                approver_employee_id: nonzero_i64(level.approver_employee_id),
                threshold_min_value: None,
                threshold_max_value: None,
                timeout_days: 0,
                timeout_action: String::new(),
                created_at: unix_time(level.created_at),
                updated_at: 0,
            })
            .collect(),
        created_at: unix_time(chain.created_at),
        updated_at: unix_time(chain.updated_at),
    }
}

pub(super) async fn upsert_approval_chain(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpsertApprovalChainRequest = match decode_contract_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.id {
        None => violations.push("id is required".to_string()),
        Some(value) if value <= 0 => violations.push("id must be greater than 0".to_string()),
        _ => {}
    }
    if req.request_type.is_empty() {
        violations.push("request_type is required".to_string());
    }
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.levels.is_empty() {
        violations.push("levels must have at least 1 items".to_string());
    }
    if !violations.is_empty() {
        return validation_failed(violations);
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if !service
        .can_manage_approval_chain(&auth_user, business_id)
        .await
    {
        return super::permission_denied();
    }
    let levels = req
        .levels
        .iter()
        .map(|level| ApprovalChainLevelRecord {
            level_order: level.level_order,
            approver_type: level.approver_type.clone(),
            approver_role_id: level.approver_role_id.unwrap_or(0),
            approver_employee_id: level.approver_employee_id.unwrap_or(0),
            ..Default::default()
        })
        .collect();
    let chain = ApprovalChainRecord {
        request_type: req.request_type,
        name: req.name,
        levels,
        ..Default::default()
    };
    match service.upsert_approval_chain(business_id, chain).await {
        Ok(saved) => json_response(
            StatusCode::OK,
            &UpsertApprovalChainResponse {
                chain: Some(Box::new(chain_payload(&saved))),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update approval chain",
        ),
    }
}
