use super::*;
use crate::domain::{fields::Error, Caller};
use voxie_contracts::contracts::flow::field::v2::types::*;
pub async fn values(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::flow::task::v2::types::SetTaskFieldValuesRequest;
    let mut raw: serde_json::Value = contract_body(req).await?;
    if raw.is_null() {
        raw = serde_json::json!({})
    }
    let missing = raw.get("values").is_none_or(|v| v.is_null());
    if missing && raw.is_object() {
        raw["values"] = serde_json::json!([])
    }
    let f: SetTaskFieldValuesRequest = serde_json::from_value(raw)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))?;
    let mut checks = ContractChecks::default();
    checks.required_positive("task_id", f.task_id);
    if missing {
        checks.required("values", "")
    }
    for item in &f.values {
        let mut child = ContractChecks::default();
        child.required_positive("field_id", item.field_id);
        checks.nested("values", child);
    }
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:tasks:edit").await?;
    let result = s
        .set_field_values(c, f.task_id.unwrap_or_default(), f.values)
        .await
        .map_err(error("Failed to set field values"))?;
    Ok(json_response(StatusCode::OK, &result))
}
fn error(fallback: &'static str) -> impl Fn(Error) -> Response {
    move |e| match e {
        Error::Denied => denied(),
        Error::Missing => onekit_error_response(StatusCode::NOT_FOUND, "Field not found"),
        Error::Storage => failure(fallback),
        Error::Conflict(msg) => onekit_error_response(StatusCode::CONFLICT, msg),
        Error::Invalid(msg) => onekit_error_response(StatusCode::BAD_REQUEST, &msg),
    }
}
fn options(c: &mut ContractChecks, items: &[FieldOption]) {
    for item in items {
        let mut nested = ContractChecks::default();
        nested.required("label", &item.label);
        c.nested("options", nested)
    }
}
pub async fn list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let p = optional(q.as_deref(), "project_id")?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", p);
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let fields = s
        .store
        .fields(c, p.unwrap_or_default())
        .await
        .map_err(error("Failed to list fields"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListFieldsResponse { fields },
    ))
}
pub async fn create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateFieldRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", f.project_id);
    checks.required("name", &f.name);
    checks.required("type", &f.r#type);
    options(&mut checks, &f.options);
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let field = s
        .write_field(
            c,
            Field {
                project_id: f.project_id.unwrap_or_default(),
                name: f.name,
                r#type: f.r#type,
                options: f.options,
                required: f.required,
                default_value: f.default_value,
                default_values: f.default_values,
                ..Default::default()
            },
        )
        .await
        .map_err(error("Failed to create field"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreateFieldResponse {
            field: Some(Box::new(field)),
        },
    ))
}
pub async fn update(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    let body: Option<UpdateFieldBody> = contract_body(req).await?;
    if let Some(f) = &body {
        let mut nested = ContractChecks::default();
        nested.required("name", &f.name);
        options(&mut nested, &f.options);
        checks.nested("body", nested)
    } else {
        checks.required("body", "")
    }
    checks.finish()?;
    let f = body.unwrap_or_default();
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let field = s
        .write_field(
            c,
            Field {
                id,
                name: f.name,
                options: f.options,
                required: f.required,
                default_value: f.default_value,
                default_values: f.default_values,
                ..Default::default()
            },
        )
        .await
        .map_err(error("Failed to update field"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateFieldResponse {
            field: Some(Box::new(field)),
        },
    ))
}
pub async fn order(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut raw: serde_json::Value = contract_body(req).await?;
    let missing = raw["field_ids"].is_null();
    if missing && (raw.is_object() || raw.is_null()) {
        raw["field_ids"] = serde_json::json!([])
    }
    let f: ReorderFieldsRequest = serde_json::from_value(raw)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", f.project_id);
    if missing {
        checks.required("field_ids", "")
    }
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let p = f.project_id.unwrap_or_default();
    let fail = error("Failed to reorder fields");
    s.field_admin(c, p).await.map_err(&fail)?;
    let fields = s
        .store
        .reorder_fields(c.business, p, &f.field_ids)
        .await
        .map_err(fail)?;
    if let Some(first) = fields.first() {
        s.field_event(c, first, "field.updated").await
    }
    Ok(json_response(
        StatusCode::OK,
        &ReorderFieldsResponse { fields },
    ))
}
pub async fn delete(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let fail = error("Failed to delete field");
    let field = s.store.field(c.business, id).await.map_err(&fail)?;
    s.field_admin(c, field.project_id).await.map_err(&fail)?;
    let result = s.store.delete_field(c.business, id).await;
    s.invalidate(c.business).await;
    let cleared_task_count = result.map_err(fail)?;
    s.field_event(c, &field, "field.deleted").await;
    Ok(json_response(
        StatusCode::OK,
        &DeleteFieldResponse {
            message: "Field deleted".into(),
            cleared_task_count,
        },
    ))
}
