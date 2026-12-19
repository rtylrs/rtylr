use super::{caller, fail, Sales, SalesError};
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::Response,
    Extension,
};
use onion_platform::{
    auth::AuthUser,
    http::{contract_body, json_response, ContractChecks},
};
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::{
    CreatePipelineRequest, DeletePipelineResponse, ListPipelinesResponse, PipelineFields,
    PipelineResponse,
};

pub async fn list(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:customers:view").await?;
    let pipelines = s
        .repo
        .pipelines(b)
        .await
        .map_err(|e| fail(e, "list pipelines"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListPipelinesResponse { pipelines },
    ))
}
pub async fn create(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let body: CreatePipelineRequest = contract_body(req).await?;
    save(&s, &u, None, body.pipeline).await
}
pub async fn edit(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    save(&s, &u, Some(raw), contract_body(req).await?).await
}
async fn save(
    s: &Sales,
    u: &AuthUser,
    raw: Option<String>,
    body: Option<Box<PipelineFields>>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = raw.map(|v| checks.positive_path_id("id", &v)).transpose()?;
    if let Some(p) = &body {
        let mut errors = ContractChecks::default();
        errors.required("name", &p.name);
        errors.min_items("stages", p.stages.len(), 3);
        for stage in &p.stages {
            let mut fields = ContractChecks::default();
            fields.required("name", &stage.name);
            fields.required("kind", &stage.kind);
            errors.nested("stages", fields);
        }
        checks.nested(if id.is_some() { "body" } else { "pipeline" }, errors);
    }
    checks.finish()?;
    let b = caller(s, u, "crm:customers:edit").await?;
    let op = if id.is_some() {
        "update pipeline"
    } else {
        "create pipeline"
    };
    let p = body.ok_or_else(|| fail(SalesError::Invalid("pipeline is required".into()), op))?;
    let pipeline = s.save_pipeline(b, id, *p).await.map_err(|e| fail(e, op))?;
    Ok(json_response(
        StatusCode::OK,
        &PipelineResponse {
            pipeline: Some(Box::new(pipeline)),
        },
    ))
}
pub async fn delete(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:delete").await?;
    s.repo
        .delete_pipeline(b, id)
        .await
        .map_err(|e| fail(e, "delete pipeline"))?;
    Ok(json_response(
        StatusCode::OK,
        &DeletePipelineResponse { deleted: true },
    ))
}
