use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    contract_body, first_query_value, json_response, validation_error_response,
};
use voxie_contracts::contracts::hub::feature::v1::types as feature;

use crate::feature::domain::{Condition, EvalContext, Flag, Resolution, Rule, Target};
use crate::feature::service::{FeatureService, DEFAULT_VARIANT};
use crate::util::{error, parse_path_i64, permission_denied};

pub fn router(service: Arc<FeatureService>) -> Router {
    Router::new()
        .route("/hub/feature/v1/features", post(resolve_features))
        .route("/hub/feature/v1/features/me", post(resolve_my_features))
        .route(
            "/hub/feature/v1/features/admin/flags",
            get(list_flags).put(upsert_flag),
        )
        .route(
            "/hub/feature/v1/features/admin/flags/{key}",
            delete(delete_flag),
        )
        .route(
            "/hub/feature/v1/features/admin/targets",
            get(list_targets).put(upsert_target),
        )
        .route(
            "/hub/feature/v1/features/admin/targets/{feature_key}/{owner_id}",
            delete(delete_target),
        )
        .route(
            "/hub/feature/v1/features/admin/rules",
            get(list_rules).post(create_rule).put(update_rule),
        )
        .route(
            "/hub/feature/v1/features/admin/rules/{id}",
            delete(delete_rule),
        )
        .with_state(service)
}

fn require_admin(user: Option<&AuthUser>) -> Result<&AuthUser, Response> {
    let Some(user) = user else {
        return Err(permission_denied());
    };
    if !user.is_business_admin() && !user.is_console_admin {
        return Err(permission_denied());
    }
    Ok(user)
}

async fn require_target_scope(
    service: &FeatureService,
    user: &AuthUser,
    requested_owner: i64,
) -> Result<(), Response> {
    require_admin(Some(user))?;
    if user.is_console_admin {
        return Ok(());
    }
    let caller_business = service
        .tenant
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| permission_denied())?;
    let target_business = service
        .tenant
        .resolve_business_id(0, requested_owner)
        .await
        .map_err(|_| permission_denied())?;
    if target_business != caller_business {
        return Err(permission_denied());
    }
    Ok(())
}

fn resolution_payload(resolution: Resolution) -> feature::FeatureResolution {
    feature::FeatureResolution {
        key: resolution.key,
        enabled: resolution.enabled,
        variant: resolution.variant,
    }
}

fn response_features(
    features: HashMap<String, Resolution>,
    _variant: String,
) -> HashMap<String, feature::FeatureResolution> {
    features
        .into_iter()
        .map(|(key, resolution)| (key, resolution_payload(resolution)))
        .collect()
}

fn flag_payload(flag: Flag) -> feature::FeatureFlag {
    feature::FeatureFlag {
        key: flag.key,
        description: flag.description,
        enabled: flag.enabled,
        rollout_percentage: flag.rollout_percentage,
        variant_on: flag.variant_on,
        variant_off: flag.variant_off,
    }
}

fn target_payload(target: Target) -> feature::FeatureTarget {
    feature::FeatureTarget {
        feature_key: target.feature_key,
        owner_id: target.owner_id,
        enabled: target.enabled,
        variant: target.variant,
    }
}

fn rule_payload(rule: Rule) -> feature::FeatureRule {
    feature::FeatureRule {
        id: rule.id,
        feature_key: rule.feature_key,
        priority: rule.priority,
        description: rule.description,
        variant: rule.variant,
        rollout_percentage: rule.rollout_percentage,
        enabled: rule.enabled,
        conditions: rule
            .conditions
            .into_iter()
            .map(|condition| feature::FeatureCondition {
                attribute: condition.attribute,
                operator: condition.operator,
                value: condition.value,
            })
            .collect(),
    }
}

fn to_conditions(input: &[feature::FeatureCondition]) -> Vec<Condition> {
    let mut out = Vec::new();
    for condition in input {
        let attribute = condition.attribute.trim();
        if attribute.is_empty() {
            continue;
        }
        out.push(Condition {
            attribute: attribute.to_string(),
            operator: condition.operator.trim().to_string(),
            value: condition.value.clone(),
        });
    }
    out
}

async fn resolve_features(
    State(service): State<Arc<FeatureService>>,
    request: Request,
) -> Response {
    let req: feature::ResolveFeaturesRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .resolve(EvalContext {
            user_id: 0,
            anonymous_id: req.subject.clone(),
            attributes: req.attributes.clone(),
        })
        .await
    {
        Ok((features, variant)) => json_response(
            StatusCode::OK,
            &feature::ResolveFeaturesResponse {
                features: response_features(features, variant.clone()),
                variant,
            },
        ),
        Err(_) => json_response(
            StatusCode::OK,
            &feature::ResolveFeaturesResponse {
                features: HashMap::new(),
                variant: DEFAULT_VARIANT.into(),
            },
        ),
    }
}

async fn resolve_my_features(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: feature::ResolveMyFeaturesRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    let mut attrs = req.attributes.clone();
    attrs.insert("user_id".into(), user.user_id.to_string());
    attrs.insert("business_id".into(), user.business_id.to_string());
    attrs.insert("plan_id".into(), user.plan_id.to_string());
    if !user.platform.is_empty() {
        attrs.insert("platform".into(), user.platform.clone());
    }
    if let Ok(email) = service.user_email(user.user_id).await {
        if !email.is_empty() {
            attrs.insert("email".into(), email);
        }
    }
    match service
        .resolve(EvalContext {
            user_id: user.user_id,
            anonymous_id: String::new(),
            attributes: attrs,
        })
        .await
    {
        Ok((features, variant)) => json_response(
            StatusCode::OK,
            &feature::ResolveMyFeaturesResponse {
                features: response_features(features, variant.clone()),
                variant,
            },
        ),
        Err(_) => json_response(
            StatusCode::OK,
            &feature::ResolveMyFeaturesResponse {
                features: HashMap::new(),
                variant: DEFAULT_VARIANT.into(),
            },
        ),
    }
}

async fn list_flags(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_admin(user.as_ref()) {
        return response;
    }
    let flags = match service.list_flags().await {
        Ok(flags) => flags,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list feature flags",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &feature::ListFlagsResponse {
            flags: flags.into_iter().map(flag_payload).collect(),
        },
    )
}

async fn upsert_flag(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: feature::UpsertFlagRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.key.is_empty() {
        return validation_error_response(vec!["key is required".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_admin(user.as_ref()) {
        return response;
    }
    let key = req.key.trim();
    if key.is_empty() {
        return error(StatusCode::BAD_REQUEST, "Feature key is required");
    }
    if service
        .upsert_flag(Flag {
            key: key.to_string(),
            description: req.description.clone(),
            enabled: req.enabled,
            rollout_percentage: req.rollout_percentage,
            variant_on: req.variant_on.clone(),
            variant_off: req.variant_off.clone(),
        })
        .await
        .is_err()
    {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to save feature flag",
        );
    }
    json_response(
        StatusCode::OK,
        &feature::UpsertFlagResponse {
            message: "Feature flag saved".into(),
        },
    )
}

async fn delete_flag(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_key): Path<String>,
) -> Response {
    if raw_key.is_empty() {
        return validation_error_response(vec!["key is required".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_admin(user.as_ref()) {
        return response;
    }
    let key = raw_key.trim();
    if key.is_empty() {
        return error(StatusCode::BAD_REQUEST, "Feature key is required");
    }
    if service.delete_flag(key).await.is_err() {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete feature flag",
        );
    }
    json_response(
        StatusCode::OK,
        &feature::DeleteFlagResponse {
            message: "Feature flag deleted".into(),
        },
    )
}

async fn list_targets(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let feature_key = first_query_value(raw_query.as_deref(), "feature_key").unwrap_or_default();
    if feature_key.is_empty() {
        return validation_error_response(vec!["feature_key is required".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_admin(user.as_ref()) {
        return response;
    }
    let key = feature_key.trim();
    if key.is_empty() {
        return error(StatusCode::BAD_REQUEST, "feature_key is required");
    }
    let targets = match service.list_targets(key).await {
        Ok(targets) => targets,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list feature targets",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &feature::ListTargetsResponse {
            targets: targets.into_iter().map(target_payload).collect(),
        },
    )
}

async fn upsert_target(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: feature::UpsertTargetRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.feature_key.is_empty() {
        return validation_error_response(vec!["feature_key is required".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    let user = match require_admin(user.as_ref()) {
        Ok(user) => user.clone(),
        Err(response) => return response,
    };
    let key = req.feature_key.trim();
    if key.is_empty() {
        return error(StatusCode::BAD_REQUEST, "feature_key is required");
    }
    if req.owner_id <= 0 {
        return error(StatusCode::BAD_REQUEST, "owner_id is required");
    }
    if let Err(response) = require_target_scope(&service, &user, req.owner_id).await {
        return response;
    }
    if service
        .upsert_target(Target {
            feature_key: key.to_string(),
            owner_id: req.owner_id,
            enabled: req.enabled,
            variant: req.variant.trim().to_string(),
        })
        .await
        .is_err()
    {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to save feature target",
        );
    }
    json_response(
        StatusCode::OK,
        &feature::UpsertTargetResponse {
            message: "Feature target saved".into(),
        },
    )
}

async fn delete_target(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path((raw_feature_key, raw_owner_id)): Path<(String, String)>,
) -> Response {
    let owner_id = match parse_path_i64(&raw_owner_id, "owner_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if raw_feature_key.is_empty() {
        return validation_error_response(vec!["feature_key is required".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    let user = match require_admin(user.as_ref()) {
        Ok(user) => user.clone(),
        Err(response) => return response,
    };
    let key = raw_feature_key.trim();
    if key.is_empty() {
        return error(StatusCode::BAD_REQUEST, "feature_key is required");
    }
    if owner_id <= 0 {
        return error(StatusCode::BAD_REQUEST, "owner_id is required");
    }
    if let Err(response) = require_target_scope(&service, &user, owner_id).await {
        return response;
    }
    if service.delete_target(key, owner_id).await.is_err() {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete feature target",
        );
    }
    json_response(
        StatusCode::OK,
        &feature::DeleteTargetResponse {
            message: "Feature target deleted".into(),
        },
    )
}

async fn list_rules(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let feature_key = first_query_value(raw_query.as_deref(), "feature_key").unwrap_or_default();
    if feature_key.is_empty() {
        return validation_error_response(vec!["feature_key is required".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_admin(user.as_ref()) {
        return response;
    }
    let key = feature_key.trim();
    if key.is_empty() {
        return error(StatusCode::BAD_REQUEST, "feature_key is required");
    }
    let rules = match service.list_rules(key).await {
        Ok(rules) => rules,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list feature rules",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &feature::ListRulesResponse {
            rules: rules.into_iter().map(rule_payload).collect(),
        },
    )
}

async fn create_rule(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: feature::CreateRuleRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.feature_key.is_empty() {
        return validation_error_response(vec!["feature_key is required".into()]);
    }
    let user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_admin(user.as_ref()) {
        return response;
    }
    let key = req.feature_key.trim();
    if key.is_empty() {
        return error(StatusCode::BAD_REQUEST, "feature_key is required");
    }
    let rule_id = match service
        .create_rule(Rule {
            id: 0,
            feature_key: key.to_string(),
            priority: req.priority,
            description: req.description.clone(),
            variant: req.variant.clone(),
            rollout_percentage: req.rollout_percentage,
            enabled: req.enabled,
            conditions: to_conditions(&req.conditions),
        })
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create feature rule",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &feature::CreateRuleResponse {
            rule_id,
            message: "Feature rule created".into(),
        },
    )
}

async fn update_rule(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: feature::UpdateRuleRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_admin(user.as_ref()) {
        return response;
    }
    if req.id == 0 {
        return error(StatusCode::BAD_REQUEST, "rule id is required");
    }
    if service
        .update_rule(Rule {
            id: req.id,
            feature_key: String::new(),
            priority: req.priority,
            description: req.description.clone(),
            variant: req.variant.clone(),
            rollout_percentage: req.rollout_percentage,
            enabled: req.enabled,
            conditions: to_conditions(&req.conditions),
        })
        .await
        .is_err()
    {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update feature rule",
        );
    }
    json_response(
        StatusCode::OK,
        &feature::UpdateRuleResponse {
            message: "Feature rule updated".into(),
        },
    )
}

async fn delete_rule(
    State(service): State<Arc<FeatureService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_admin(user.as_ref()) {
        return response;
    }
    if id == 0 {
        return error(StatusCode::BAD_REQUEST, "rule id is required");
    }
    if service.delete_rule(id).await.is_err() {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete feature rule",
        );
    }
    json_response(
        StatusCode::OK,
        &feature::DeleteRuleResponse {
            message: "Feature rule deleted".into(),
        },
    )
}
