use crate::{
    application::Automations,
    domain::{Automation, Definition},
};
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::Response,
    routing::{get, put},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::APP_CRM,
    http::{contract_body, json_response, onekit_error_response},
};
use std::sync::Arc;
pub fn router(s: Arc<Automations>) -> Router {
    Router::new()
        .route("/crm/automations", get(list).post(create))
        .route("/crm/automations/{id}", put(update).delete(remove))
        .with_state(s)
}
async fn caller(s: &Automations, u: &AuthUser) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_CRM, "crm:automations:manage") {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
fn id(raw: &str) -> Result<i64, Response> {
    raw.parse()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid automation ID"))
}
fn failed(message: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message)
}
async fn body(request: Request) -> Result<Definition, Response> {
    let mut f: Definition = contract_body(request).await?;
    f.normalize()
        .map_err(|e| onekit_error_response(StatusCode::BAD_REQUEST, &e))?;
    Ok(f)
}
async fn list(
    State(s): State<Arc<Automations>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    #[derive(serde::Serialize)]
    struct List {
        automations: Vec<Automation>,
    }
    let b = caller(&s, &u).await?;
    let automations = s
        .repo
        .list(b)
        .await
        .map_err(|_| failed("Failed to list automations"))?;
    Ok(json_response(StatusCode::OK, &List { automations }))
}
async fn create(
    State(s): State<Arc<Automations>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    #[derive(serde::Serialize)]
    struct Created {
        automation_id: i64,
        message: &'static str,
    }
    let f = body(request).await?;
    let b = caller(&s, &u).await?;
    let automation_id = s
        .repo
        .create(b, u.user_id, f)
        .await
        .map_err(|_| failed("Failed to create automation"))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &Created {
            automation_id,
            message: "Automation created successfully",
        },
    ))
}
async fn update(
    State(s): State<Arc<Automations>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let f = body(request).await?;
    let b = caller(&s, &u).await?;
    let changed = s
        .repo
        .update(b, id(&raw)?, f)
        .await
        .map_err(|_| failed("Failed to update automation"))?;
    finish(&s, b, changed, "Automation updated successfully").await
}
async fn remove(
    State(s): State<Arc<Automations>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let b = caller(&s, &u).await?;
    let changed = s
        .repo
        .delete(b, id(&raw)?)
        .await
        .map_err(|_| failed("Failed to delete automation"))?;
    finish(&s, b, changed, "Automation deleted successfully").await
}
async fn finish(
    s: &Automations,
    b: i64,
    changed: bool,
    message: &str,
) -> Result<Response, Response> {
    if !changed {
        return Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Automation not found",
        ));
    }
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &serde_json::json!({"message":message}),
    ))
}
