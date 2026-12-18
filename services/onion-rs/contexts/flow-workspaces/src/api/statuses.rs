use super::*;
use crate::{
    domain::{
        statuses::{template as normalize, Error},
        Caller,
    },
    status::*,
};
use onion_platform::http::validation_error_response;
fn error(e: Error, fallback: &str) -> Response {
    match e {
        Error::Denied => denied(),
        Error::Storage => failure(fallback),
        Error::Missing => onekit_error_response(StatusCode::NOT_FOUND, "Status not found"),
        Error::Duplicate => onekit_error_response(
            StatusCode::CONFLICT,
            "A status with that name already exists in this project",
        ),
        Error::Invalid(message) => onekit_error_response(StatusCode::BAD_REQUEST, message),
    }
}
async fn scope(s: &Workspaces, u: &AuthUser, permission: &str) -> Result<i64, Response> {
    if !u.has_app_permission(APP_FLOW, permission) || !u.has_any_app_scope(APP_FLOW) {
        return Err(denied());
    }
    business(s, u).await
}
pub async fn template(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = scope(&s, &u, "flow:projects:view").await?;
    let statuses = s
        .store
        .status_template(b)
        .await
        .map_err(|e| error(e, "Failed to load the status template"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetStatusTemplateResponse { statuses },
    ))
}
fn required(name: &str, bucket: &str) -> ContractChecks {
    let mut c = ContractChecks::default();
    c.required("name", name);
    c.required("bucket", bucket);
    c
}
pub async fn replace(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let raw: serde_json::Value = contract_body(req).await?;
    if (raw.is_null() || raw.is_object()) && raw["statuses"].is_null() {
        return Err(validation_error_response(vec![
            "statuses is required".into()
        ]));
    }
    let mut f: SaveStatusTemplateRequest = serde_json::from_value(raw)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))?;
    let mut c = ContractChecks::default();
    for i in &f.statuses {
        c.nested("statuses", required(&i.name, &i.bucket))
    }
    c.finish()?;
    let b = scope(&s, &u, "flow:team:manage").await?;
    let fail = |e| error(e, "Failed to save the status template");
    normalize(&mut f.statuses).map_err(fail)?;
    s.store
        .replace_template(b, &f.statuses)
        .await
        .map_err(fail)?;
    Ok(json_response(
        StatusCode::OK,
        &SaveStatusTemplateResponse {
            statuses: f.statuses,
        },
    ))
}
pub async fn list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let p = optional(q.as_deref(), "project_id")?;
    let mut c = ContractChecks::default();
    c.required_positive("project_id", p);
    c.finish()?;
    let caller = Caller::for_user(business(&s, &u).await?, &u);
    let statuses = s
        .store
        .statuses(caller, p.unwrap_or_default())
        .await
        .map_err(|e| error(e, "Failed to list statuses"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListStatusesResponse { statuses },
    ))
}
pub async fn create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateStatusRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required_positive("project_id", f.project_id);
    c.required("name", &f.name);
    c.required("bucket", &f.bucket);
    c.finish()?;
    let item = StatusTemplateItem {
        name: f.name,
        bucket: f.bucket,
        legacy_status: f.legacy_status,
        color: f.color,
        sort_order: f.sort_order,
    };
    let caller = Caller::for_user(business(&s, &u).await?, &u);
    let status = s
        .store
        .save_status(
            caller,
            f.project_id.unwrap_or_default(),
            None,
            item,
            f.is_default,
        )
        .await
        .map_err(|e| error(e, "Failed to create status"))?;
    publish(&s, &status, u.user_id, "status.created").await;
    Ok(json_response(
        StatusCode::OK,
        &CreateStatusResponse {
            status: Some(Box::new(status)),
        },
    ))
}
pub async fn update(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    let f: Option<UpdateStatusBody> = contract_body(req).await?;
    if let Some(v) = &f {
        let mut fields = required(&v.name, &v.bucket);
        fields.required("color", &v.color);
        c.nested("body", fields);
    } else {
        c.required("body", "")
    }
    c.finish()?;
    let f = f.unwrap_or_default();
    let item = StatusTemplateItem {
        name: f.name,
        bucket: f.bucket,
        legacy_status: f.legacy_status,
        color: f.color,
        sort_order: f.sort_order,
    };
    let caller = Caller::for_user(business(&s, &u).await?, &u);
    let status = s
        .store
        .save_status(caller, 0, Some(id), item, f.is_default)
        .await
        .map_err(|e| error(e, "Failed to update status"))?;
    publish(&s, &status, u.user_id, "status.updated").await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateStatusResponse {
            status: Some(Box::new(status)),
        },
    ))
}
async fn publish(s: &Workspaces, status: &Status, user: i64, kind: &str) {
    s.backplane
        .publish_as(
            &format!("project:{}", status.project_id),
            kind,
            status.id,
            user,
        )
        .await;
}
pub async fn order(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut raw: serde_json::Value = contract_body(req).await?;
    let missing = raw["status_ids"].is_null();
    if missing && (raw.is_null() || raw.is_object()) {
        raw["status_ids"] = serde_json::json!([])
    }
    let f: ReorderStatusesRequest = serde_json::from_value(raw)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))?;
    let mut c = ContractChecks::default();
    c.required_positive("project_id", f.project_id);
    if missing {
        c.required("status_ids", "")
    }
    c.finish()?;
    let caller = Caller::for_user(business(&s, &u).await?, &u);
    let statuses = s
        .store
        .reorder(caller, f.project_id.unwrap_or_default(), &f.status_ids)
        .await
        .map_err(|e| error(e, "Failed to reorder statuses"))?;
    if let Some(first) = statuses.first() {
        publish(&s, first, u.user_id, "status.updated").await
    }
    Ok(json_response(
        StatusCode::OK,
        &ReorderStatusesResponse { statuses },
    ))
}
