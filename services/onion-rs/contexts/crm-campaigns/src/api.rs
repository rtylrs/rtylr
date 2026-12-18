use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use chrono::{NaiveDate, NaiveDateTime, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_CRM;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use serde::Serialize;
use voxie_contracts::contracts::crm::campaign::v1::types::{
    Campaign, CampaignStats, CreateCampaignRequest, CreateCampaignResponse,
    GetCampaignDetailRequest, GetCampaignDetailResponse, GetCampaignStatsRequest,
    GetCampaignStatsResponse, ListCampaignsRequest, ListCampaignsResponse, UpdateCampaignBody,
    UpdateCampaignRequest, UpdateCampaignResponse, UpdateCampaignStatusBody,
    UpdateCampaignStatusRequest, UpdateCampaignStatusResponse,
};

use crate::application::CampaignsService;
use crate::domain::{
    self, Campaign as DomainCampaign, CampaignError, CampaignInput, CampaignUpdateInput,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const DEFAULT_LIST_LIMIT: i64 = 20;
const MAX_LIST_LIMIT: i64 = 100;
mod delivery;
mod legacy;
pub fn public_router(s: Arc<CampaignsService>) -> Router {
    Router::new()
        .route(
            "/crm/public/unsubscribe",
            get(delivery::confirm).post(delivery::unsubscribe),
        )
        .with_state(s)
}

pub fn router(service: Arc<CampaignsService>) -> Router {
    Router::new()
        .route("/crm/campaigns/audience", get(delivery::audience))
        .route(
            "/crm/campaigns/{id}/send",
            axum::routing::post(delivery::send),
        )
        .route("/crm/campaigns", get(legacy::list).post(legacy::create))
        .route(
            "/crm/campaigns/{id}",
            get(legacy::read).put(legacy::update).delete(legacy::remove),
        )
        .route(
            "/crm/campaigns/{id}/status",
            axum::routing::put(legacy::status),
        )
        .route("/crm/campaigns/detail", get(legacy::detail::<true>))
        .route("/crm/campaigns/stats", get(legacy::detail::<false>))
        .route(
            "/crm/campaign/v1/campaigns",
            get(list_campaigns).post(create_campaign),
        )
        .route("/crm/campaign/v1/campaigns/stats", get(get_campaign_stats))
        .route(
            "/crm/campaign/v1/campaigns/{id}",
            get(get_campaign_detail).put(update_campaign),
        )
        .route(
            "/crm/campaign/v1/campaigns/{id}/status",
            axum::routing::put(update_campaign_status),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn zero_naive() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .unwrap_or_default()
}

fn format_campaign_time(value: Option<NaiveDateTime>) -> String {
    match value {
        Some(time) if time != zero_naive() => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        _ => String::new(),
    }
}

fn parse_campaign_time(value: &str) -> Result<Option<NaiveDateTime>, Response> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    match chrono::DateTime::parse_from_rfc3339(value) {
        Ok(parsed) => Ok(Some(parsed.with_timezone(&Utc).naive_utc())),
        Err(_) => Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid scheduled_at format",
        )),
    }
}

fn campaign_error_response(error: CampaignError, fallback: &str) -> Response {
    match error {
        CampaignError::NotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Campaign not found")
        }
        CampaignError::InvalidStatus
        | CampaignError::EmptyName
        | CampaignError::EmptyType
        | CampaignError::InvalidId
        | CampaignError::InvalidOwner => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid campaign")
        }
        CampaignError::Other(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, fallback)
        }
    }
}

#[derive(Serialize)]
struct JsonCampaign {
    id: String,
    owner_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    channel: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    segment_id: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    subject: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    scheduled_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sent_at: Option<String>,
    audience_count: String,
    sent_count: String,
    delivered_count: String,
    opened_count: String,
    clicked_count: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

fn go_campaign(campaign: &Campaign) -> JsonCampaign {
    JsonCampaign {
        id: campaign.id.to_string(),
        owner_id: campaign.owner_id.to_string(),
        name: campaign.name.clone(),
        description: campaign.description.clone(),
        channel: campaign.channel.clone(),
        status: campaign.status.clone(),
        segment_id: campaign.segment_id.map(|value| value.to_string()),
        subject: campaign.subject.clone(),
        content: campaign.content.clone(),
        scheduled_at: campaign.scheduled_at.clone(),
        sent_at: campaign.sent_at.clone(),
        audience_count: campaign.audience_count.to_string(),
        sent_count: campaign.sent_count.to_string(),
        delivered_count: campaign.delivered_count.to_string(),
        opened_count: campaign.opened_count.to_string(),
        clicked_count: campaign.clicked_count.to_string(),
        created_at: campaign.created_at.clone(),
        updated_at: campaign.updated_at.clone(),
    }
}

#[derive(Serialize)]
struct JsonListCampaignsResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    campaigns: Vec<JsonCampaign>,
    total: String,
    limit: String,
    offset: String,
}

#[derive(Serialize)]
struct JsonGetCampaignDetailResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    campaign: Option<JsonCampaign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stats: Option<Box<CampaignStats>>,
}

#[derive(Serialize)]
struct JsonGetCampaignStatsResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    stats: Option<Box<CampaignStats>>,
}

fn campaign_payload(campaign: DomainCampaign) -> Campaign {
    Campaign {
        id: campaign.id,
        owner_id: campaign.owner_id,
        name: campaign.name,
        description: campaign.description,
        channel: campaign.campaign_type,
        status: campaign.status,
        segment_id: campaign.audience_segment_id,
        subject: campaign.subject,
        content: campaign.body,
        scheduled_at: campaign
            .scheduled_at
            .map(|time| format_campaign_time(Some(time))),
        sent_at: campaign
            .sent_at
            .map(|time| format_campaign_time(Some(time))),
        audience_count: campaign.audience_count,
        sent_count: campaign.sent_count,
        delivered_count: campaign.delivered_count,
        opened_count: campaign.open_count,
        clicked_count: campaign.clicked_count,
        created_at: format_campaign_time(campaign.created_at),
        updated_at: format_campaign_time(campaign.updated_at),
    }
}

fn campaign_stats_payload(campaign: &DomainCampaign) -> CampaignStats {
    CampaignStats {
        campaign_id: campaign.id,
        audience_count: campaign.audience_count,
        sent_count: campaign.sent_count,
        delivered_count: campaign.delivered_count,
        opened_count: campaign.open_count,
        clicked_count: campaign.clicked_count,
        bounced_count: 0,
        failed_count: 0,
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_empty_json(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => true,
        Some(start) => &bytes[start..] == b"null",
    }
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn decode_optional_body<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<Option<Box<T>>, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    if trimmed.is_none() {
        return Ok(None);
    }
    serde_json::from_slice::<Option<Box<T>>>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_path_i64(raw: &str, field: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid path parameter {field}: must be an integer"),
        )
    })
}

fn parse_optional_query_i64(raw_query: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(None),
        Some(value) => value.parse::<i64>().map(Some).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be an integer"),
            )
        }),
    }
}

fn require_campaign_permission(auth_user: &AuthUser, permission: &str) -> Result<(), Response> {
    if auth_user.user_id <= 0 || !auth_user.has_app_permission(APP_CRM, permission) {
        return Err(permission_denied());
    }
    Ok(())
}

async fn resolve_identity(
    service: &CampaignsService,
    auth_user: &AuthUser,
) -> Result<(i64, i64), Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    let business_id = service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())?;
    Ok((business_id, auth_user.user_id))
}

async fn list_campaigns_by_status_page(
    service: &CampaignsService,
    business_id: i64,
    status: &str,
    offset: i32,
    limit: i32,
) -> Result<(Vec<DomainCampaign>, i64), CampaignError> {
    const SCAN_LIMIT: i32 = 100;
    let mut filtered = Vec::new();
    let mut scan_offset: i32 = 0;
    loop {
        let page = service
            .list_paginated(business_id, SCAN_LIMIT, scan_offset)
            .await?;
        for campaign in &page.campaigns {
            if campaign.status == status {
                filtered.push(campaign.clone());
            }
        }
        let consumed = i64::from(scan_offset) + page.campaigns.len() as i64;
        if page.campaigns.is_empty()
            || (page.total > 0 && consumed >= page.total)
            || page.campaigns.len() < SCAN_LIMIT as usize
        {
            break;
        }
        if scan_offset > i32::MAX - SCAN_LIMIT {
            break;
        }
        scan_offset += SCAN_LIMIT;
    }
    let total = filtered.len() as i64;
    let start = i64::from(offset).min(total);
    let end = (start + i64::from(limit)).min(total);
    let items = filtered[start as usize..end as usize].to_vec();
    Ok((items, total))
}

async fn list_campaigns(
    State(service): State<Arc<CampaignsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let raw_status = first_query_value(raw_query.as_deref(), "status").unwrap_or_default();
    let raw_limit = match parse_optional_query_i64(raw_query.as_deref(), "limit") {
        Ok(value) => value.unwrap_or(0),
        Err(response) => return response,
    };
    let raw_offset = match parse_optional_query_i64(raw_query.as_deref(), "offset") {
        Ok(value) => value.unwrap_or(0),
        Err(response) => return response,
    };
    let _req = ListCampaignsRequest {
        status: raw_status.clone(),
        limit: raw_limit,
        offset: raw_offset,
    };

    if let Err(response) = require_campaign_permission(&auth_user, "crm:campaigns:view") {
        return response;
    }
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };

    let status = raw_status.trim().to_string();
    let mut limit = raw_limit;
    let mut offset = raw_offset;
    if limit <= 0 {
        limit = DEFAULT_LIST_LIMIT;
    }
    if limit > MAX_LIST_LIMIT {
        limit = MAX_LIST_LIMIT;
    }
    if offset < 0 {
        offset = 0;
    }
    if offset > i64::from(i32::MAX) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "page offset is too large");
    }

    if !status.is_empty() {
        let (items, total) = match list_campaigns_by_status_page(
            &service,
            business_id,
            &status,
            offset as i32,
            limit as i32,
        )
        .await
        {
            Ok(result) => result,
            Err(error) => return campaign_error_response(error, "Failed to list campaigns"),
        };
        let response = ListCampaignsResponse {
            campaigns: items.into_iter().map(campaign_payload).collect(),
            total,
            limit,
            offset,
        };
        let payload = JsonListCampaignsResponse {
            campaigns: response.campaigns.iter().map(go_campaign).collect(),
            total: response.total.to_string(),
            limit: response.limit.to_string(),
            offset: response.offset.to_string(),
        };
        return json_response(StatusCode::OK, &payload);
    }

    let page = match service
        .list_paginated(business_id, limit as i32, offset as i32)
        .await
    {
        Ok(page) => page,
        Err(error) => return campaign_error_response(error, "Failed to list campaigns"),
    };
    let response = ListCampaignsResponse {
        campaigns: page.campaigns.into_iter().map(campaign_payload).collect(),
        total: page.total,
        limit: i64::from(page.limit),
        offset: i64::from(page.offset),
    };
    let payload = JsonListCampaignsResponse {
        campaigns: response.campaigns.iter().map(go_campaign).collect(),
        total: response.total.to_string(),
        limit: response.limit.to_string(),
        offset: response.offset.to_string(),
    };
    json_response(StatusCode::OK, &payload)
}

async fn create_campaign(
    State(service): State<Arc<CampaignsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateCampaignRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.channel.is_empty() {
        violations.push("channel is required".to_string());
    }
    if req.content.is_empty() {
        violations.push("content is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_campaign_permission(&auth_user, "crm:campaigns:create") {
        return response;
    }
    if req.name.trim().is_empty() || req.channel.trim().is_empty() || req.content.trim().is_empty()
    {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "name, channel, and content are required",
        );
    }
    let (business_id, owner_id) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    let scheduled_at = match parse_campaign_time(req.scheduled_at.as_deref().unwrap_or("")) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match service
        .create(&CampaignInput {
            owner_id,
            business_id,
            name: req.name,
            description: req.description,
            campaign_type: req.channel,
            audience_segment_id: req.segment_id,
            subject: req.subject,
            body: req.content,
            scheduled_at,
        })
        .await
    {
        Ok(id) => id,
        Err(error) => return campaign_error_response(error, "Failed to create campaign"),
    };
    json_response(
        StatusCode::OK,
        &CreateCampaignResponse {
            campaign_id: id,
            message: "Campaign created successfully".to_string(),
        },
    )
}

async fn get_campaign_detail(
    State(service): State<Arc<CampaignsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = GetCampaignDetailRequest { id };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if let Err(response) = require_campaign_permission(&auth_user, "crm:campaigns:view") {
        return response;
    }
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    let campaign = match service.get_by_id(business_id, req.id).await {
        Ok(campaign) => campaign,
        Err(error) => return campaign_error_response(error, "Failed to get campaign"),
    };
    let stats = campaign_stats_payload(&campaign);
    let response = GetCampaignDetailResponse {
        campaign: Some(Box::new(campaign_payload(campaign))),
        stats: Some(Box::new(stats)),
    };
    let payload = JsonGetCampaignDetailResponse {
        campaign: response.campaign.as_deref().map(go_campaign),
        stats: response.stats,
    };
    json_response(StatusCode::OK, &payload)
}

async fn get_campaign_stats(
    State(service): State<Arc<CampaignsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let campaign_id = match parse_optional_query_i64(raw_query.as_deref(), "campaign_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = GetCampaignStatsRequest { campaign_id };
    let mut violations = Vec::new();
    match req.campaign_id {
        None => violations.push("campaign_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("campaign_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_campaign_permission(&auth_user, "crm:campaigns:view") {
        return response;
    }
    let campaign_id_value = req.campaign_id.unwrap_or(0);
    if campaign_id_value <= 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "campaign_id must be greater than 0",
        );
    }
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    let campaign = match service.get_by_id(business_id, campaign_id_value).await {
        Ok(campaign) => campaign,
        Err(error) => return campaign_error_response(error, "Failed to get campaign stats"),
    };
    let stats = campaign_stats_payload(&campaign);
    let response = GetCampaignStatsResponse {
        stats: Some(Box::new(stats)),
    };
    let payload = JsonGetCampaignStatsResponse {
        stats: response.stats,
    };
    json_response(StatusCode::OK, &payload)
}

async fn update_campaign(
    State(service): State<Arc<CampaignsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body = match decode_optional_body::<UpdateCampaignBody>(&bytes) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateCampaignRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.name.is_empty() {
            body_violations.push("name is required");
        }
        if body.channel.is_empty() {
            body_violations.push("channel is required");
        }
        if body.content.is_empty() {
            body_violations.push("content is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_campaign_permission(&auth_user, "crm:campaigns:create") {
        return response;
    }
    let Some(body) = req.body else {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "name, channel, and content are required",
        );
    };
    if req.id <= 0
        || body.name.trim().is_empty()
        || body.channel.trim().is_empty()
        || body.content.trim().is_empty()
    {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "name, channel, and content are required",
        );
    }
    let (business_id, owner_id) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    let scheduled_at = match parse_campaign_time(body.scheduled_at.as_deref().unwrap_or("")) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(error) = service
        .update(&CampaignUpdateInput {
            id: req.id,
            owner_id,
            business_id,
            name: body.name,
            description: body.description,
            campaign_type: body.channel,
            audience_segment_id: body.segment_id,
            subject: body.subject,
            body: body.content,
            scheduled_at,
        })
        .await
    {
        return campaign_error_response(error, "Failed to update campaign");
    }
    json_response(
        StatusCode::OK,
        &UpdateCampaignResponse {
            message: "Campaign updated successfully".to_string(),
        },
    )
}

async fn update_campaign_status(
    State(service): State<Arc<CampaignsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body = match decode_optional_body::<UpdateCampaignStatusBody>(&bytes) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateCampaignStatusRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        if body.status.is_empty() {
            violations.push("body: status is required".to_string());
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if req.id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "status is required");
    }
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "status is required");
    };
    let status = body.status.trim().to_string();
    if status.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "status is required");
    }
    let permission = if status == domain::STATUS_ACTIVE || status == domain::STATUS_SENT {
        "crm:campaigns:send"
    } else {
        "crm:campaigns:create"
    };
    if let Err(response) = require_campaign_permission(&auth_user, permission) {
        return response;
    }
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    match service.update_status(business_id, req.id, &status).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateCampaignStatusResponse {
                message: "Campaign status updated successfully".to_string(),
            },
        ),
        Err(error) => return campaign_error_response(error, "Failed to update campaign status"),
    }
}
