use super::{caller, fail, Sales};
use crate::domain::{
    work::{self, Change},
    SalesError,
};
use axum::extract::RawQuery;
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::Response,
    Extension,
};
use onion_platform::http::{first_query_value, parse_query_i32, parse_query_i64};
use onion_platform::{
    auth::AuthUser,
    http::{contract_body, json_response, ContractChecks},
};
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::*;

pub(super) fn optional(q: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    first_query_value(q, key)
        .map(|_| parse_query_i64(q, key))
        .transpose()
}
pub async fn activity(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let days = parse_query_i32(q, "days")?;
    let assigned = optional(q, "assigned_to")?;
    let offset = parse_query_i32(q, "utc_offset_minutes")?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    let day =
        crate::domain::search::day(&first_query_value(q, "today").unwrap_or_default(), offset);
    let result = s
        .repo
        .activity(
            b,
            assigned,
            if matches!(days, 7 | 30 | 90) {
                days
            } else {
                30
            },
            day,
        )
        .await
        .map_err(|e| fail(e, "load sales activity"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn counts(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let assigned = optional(q, "assigned_to")?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    let today = work::today(&first_query_value(q, "today").unwrap_or_default());
    let reply = s
        .repo
        .counts(b, assigned, today)
        .await
        .map_err(|e| fail(e, "count tasks"))?;
    Ok(json_response(StatusCode::OK, &reply))
}
pub async fn list(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let field = |key: &str| first_query_value(q, key).unwrap_or_default();
    let mut f = ListSalesTasksRequest {
        scope: field("scope"),
        assigned_to: optional(q, "assigned_to")?,
        due: field("due"),
        lead_id: optional(q, "lead_id")?.filter(|v| *v > 0),
        deal_id: optional(q, "deal_id")?.filter(|v| *v > 0),
        cursor: field("cursor"),
        limit: parse_query_i32(q, "limit")?,
        today: field("today"),
    };
    let b = caller(&s, &u, "crm:customers:view").await?;
    work::filter(&mut f).map_err(|e| fail(e, "list tasks"))?;
    let reply = s
        .repo
        .tasks(b, f)
        .await
        .map_err(|e| fail(e, "list tasks"))?;
    Ok(json_response(StatusCode::OK, &reply))
}

pub async fn log(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut a: LogActivityRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("type", &a.r#type);
    if let Some(t) = &a.follow_up {
        checks.required("follow_up: due_date", &t.due_date)
    }
    checks.finish()?;
    // The call of a task belongs to finishing it, and a new follow-up is always a new task.
    let finishes = a.task_id.is_some_and(|id| id > 0);
    if finishes && a.follow_up.is_some() {
        caller(&s, &u, "crm:customers:create").await?;
    }
    let permission = if finishes {
        "crm:customers:edit"
    } else {
        "crm:customers:create"
    };
    let b = caller(&s, &u, permission).await?;
    let at = work::activity(&mut a, chrono::Utc::now().timestamp())
        .map_err(|e| fail(e, "log activity"))?;
    let result = s
        .repo
        .log(b, u.user_id, a, at)
        .await
        .map_err(|e| fail(e, "log activity"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn apply(
    s: &Sales,
    b: i64,
    actor: i64,
    change: Change,
    op: &str,
) -> Result<Response, Response> {
    let task = s
        .repo
        .task(b, actor, change)
        .await
        .map_err(|e| fail(e, op))?;
    Ok(match task {
        Some(t) => json_response(
            StatusCode::OK,
            &SalesTaskResponse {
                task: Some(Box::new(t)),
            },
        ),
        None => json_response(StatusCode::OK, &DeleteSalesTaskResponse { deleted: true }),
    })
}
async fn save(
    s: &Sales,
    u: &AuthUser,
    raw: Option<String>,
    body: Option<Box<SalesTaskFields>>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = raw.map(|v| checks.positive_path_id("id", &v)).transpose()?;
    if let Some(t) = &body {
        checks.required(
            if id.is_some() {
                "body: due_date"
            } else {
                "task: due_date"
            },
            &t.due_date,
        )
    }
    checks.finish()?;
    let (permission, op) = if id.is_some() {
        ("crm:customers:edit", "update task")
    } else {
        ("crm:customers:create", "create task")
    };
    let b = caller(s, u, permission).await?;
    let mut t = body.ok_or_else(|| fail(SalesError::Invalid("task is required".into()), op))?;
    work::task(&mut t).map_err(|e| fail(e, op))?;
    let change = if let Some(id) = id {
        Change::Edit(id, *t)
    } else {
        t.assigned_to.get_or_insert(u.user_id);
        Change::Create(*t)
    };
    apply(s, b, u.user_id, change, op).await
}
pub async fn create(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let body: CreateSalesTaskRequest = contract_body(req).await?;
    save(&s, &u, None, body.task).await
}
pub async fn edit(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    save(&s, &u, Some(raw), contract_body(req).await?).await
}
pub async fn complete(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: CompleteSalesTaskBody = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:edit").await?;
    apply(
        &s,
        b,
        u.user_id,
        Change::Complete(id, body.done),
        "complete task",
    )
    .await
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
    apply(&s, b, u.user_id, Change::Delete(id), "delete task").await
}

#[cfg(test)]
#[path = "work_tests.rs"]
mod tests;
