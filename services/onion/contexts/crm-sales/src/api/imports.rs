use super::{caller, fail, fields, path, Sales};
use crate::domain::Chunk;
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::Response,
    Extension,
};
use onion_platform::{
    auth::AuthUser,
    http::{contract_body, json_response, onekit_error_response, ContractChecks},
};
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::*;
pub async fn list(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:customers:view").await?;
    let imports = s
        .repo
        .imports(b)
        .await
        .map_err(|e| fail(e, "list lead imports"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListLeadImportsResponse { imports },
    ))
}
pub async fn start(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let body: StartLeadImportRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("total_rows", Some(i64::from(body.total_rows)));
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:create").await?;
    if body.total_rows > 200000 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "an import needs between 1 and 200,000 rows",
        ));
    }
    let batch = s
        .repo
        .start(
            b,
            u.user_id,
            body.file_name.chars().take(255).collect(),
            body.total_rows,
        )
        .await
        .map_err(|e| fail(e, "start lead import"))?;
    Ok(json_response(
        StatusCode::OK,
        &LeadImportResponse {
            import: Some(Box::new(batch)),
        },
    ))
}
pub async fn finish(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let b = caller(&s, &u, "crm:customers:create").await?;
    let batch = s
        .finish_import(b, id)
        .await
        .map_err(|e| fail(e, "finish lead import"))?;
    Ok(json_response(
        StatusCode::OK,
        &LeadImportResponse {
            import: Some(Box::new(batch)),
        },
    ))
}
pub async fn undo(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let b = caller(&s, &u, "crm:customers:delete").await?;
    let result = s
        .repo
        .undo(b, id)
        .await
        .map_err(|e| fail(e, "undo lead import"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn rows(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<ImportLeadRowsBody> = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if let Some(body) = &body {
        checks.nonempty_list("body: rows", body.rows.is_empty())
    }
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:create").await?;
    let invalid = |s: &str| onekit_error_response(StatusCode::BAD_REQUEST, s);
    let body = body.ok_or_else(|| invalid("rows are required"))?;
    let mut results = Vec::new();
    let mut rows = Vec::new();
    for row in body.rows {
        match fields(row.lead) {
            Ok(lead) => rows.push((row.row, lead)),
            Err(_) => results.push(ImportLeadRowResult {
                row: row.row,
                outcome: "failed".into(),
                error: "value must be a decimal amount".into(),
                lead_id: None,
            }),
        }
    }
    if !rows.is_empty() {
        if rows.len() > 500 {
            return Err(invalid("send between 1 and 500 rows at a time"));
        }
        let fill = match body.duplicates.as_str() {
            "" | "skip" => false,
            "fill" => true,
            _ => return Err(invalid("duplicates must be skip or fill")),
        };
        let chunk = Chunk {
            rows,
            fill,
            assigned: body.assigned_to.filter(|id| *id > 0),
            source: body.source,
        };
        results.extend(
            s.repo
                .chunk(b, u.user_id, id, chunk)
                .await
                .map_err(|e| fail(e, "import lead rows"))?,
        );
    }
    Ok(json_response(
        StatusCode::OK,
        &ImportLeadRowsResponse { results },
    ))
}
