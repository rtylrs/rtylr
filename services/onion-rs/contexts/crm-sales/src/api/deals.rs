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
