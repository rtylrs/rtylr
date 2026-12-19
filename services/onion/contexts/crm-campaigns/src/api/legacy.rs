use super::*;
use onion_platform::http::{contract_body, parse_query_i32};
#[derive(Serialize)]
struct Payload {
    id: i64,
    owner_id: i64,
    name: String,
    r#type: String,
    status: String,
    audience_segment_id: Option<i64>,
    subject: String,
    body: String,
    sent_count: i64,
    open_count: i64,
    scheduled_at: Option<String>,
    sent_at: Option<String>,
    created_at: String,
    updated_at: String,
}
fn payload(c: DomainCampaign) -> Payload {
    let stamp = |t: NaiveDateTime| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    Payload {
        id: c.id,
        owner_id: c.owner_id,
        name: c.name,
        r#type: c.campaign_type,
        status: c.status,
        audience_segment_id: c.audience_segment_id,
        subject: c.subject,
        body: c.body,
        sent_count: c.sent_count,
        open_count: c.open_count,
        scheduled_at: c.scheduled_at.map(stamp),
        sent_at: c.sent_at.map(stamp),
        created_at: stamp(c.created_at.unwrap_or_else(zero_naive)),
        updated_at: stamp(c.updated_at.unwrap_or_else(zero_naive)),
    }
}
fn bad(message: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, message)
}
fn id(raw: &str) -> Result<i64, Response> {
    raw.parse().map_err(|_| bad("Invalid campaign ID"))
}
fn failure(e: CampaignError, message: &str) -> Response {
    match e {
        CampaignError::NotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Campaign not found")
        }
        CampaignError::InvalidStatus => bad("Invalid campaign status"),
        _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}
async fn caller(s: &CampaignsService, u: &AuthUser, p: &str) -> Result<(i64, i64), Response> {
    require_campaign_permission(u, p)?;
    resolve_identity(s, u).await
}
pub async fn list(
    State(s): State<Arc<CampaignsService>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    #[derive(Serialize)]
    struct Page {
        campaigns: Vec<Payload>,
        total: i64,
        limit: i32,
        offset: i32,
    }
    let limit = parse_query_i32(raw.as_deref(), "limit")?;
    let offset = parse_query_i32(raw.as_deref(), "offset")?.max(0);
    let (b, _) = caller(&s, &u, "crm:campaigns:view").await?;
    let result = s
        .list_paginated(
            b,
            if (1..=100).contains(&limit) {
                limit
            } else {
                100
            },
            offset,
        )
        .await
        .map_err(|e| failure(e, "Failed to list campaigns"))?;
    Ok(json_response(
        StatusCode::OK,
        &Page {
            campaigns: result.campaigns.into_iter().map(payload).collect(),
            total: result.total,
            limit: result.limit,
            offset: result.offset,
        },
    ))
}
pub async fn read(
    State(s): State<Arc<CampaignsService>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    #[derive(Serialize)]
    struct Item {
        campaign: Payload,
    }
    let (b, _) = caller(&s, &u, "crm:campaigns:view").await?;
    let item = s
        .get_by_id(b, id(&raw)?)
        .await
        .map_err(|e| failure(e, "Failed to get campaign"))?;
    Ok(json_response(
        StatusCode::OK,
        &Item {
            campaign: payload(item),
        },
    ))
}
pub async fn detail<const FULL: bool>(
    State(s): State<Arc<CampaignsService>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    #[derive(Serialize)]
    struct Detail {
        #[serde(skip_serializing_if = "Option::is_none")]
        campaign: Option<Campaign>,
        stats: CampaignStats,
    }
    let id = i64::from(parse_query_i32(
        raw.as_deref(),
        if FULL { "id" } else { "campaign_id" },
    )?);
    if id == 0 {
        return Err(bad("Campaign ID is required"));
    }
    let (b, _) = caller(&s, &u, "crm:campaigns:view").await?;
    let item = s.get_by_id(b, id).await.map_err(|e| {
        failure(
            e,
            if FULL {
                "Failed to get campaign detail"
            } else {
                "Failed to get campaign stats"
            },
        )
    })?;
    let mut stats = campaign_stats_payload(&item);
    (stats.bounced_count, stats.failed_count) = s.failures(b, id).await;
    Ok(json_response(
        StatusCode::OK,
        &Detail {
            campaign: FULL.then(|| campaign_payload(item)),
            stats,
        },
    ))
}
#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Fields {
    name: String,
    r#type: String,
    audience_segment_id: Option<i64>,
    subject: String,
    body: String,
    scheduled_at: Option<String>,
}
async fn fields(request: Request) -> Result<Fields, Response> {
    let f: Fields = contract_body(request).await?;
    if f.name.is_empty() {
        return Err(bad("Name is required"));
    }
    if f.r#type.is_empty() {
        return Err(bad("Type is required"));
    }
    Ok(f)
}
fn scheduled(value: Option<String>) -> Result<Option<NaiveDateTime>, Response> {
    value
        .map(|v| {
            NaiveDateTime::parse_from_str(&v, "%Y-%m-%dT%H:%M:%S%.fZ")
                .map_err(|_| bad("Invalid scheduled_at format"))
        })
        .transpose()
}
pub async fn create(
    State(s): State<Arc<CampaignsService>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    #[derive(Serialize)]
    struct Created {
        campaign_id: i64,
        message: &'static str,
    }
    let f = fields(request).await?;
    let (business_id, owner_id) = caller(&s, &u, "crm:campaigns:create").await?;
    let campaign_id = s
        .create(&CampaignInput {
            owner_id,
            business_id,
            name: f.name,
            campaign_type: f.r#type,
            description: String::new(),
            audience_segment_id: f.audience_segment_id,
            subject: f.subject,
            body: f.body,
            scheduled_at: scheduled(f.scheduled_at)?,
        })
        .await
        .map_err(|e| failure(e, "Failed to create campaign"))?;
    Ok(json_response(
        StatusCode::OK,
        &Created {
            campaign_id,
            message: "Campaign created successfully",
        },
    ))
}
pub async fn update(
    State(s): State<Arc<CampaignsService>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let f = fields(request).await?;
    let (business_id, owner_id) = caller(&s, &u, "crm:campaigns:create").await?;
    s.update(&CampaignUpdateInput {
        id: id(&raw)?,
        owner_id,
        business_id,
        name: f.name,
        campaign_type: f.r#type,
        description: String::new(),
        audience_segment_id: f.audience_segment_id,
        subject: f.subject,
        body: f.body,
        scheduled_at: scheduled(f.scheduled_at)?,
    })
    .await
    .map_err(|e| failure(e, "Failed to update campaign"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateCampaignResponse {
            message: "Campaign updated successfully".into(),
        },
    ))
}
pub async fn status(
    State(s): State<Arc<CampaignsService>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let f: UpdateCampaignStatusBody = contract_body(request).await?;
    if f.status.is_empty() {
        return Err(bad("Status is required"));
    }
    let id = id(&raw)?;
    let status = f.status.trim();
    domain::validate_campaign_status(status).map_err(|_| bad("Invalid campaign status"))?;
    let (b, _) = caller(
        &s,
        &u,
        if matches!(status, "active" | "sent") {
            "crm:campaigns:send"
        } else {
            "crm:campaigns:create"
        },
    )
    .await?;
    s.update_status(b, id, status)
        .await
        .map_err(|e| failure(e, "Failed to update campaign status"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateCampaignStatusResponse {
            message: "Campaign status updated successfully".into(),
        },
    ))
}
pub async fn remove(
    State(s): State<Arc<CampaignsService>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let (b, _) = caller(&s, &u, "crm:campaigns:create").await?;
    s.delete(b, id(&raw)?)
        .await
        .map_err(|e| failure(e, "Failed to delete campaign"))?;
    Ok(json_response(
        StatusCode::OK,
        &serde_json::json!({"message":"Campaign deleted successfully"}),
    ))
}
