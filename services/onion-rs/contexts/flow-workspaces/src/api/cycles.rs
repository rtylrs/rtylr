use super::*;
use crate::domain::{cycles::dates, Caller};
use voxie_contracts::contracts::flow::cycle::{v1::types as v1, v2::types as v2};
fn bad(msg: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, msg)
}
fn missing() -> Response {
    onekit_error_response(StatusCode::NOT_FOUND, "Cycle not found")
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
pub async fn legacy_list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let page = page(q)?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let w = workspace(
        &s,
        c,
        &first_query_value(q, "workspace_id").unwrap_or_default(),
    )
    .await?;
    let (cycles, total) = s
        .store
        .workspace_cycles(c.business, w, &page)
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
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let w = workspace(&s, c, &f.workspace_id).await?;
    if !c.admin
        && !matches!(
            s.store
                .workspace_role(c.business, c.user, w)
                .await
                .ok()
                .flatten()
                .as_deref(),
            Some("admin" | "member" | "manager")
        )
    {
        return Err(denied());
    }
    let pair = dates(&f.start_date, &f.end_date).map_err(bad)?;
    let row = s
        .store
        .create_cycle(c, w, None, f.name, String::new(), pair)
        .await
        .map_err(|_| failure("Internal server error"))?;
    let now = chrono::Utc::now().naive_utc();
    let status = if now > pair.0.and_time(chrono::NaiveTime::MIN)
        && now < pair.1.and_time(chrono::NaiveTime::MIN)
    {
        "active"
    } else {
        "upcoming"
    };
    let cycle = v1::Cycle {
        id: row.id,
        workspace_id: w,
        name: row.name,
        status: status.into(),
        start_date: row.start_date,
        end_date: row.end_date,
        ..Default::default()
    };
    Ok(json_response(
        StatusCode::OK,
        &v1::CreateCycleResponse {
            cycle: Some(Box::new(cycle)),
        },
    ))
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
    let c = Caller::for_user(business(&s, &u).await?, &u);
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
    let c = Caller::for_user(business(&s, &u).await?, &u);
    if !s.store.project_writer(c, p, false).await.unwrap_or(false) {
        return Err(denied());
    }
    let pair = dates(&f.start_date, &f.end_date)
        .map_err(|_| bad("start_date and end_date are invalid"))?;
    let cycle = s
        .store
        .create_cycle(c, 0, Some(p), f.name, f.goal, pair)
        .await
        .map_err(|e| statuses::error(e, "Failed to create cycle"))?;
    s.backplane
        .publish_as(&format!("project:{p}"), "cycle.created", cycle.id, c.user)
        .await;
    Ok(json_response(
        StatusCode::OK,
        &v2::CreateCycleResponse {
            cycle: Some(Box::new(cycle)),
        },
    ))
}
async fn access(
    s: &Workspaces,
    u: &AuthUser,
    raw: &str,
    write: Option<bool>,
) -> Result<(Caller, i64, i64), Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    let c = Caller::for_user(business(s, u).await?, u);
    let (Some(p), _) = s
        .store
        .cycle_scope(c.business, id)
        .await
        .map_err(|_| failure("Internal server error"))?
        .ok_or_else(missing)?
    else {
        return Err(missing());
    };
    let allowed = match write {
        Some(admin) => s.store.project_writer(c, p, admin).await.unwrap_or(false),
        None => s.store.sees_project(c, p).await,
    };
    if !allowed {
        return Err(denied());
    }
    Ok((c, p, id))
}
pub async fn detail(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let (c, p, id) = access(&s, &u, &raw, None).await?;
    let cycle = s
        .store
        .project_cycles(c.business, p, Some(id), &Page::new(1, 1))
        .await
        .map_err(|_| failure("Internal server error"))?
        .0
        .pop()
        .ok_or_else(missing)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::GetCycleResponse {
            cycle: Some(Box::new(cycle)),
        },
    ))
}
