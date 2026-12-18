use super::{caller, fail, Sales, SalesError};
use crate::domain::contracts::Terms;
use axum::{
    extract::{Path, RawQuery, Request, State},
    http::StatusCode,
    response::Response,
    Extension,
};
use onion_platform::{
    auth::AuthUser,
    http::{
        contract_body, first_query_value, json_response, onekit_error_response, parse_query_i32,
        ContractChecks,
    },
};
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::*;

pub async fn list(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let signed = first_query_value(q, "signed")
        .map(|s| {
            s.parse::<bool>().map_err(|_| {
                onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    "invalid query parameter signed: must be true or false",
                )
            })
        })
        .transpose()?;
    let limit = parse_query_i32(q, "limit")?;
    let offset = parse_query_i32(q, "offset")?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    let result = s
        .repo
        .contracts(
            b,
            signed,
            if limit <= 0 { 20 } else { limit.min(100) },
            offset.max(0),
        )
        .await
        .map_err(|e| fail(e, "list contracts"))?;
    Ok(json_response(StatusCode::OK, &result))
}
fn path(raw: &str) -> Result<i64, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    Ok(id)
}
pub async fn get(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    let contract = s
        .repo
        .contract(b, id)
        .await
        .map_err(|e| fail(e, "get contract"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetContractResponse {
            contract: Some(Box::new(contract)),
        },
    ))
}
pub async fn create(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateContractRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    if f.deal_id.is_some() {
        checks.required_positive("deal_id", f.deal_id)
    }
    if f.customer_id.is_some() {
        checks.required_positive("customer_id", f.customer_id)
    }
    checks.required("plan", &f.plan);
    checks.required_nonnegative("seats", Some(f64::from(f.seats)));
    checks.required("value", &f.value);
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:create").await?;
    let terms = Terms::parse(f).map_err(|e| fail(e, "create contract"))?;
    let contract = s
        .save_contract(b, u.user_id, None, terms)
        .await
        .map_err(|e| fail(e, "create contract"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreateContractResponse {
            contract: Some(Box::new(contract)),
        },
    ))
}
pub async fn edit(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<UpdateContractBody> = contract_body(req).await?;
    let id = path(&raw)?;
    let b = caller(&s, &u, "crm:customers:edit").await?;
    let f = body.ok_or_else(|| {
        fail(
            SalesError::Invalid("contract terms are required".into()),
            "update contract",
        )
    })?;
    let terms = Terms::parse(CreateContractRequest {
        plan: f.plan,
        seats: f.seats,
        value: f.value,
        billing: f.billing,
        start_date: f.start_date,
        end_date: f.end_date,
        signed_at: f.signed_at,
        signed_by_name: f.signed_by_name,
        notes: f.notes,
        ..Default::default()
    })
    .map_err(|e| fail(e, "update contract"))?;
    let contract = s
        .save_contract(b, u.user_id, Some(id), terms)
        .await
        .map_err(|e| fail(e, "update contract"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateContractResponse {
            contract: Some(Box::new(contract)),
        },
    ))
}
