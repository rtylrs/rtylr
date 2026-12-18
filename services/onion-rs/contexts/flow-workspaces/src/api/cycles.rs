use super::*;
use crate::domain::{
    cycles::{self, Decision, Error as CycleError},
    Caller,
};
use chrono::{NaiveDate, NaiveTime, Utc};
use serde_json::{json, Map, Value};
use voxie_contracts::contracts::flow::cycle::{v1::types as v1, v2::types as v2};

fn bad(msg: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, msg)
}

fn detailed(status: StatusCode, message: &str, extra: Value) -> Response {
    let mut body = match extra {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    body.insert("message".into(), Value::String(message.to_owned()));
    json_response(status, &Value::Object(body))
}

fn cycle_error(e: CycleError) -> Response {
    match e {
        CycleError::Denied => denied(),
        CycleError::NotFound | CycleError::ProjectNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Cycle not found")
        }
        CycleError::TaskNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Task not found in this project")
        }
        CycleError::AlreadyActive => onekit_error_response(
            StatusCode::CONFLICT,
            "This project already has an active cycle. Complete it before starting another.",
        ),
        CycleError::NotUpcoming => onekit_error_response(
            StatusCode::CONFLICT,
            "Only an upcoming cycle can be started",
        ),
        CycleError::Completed => {
            onekit_error_response(StatusCode::CONFLICT, "The cycle is completed")
        }
        CycleError::RankAnchor => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "The anchor task is not in the target list",
        ),
        CycleError::InvalidMove => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Give at most one of before_task_id and after_task_id",
        ),
        CycleError::InvalidStatus => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "status must be active or completed",
        ),
        CycleError::InvalidRequest => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid cycle request")
        }
        CycleError::Conflict(message) => onekit_error_response(StatusCode::CONFLICT, message),
        CycleError::Undecided(missing) => {
            let message = if missing == 1 {
                "1 unfinished task has no decision. Reload the cycle and choose what happens to it."
                    .to_owned()
            } else {
                format!("{missing} unfinished tasks have no decision. Reload the cycle and choose what happens to each.")
            };
            detailed(
                StatusCode::CONFLICT,
                &message,
                json!({ "code": "cycle_tasks_undecided", "missing_count": missing }),
            )
        }
        CycleError::Decision { outdated, reason } => {
            if outdated {
                detailed(
                    StatusCode::BAD_REQUEST,
                    &reason,
                    json!({ "code": "cycle_decision_outdated" }),
                )
            } else {
                onekit_error_response(StatusCode::BAD_REQUEST, &reason)
            }
        }
        CycleError::Storage => failure("Internal server error"),
    }
}

async fn context(s: &Workspaces, u: &AuthUser) -> Result<Caller, Response> {
    Ok(Caller::for_user(business(s, u).await?, u))
}

async fn workspace(s: &Workspaces, c: Caller, raw: &str) -> Result<i64, Response> {
    views::workspace(
        s,
        c.business,
        c.user,
        if raw.is_empty() { "personal" } else { raw },
    )
    .await
    .map_err(|_| bad("Invalid workspace_id"))
}

async fn workspace_member(s: &Workspaces, c: Caller, w: i64) -> bool {
    if c.admin {
        return true;
    }
    match s.store.workspace_role(c.business, c.user, w).await {
        Ok(Some(role)) => matches!(role.as_str(), "admin" | "member" | "manager"),
        _ => false,
    }
}

#[derive(Clone, Copy)]
enum Role {
    Viewer,
    Member,
    Admin,
}

async fn authorize_cycle(s: &Workspaces, c: Caller, id: i64, role: Role) -> Result<i64, Response> {
    let scope = s
        .store
        .cycle_scope(c.business, id)
        .await
        .map_err(|_| failure("Internal server error"))?;
    let Some((Some(project), _)) = scope else {
        return Err(cycle_error(CycleError::NotFound));
    };
    let allowed = match role {
        Role::Viewer => s.store.sees_project(c, project).await.unwrap_or(false),
        Role::Member => s
            .store
            .project_writer(c, project, false)
            .await
            .unwrap_or(false),
        Role::Admin => s
            .store
            .project_writer(c, project, true)
            .await
            .unwrap_or(false),
    };
    if !allowed {
        return Err(denied());
    }
    Ok(project)
}

async fn publish(s: &Workspaces, c: Caller, project: i64, kind: &str, id: i64) {
    s.backplane
        .publish_as(&format!("project:{project}"), kind, id, c.user)
        .await;
}

fn positive_id(raw: &str) -> Result<i64, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    Ok(id)
}

fn zero_date(date: NaiveDate) -> bool {
    NaiveDate::from_ymd_opt(1, 1, 1) == Some(date)
}

fn existing_date(raw: &str) -> Option<NaiveDate> {
    if raw.is_empty() {
        None
    } else {
        onion_platform::dates::parse_date_strict(raw).filter(|d| !zero_date(*d))
    }
}

pub async fn legacy_list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let page = page(q)?;
    let c = context(&s, &u).await?;
    let w = workspace(
        &s,
        c,
        &first_query_value(q, "workspace_id").unwrap_or_default(),
    )
    .await?;
    let (cycles, total) = s
        .store
        .workspace_cycles(w, &page)
        .await
        .map_err(|_| failure("Internal server error"))?;
    let pagination = Some(Box::new(page.response(total, cycles.len())));
    Ok(json_response(
        StatusCode::OK,
        &v1::ListCyclesResponse { cycles, pagination },
    ))
}

pub async fn legacy_create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v1::CreateCycleRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("name", &f.name);
    checks.finish()?;
    let c = context(&s, &u).await?;
    let w = workspace(&s, c, &f.workspace_id).await?;
    if !workspace_member(&s, c, w).await {
        return Err(denied());
    }
    let pair = cycles::dates(&f.start_date, &f.end_date).map_err(bad)?;
    let row = s
        .store
        .create_cycle(c, w, None, f.name, String::new(), pair)
        .await
        .map_err(cycle_error)?;
    let now = Utc::now().naive_utc();
    let start = pair.0.and_time(NaiveTime::MIN);
    let end = pair.1.and_time(NaiveTime::MIN);
    let status = if now > start && now < end {
        "active"
    } else {
        "upcoming"
    };
    let cycle = v1::Cycle {
        id: row.id,
        workspace_id: w,
        name: row.name,
        start_date: row.start_date,
        end_date: row.end_date,
        status: status.into(),
        ..Default::default()
    };
    Ok(json_response(
        StatusCode::OK,
        &v1::CreateCycleResponse {
            cycle: Some(Box::new(cycle)),
        },
    ))
}

pub async fn legacy_update(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v1::UpdateCycleRequest = contract_body(req).await?;
    let id = raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })?;
    let c = context(&s, &u).await?;
    let end = cycles::parse_optional_date(&f.end_date, "end_date").map_err(|m| bad(&m))?;
    let Some((w, project, existing_name, existing_status, start_date, end_date)) = s
        .store
        .legacy_cycle(c.business, id)
        .await
        .map_err(|_| failure("Internal server error"))?
    else {
        return Err(denied());
    };
    let allowed = if let Some(project) = project {
        s.store
            .project_writer(c, project, false)
            .await
            .unwrap_or(false)
    } else {
        workspace_member(&s, c, w).await
    };
    if !allowed {
        return Err(denied());
    }
    let start_date = start_date.filter(|d| !zero_date(*d));
    if let (Some(end), Some(start)) = (end, start_date) {
        if end < start {
            return Err(bad("end_date cannot be before start_date"));
        }
    }
    let name = if f.name.is_empty() {
        existing_name.clone()
    } else {
        f.name
    };
    let mut status = f.status;
    if status == "completed" && existing_status != "completed" {
        s.store
            .complete_cycle(c, id, vec![])
            .await
            .map_err(cycle_error)?;
        if name == existing_name && (end.is_none() || end == end_date.filter(|d| !zero_date(*d))) {
            return Ok(json_response(StatusCode::OK, &v1::UpdateCycleResponse {}));
        }
        status.clear();
    }
    s.store
        .legacy_update_cycle(c, id, &name, &status, end)
        .await
        .map_err(cycle_error)?;
    Ok(json_response(StatusCode::OK, &v1::UpdateCycleResponse {}))
}

pub async fn list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let page = page(q)?;
    let project = optional(q, "project_id")?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", project);
    checks.finish()?;
    let p = project.unwrap_or_default();
    let c = context(&s, &u).await?;
    let (cycles, total) = if s.store.sees_project(c, p).await {
        s.store
            .project_cycles(c.business, p, None, &page)
            .await
            .map_err(|_| failure("Failed to list cycles"))?
    } else {
        (vec![], 0)
    };
    let pagination = Some(Box::new(page.response(total, cycles.len())));
    Ok(json_response(
        StatusCode::OK,
        &v2::ListCyclesResponse { cycles, pagination },
    ))
}

pub async fn create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::CreateCycleRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("name", &f.name);
    checks.required_positive("project_id", f.project_id);
    checks.finish()?;
    let p = f.project_id.unwrap_or_default();
    let c = context(&s, &u).await?;
    if !s.store.project_writer(c, p, false).await.unwrap_or(false) {
        return Err(denied());
    }
    let pair = cycles::dates(&f.start_date, &f.end_date)
        .map_err(|_| bad("start_date and end_date are invalid"))?;
    let cycle = s
        .store
        .create_cycle(c, 0, Some(p), f.name, f.goal, pair)
        .await
        .map_err(cycle_error)?;
    publish(&s, c, p, "cycle.created", cycle.id).await;
    Ok(json_response(
        StatusCode::OK,
        &v2::CreateCycleResponse {
            cycle: Some(Box::new(cycle)),
        },
    ))
}

pub async fn detail(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = positive_id(&raw)?;
    let c = context(&s, &u).await?;
    authorize_cycle(&s, c, id, Role::Viewer).await?;
    let cycle = s
        .store
        .cycle_by_id(c.business, id)
        .await
        .map_err(|_| failure("Internal server error"))?
        .ok_or_else(|| cycle_error(CycleError::NotFound))?;
    Ok(json_response(
        StatusCode::OK,
        &v2::GetCycleResponse {
            cycle: Some(Box::new(cycle)),
        },
    ))
}

pub async fn update(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::UpdateCycleRequest = contract_body(req).await?;
    let id = positive_id(&raw)?;
    let start = cycles::parse_optional_date(&f.start_date, "start_date").map_err(|m| bad(&m))?;
    let end = cycles::parse_optional_date(&f.end_date, "end_date").map_err(|m| bad(&m))?;
    let c = context(&s, &u).await?;
    let project = authorize_cycle(&s, c, id, Role::Member).await?;
    let existing = s
        .store
        .cycle_by_id(c.business, id)
        .await
        .map_err(|_| failure("Internal server error"))?
        .ok_or_else(|| cycle_error(CycleError::NotFound))?;
    let existing_start = existing_date(&existing.start_date);
    let existing_end = existing_date(&existing.end_date);
    let effective_start = start.or(existing_start);
    let effective_end = end.or(existing_end);
    if let (Some(start), Some(end)) = (effective_start, effective_end) {
        if end < start {
            return Err(bad("end_date cannot be before start_date"));
        }
    }
    let status = f.status;
    if status == "completed" && existing.status != "completed" {
        s.store
            .complete_cycle(c, id, vec![])
            .await
            .map_err(cycle_error)?;
    }
    s.store
        .update_cycle_v2(c, id, start, end, f.name.trim(), f.goal.as_deref())
        .await
        .map_err(cycle_error)?;
    match status.as_str() {
        "" => {}
        other if other == existing.status.as_str() || other == "completed" => {}
        "active" => {
            s.store
                .start_cycle(c, id, None, 0, None)
                .await
                .map_err(cycle_error)?;
        }
        _ => return Err(cycle_error(CycleError::InvalidStatus)),
    }
    publish(&s, c, project, "cycle.updated", id).await;
    Ok(json_response(StatusCode::OK, &v2::UpdateCycleResponse {}))
}

pub async fn delete(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = positive_id(&raw)?;
    let c = context(&s, &u).await?;
    let project = authorize_cycle(&s, c, id, Role::Admin).await?;
    s.store.delete_cycle(c, id).await.map_err(cycle_error)?;
    publish(&s, c, project, "cycle.deleted", id).await;
    Ok(json_response(StatusCode::OK, &v2::DeleteCycleResponse {}))
}

pub async fn start(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::StartCycleRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.range("length_weeks", Some(f.length_weeks), 0, 4);
    checks.finish()?;
    let c = context(&s, &u).await?;
    let project = authorize_cycle(&s, c, id, Role::Member).await?;
    let start = cycles::parse_optional_date(&f.start_date, "start_date").map_err(|m| bad(&m))?;
    let cycle = s
        .store
        .start_cycle(c, id, start, i64::from(f.length_weeks) * 7, f.goal)
        .await
        .map_err(cycle_error)?;
    publish(&s, c, project, "cycle.started", id).await;
    Ok(json_response(
        StatusCode::OK,
        &v2::StartCycleResponse {
            cycle: Some(Box::new(cycle)),
        },
    ))
}

pub async fn unfinished(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let page = page(q.as_deref())?;
    let id = positive_id(&raw)?;
    let c = context(&s, &u).await?;
    authorize_cycle(&s, c, id, Role::Viewer).await?;
    let (tasks, total) = s
        .store
        .unfinished_tasks(c.business, id, &page)
        .await
        .map_err(cycle_error)?;
    let pagination = Some(Box::new(page.response(total, tasks.len())));
    Ok(json_response(
        StatusCode::OK,
        &v2::ListUnfinishedCycleTasksResponse { tasks, pagination },
    ))
}

pub async fn complete(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::CompleteCycleRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    for d in &f.decisions {
        let mut item = ContractChecks::default();
        item.required_positive("task_id", Some(d.task_id));
        item.required("decision", &d.decision);
        checks.nested("decisions", item);
    }
    checks.finish()?;
    let c = context(&s, &u).await?;
    let project = authorize_cycle(&s, c, id, Role::Member).await?;
    let decisions = f
        .decisions
        .into_iter()
        .map(|d| Decision {
            task_id: d.task_id,
            decision: d.decision,
            to_cycle_id: d.to_cycle_id.unwrap_or(0),
        })
        .collect();
    let cycle = s
        .store
        .complete_cycle(c, id, decisions)
        .await
        .map_err(cycle_error)?;
    publish(&s, c, project, "cycle.completed", id).await;
    Ok(json_response(
        StatusCode::OK,
        &v2::CompleteCycleResponse {
            cycle: Some(Box::new(cycle)),
        },
    ))
}

pub async fn capacity(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = positive_id(&raw)?;
    let c = context(&s, &u).await?;
    authorize_cycle(&s, c, id, Role::Viewer).await?;
    let response = s.cycle_capacity(c, id).await.map_err(cycle_error)?;
    Ok(json_response(StatusCode::OK, &response))
}

pub async fn move_task(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::MoveCycleTaskRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("task_id", f.task_id);
    checks.finish()?;
    let task = f.task_id.unwrap_or_default();
    let c = projects::caller(&s, &u, "flow:tasks:edit").await?;
    if !s.store.task_writer(c, task, false).await.unwrap_or(false) {
        return Err(denied());
    }
    let cycle = f.cycle_id.unwrap_or(0);
    let (project, rank) = s
        .store
        .move_cycle_task(
            c,
            task,
            cycle,
            f.before_task_id.unwrap_or(0),
            f.after_task_id.unwrap_or(0),
        )
        .await
        .map_err(cycle_error)?;
    s.task_topics(c, project, task, "task.updated").await;
    let cycle_id = f.cycle_id.filter(|v| *v != 0);
    Ok(json_response(
        StatusCode::OK,
        &v2::MoveCycleTaskResponse {
            cycle_id,
            plan_rank: rank,
        },
    ))
}
