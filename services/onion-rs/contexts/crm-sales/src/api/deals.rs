use super::{caller, fail, Sales};
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::Response,
    Extension,
};
use onion_platform::{
    auth::AuthUser,
    http::{contract_body, json_response},
};
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::{
    CreateDealRequest, DealFields, DealResponse, DeleteDealResponse,
};

use super::path;
pub async fn convert(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: voxie_contracts::contracts::crm::sales::v1::types::ConvertLeadBody =
        contract_body(req).await?;
    let id = path(&raw)?;
    let b = caller(&s, &u, "crm:customers:edit").await?;
    let reply = s
        .convert(b, u.user_id, id, body)
        .await
        .map_err(|e| fail(e, "convert lead"))?;
    Ok(json_response(StatusCode::OK, &reply))
}
use super::work::optional;
use crate::domain::deals::Board;
use axum::extract::RawQuery;
use onion_platform::http::{first_query_value, parse_query_i32};
use voxie_contracts::contracts::crm::sales::v1::types::{ListDealsRequest, ListStageDealsResponse};

fn query(q: Option<&str>, stage: Option<i64>) -> Result<ListDealsRequest, Response> {
    let field = |key: &str| first_query_value(q, key).unwrap_or_default();
    let mut f = ListDealsRequest::default();
    if let Some(id) = stage {
        f.stage_id = Some(id);
        f.sort = "stage".into();
    } else {
        f.pipeline_id = optional(q, "pipeline_id")?.filter(|v| *v > 0);
        f.stage_id = optional(q, "stage_id")?.filter(|v| *v > 0);
        f.statuses = field("statuses");
        f.sort = field("sort");
    }
    f.assigned_to = optional(q, "assigned_to")?;
    f.search = field("search");
    f.cursor = field("cursor");
    let limit = parse_query_i32(q, "limit")?;
    f.limit = if limit <= 0 { 50 } else { limit.min(200) };
    Ok(f)
}
pub async fn list(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let mut f = query(raw.as_deref(), None)?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    if f.sort.is_empty() {
        f.sort = "newest".into()
    }
    if !matches!(f.sort.as_str(), "newest" | "close_date" | "value") {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "unknown sort",
        ));
    }
    let reply = s
        .repo
        .deals(b, f)
        .await
        .map_err(|e| fail(e, "list deals"))?;
    Ok(json_response(StatusCode::OK, &reply))
}
pub async fn column(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("stage_id", &raw)?;
    let f = query(q.as_deref(), Some(id))?;
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    let page = s
        .repo
        .deals(b, f)
        .await
        .map_err(|e| fail(e, "list stage deals"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListStageDealsResponse {
            deals: page.deals,
            next_cursor: page.next_cursor,
        },
    ))
}
fn selection(q: Option<&str>) -> Result<Board, Response> {
    Ok(Board {
        pipeline: optional(q, "pipeline_id")?.filter(|v| *v > 0),
        assigned: optional(q, "assigned_to")?,
    })
}
pub async fn board(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let f = selection(q.as_deref())?;
    let search = first_query_value(q.as_deref(), "search").unwrap_or_default();
    let b = caller(&s, &u, "crm:customers:view").await?;
    let reply = s
        .repo
        .board(b, f, search)
        .await
        .map_err(|e| fail(e, "load deal board"))?;
    Ok(json_response(StatusCode::OK, &reply))
}
pub async fn stats(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let f = selection(q)?;
    let offset = parse_query_i32(q, "utc_offset_minutes")?;
    let day =
        crate::domain::search::day(&first_query_value(q, "today").unwrap_or_default(), offset);
    let b = caller(&s, &u, "crm:customers:view").await?;
    let reply = s
        .repo
        .deal_stats(b, f, day)
        .await
        .map_err(|e| fail(e, "load deal stats"))?;
    Ok(json_response(StatusCode::OK, &reply))
}
use crate::domain::deals::Transition;
use onion_platform::http::{onekit_error_response, ContractChecks};
use voxie_contracts::contracts::crm::sales::v1::types::{
    LoseDealBody, MoveDealBody, ReopenDealBody, WinDealBody, WinDealResponse,
};
async fn apply(s: &Sales, u: &AuthUser, id: i64, change: Transition) -> Result<Response, Response> {
    let b = caller(s, u, "crm:customers:edit").await?;
    let op = match &change {
        Transition::Move(_) => "move deal",
        Transition::Win(_) => "win deal",
        Transition::Lose(_) => "lose deal",
        Transition::Reopen(_) => "reopen deal",
    };
    let win = matches!(&change, Transition::Win(_));
    let moved = s
        .transition(b, u.user_id, id, change)
        .await
        .map_err(|e| fail(e, op))?;
    let deal = Some(Box::new(moved.deal));
    if win {
        return Ok(json_response(
            StatusCode::OK,
            &WinDealResponse {
                deal,
                contract: moved.contract.map(Box::new),
            },
        ));
    }
    Ok(json_response(StatusCode::OK, &DealResponse { deal }))
}
pub async fn win(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: WinDealBody = contract_body(req).await?;
    apply(&s, &u, path(&raw)?, Transition::Win(body.contract)).await
}
pub async fn reopen(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: ReopenDealBody = contract_body(req).await?;
    apply(
        &s,
        &u,
        path(&raw)?,
        Transition::Reopen(body.stage_id.filter(|v| *v > 0)),
    )
    .await
}
pub async fn lose(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<LoseDealBody> = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if let Some(body) = &body {
        checks.required("body: reason", &body.reason)
    }
    checks.finish()?;
    apply(
        &s,
        &u,
        id,
        Transition::Lose(body.unwrap_or_default().reason.chars().take(255).collect()),
    )
    .await
}
pub async fn move_stage(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<MoveDealBody> = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if let Some(body) = &body {
        checks.required_positive("body: stage_id", Some(body.stage_id))
    }
    checks.finish()?;
    let Some(body) = body else {
        caller(&s, &u, "crm:customers:edit").await?;
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "stage_id is required",
        ));
    };
    apply(&s, &u, id, Transition::Move(body.stage_id)).await
}
pub async fn detail(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    let reply = s.repo.deal(b, id).await.map_err(|e| fail(e, "get deal"))?;
    Ok(json_response(StatusCode::OK, &reply))
}
pub async fn create(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let body: CreateDealRequest = contract_body(req).await?;
    let b = caller(&s, &u, "crm:customers:create").await?;
    let deal = s
        .save_deal(b, u.user_id, None, *body.deal.unwrap_or_default())
        .await
        .map_err(|e| fail(e, "create deal"))?;
    Ok(json_response(
        StatusCode::OK,
        &DealResponse {
            deal: Some(Box::new(deal)),
        },
    ))
}
pub async fn edit(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: DealFields = contract_body(req).await?;
    let id = path(&raw)?;
    let b = caller(&s, &u, "crm:customers:edit").await?;
    let deal = s
        .save_deal(b, u.user_id, Some(id), body)
        .await
        .map_err(|e| fail(e, "update deal"))?;
    Ok(json_response(
        StatusCode::OK,
        &DealResponse {
            deal: Some(Box::new(deal)),
        },
    ))
}
pub async fn delete(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let b = caller(&s, &u, "crm:customers:delete").await?;
    s.delete_deal(b, id)
        .await
        .map_err(|e| fail(e, "delete deal"))?;
    Ok(json_response(
        StatusCode::OK,
        &DeleteDealResponse { deleted: true },
    ))
}
