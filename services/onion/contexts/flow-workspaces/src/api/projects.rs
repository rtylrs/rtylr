use super::*;
pub async fn mine<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::flow::task::{v1, v2};
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let (project_id, workspace_id) = s
        .my_board(c)
        .await
        .map_err(|_| failure("Failed to resolve My Tasks project"))?;
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::types::GetMyTasksProjectResponse { project_id },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::types::GetMyTasksProjectResponse {
                project_id,
                workspace_id,
            },
        )
    })
}
use voxie_contracts::contracts::flow::project::{v1::types as v1, v2::types as v2};
fn legacy(p: v2::Project, workspace_id: i64) -> v1::Project {
    v1::Project {
        id: p.id,
        workspace_id,
        owner_id: p.owner_id,
        name: p.name,
        description: p.description,
        icon: p.icon,
        color: p.color,
        status: p.status,
        start_date: p.start_date,
        due_date: p.due_date,
        created_by: p.created_by,
        created_at: p.created_at,
        updated_at: p.updated_at,
        task_count: p.task_count,
        completed_count: p.completed_count,
        member_count: p.member_count,
        code: p.code,
    }
}
async fn workspace(s: &Workspaces, c: Caller, w: i64) -> Result<i64, Response> {
    let raw = if w == 0 {
        "personal".to_string()
    } else {
        w.to_string()
    };
    views::workspace(s, c.business, c.user, &raw)
        .await
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid workspace_id"))
}
fn dates(start: &str, due: &str) -> Result<(), Response> {
    for (raw, message) in [(start, "Invalid start_date"), (due, "Invalid due_date")] {
        if !raw.is_empty() && onion_platform::dates::parse_date_strict(raw).is_none() {
            return Err(onekit_error_response(StatusCode::BAD_REQUEST, message));
        }
    }
    Ok(())
}
pub async fn legacy_list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let w = parse_query_i64(q, "workspace_id")?;
    let page = page(q)?;
    let c = caller(&s, &u, "flow:projects:view").await?;
    let w = workspace(&s, c, w).await?;
    let (projects, total) = s
        .store
        .workspace_projects(c.business, w, &page)
        .await
        .map_err(|_| failure("Failed to list projects"))?;
    let pagination = Some(Box::new(page.response(total, projects.len())));
    Ok(json_response(
        StatusCode::OK,
        &v1::ListProjectsResponse {
            projects: projects.into_iter().map(|p| legacy(p, w)).collect(),
            pagination,
        },
    ))
}
pub async fn create<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let (w, mut f) = if V2 {
        (0, contract_body::<v2::CreateProjectRequest>(req).await?)
    } else {
        let f: v1::CreateProjectRequest = contract_body(req).await?;
        checks.required_positive("workspace_id", f.workspace_id);
        (
            f.workspace_id.unwrap_or_default(),
            v2::CreateProjectRequest {
                name: f.name,
                description: f.description,
                icon: f.icon,
                color: f.color,
                start_date: f.start_date,
                due_date: f.due_date,
                ..Default::default()
            },
        )
    };
    checks.required("name", &f.name);
    checks.required("description", &f.description);
    checks.required("icon", &f.icon);
    checks.required("color", &f.color);
    color_fits(&mut checks, &f.color);
    checks.finish()?;
    let c = caller(&s, &u, "flow:projects:create").await?;
    let w = if V2 { 0 } else { workspace(&s, c, w).await? };
    if f.visibility.is_empty() {
        f.visibility = "private".into()
    }
    if !matches!(f.visibility.as_str(), "private" | "public") {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "visibility must be private or public",
        ));
    }
    dates(&f.start_date, &f.due_date)?;
    let result = s.store.create_project(c, w, &f).await;
    s.invalidate(c.business).await;
    let id = result.map_err(|_| failure("Failed to create project"))?;
    let p = v2::Project {
        id,
        owner_id: c.user,
        created_by: c.user,
        name: f.name,
        description: f.description,
        icon: f.icon,
        color: f.color,
        status: "active".into(),
        visibility: f.visibility,
        developer_mode: f.developer_mode,
        start_date: f.start_date,
        due_date: f.due_date,
        created_at: "0001-01-01T00:00:00Z".into(),
        updated_at: "0001-01-01T00:00:00Z".into(),
        ..Default::default()
    };
    if V2 {
        s.backplane
            .publish_as(
                &format!("business:{}", c.business),
                "project.created",
                id,
                c.user,
            )
            .await;
        Ok(json_response(
            StatusCode::OK,
            &v2::CreateProjectResponse {
                project: Some(Box::new(p)),
            },
        ))
    } else {
        Ok(json_response(
            StatusCode::OK,
            &v1::CreateProjectResponse {
                project: Some(Box::new(legacy(p, w))),
            },
        ))
    }
}
pub async fn update<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: Option<v2::UpdateProjectBody> = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if let Some(body) = &f {
        let mut fields = ContractChecks::default();
        fields.required("name", &body.name);
        fields.required("description", &body.description);
        fields.required("icon", &body.icon);
        fields.required("color", &body.color);
        color_fits(&mut fields, &body.color);
        fields.required("status", &body.status);
        if !V2 {
            fields.required("start_date", &body.start_date);
            fields.required("due_date", &body.due_date);
        }
        checks.nested("body", fields);
    }
    checks.finish()?;
    let c = caller(&s, &u, "flow:projects:edit").await?;
    if !s.store.project_writer(c, id, true).await.unwrap_or(false) {
        return Err(denied());
    }
    let f = f.unwrap_or_default();
    dates(&f.start_date, &f.due_date)?;
    let result = s.store.update_project(c.business, id, &f).await;
    s.invalidate(c.business).await;
    result.map_err(|e| statuses::error(e, "Failed to update project"))?;
    if V2 {
        s.backplane
            .publish_as(
                &format!("business:{}", c.business),
                "project.updated",
                id,
                c.user,
            )
            .await;
    }
    Ok(json_response(
        StatusCode::OK,
        &v2::UpdateProjectResponse {
            message: "Project updated successfully".into(),
        },
    ))
}
pub async fn labour(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::flow::project::v2::types::{
        GetProjectLabourCostResponse, ProjectLabourCost,
    };
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    if !s.store.project_writer(c, id, true).await.unwrap_or(false) {
        return Err(denied());
    }
    let cost = onion_hr_timesheets::infrastructure::SqlxTimesheetRepository::new(s.store.0.clone())
        .project_cost(c.business, id)
        .await
        .map_err(|_| failure("Failed to load project labour cost"))?;
    let cost = ProjectLabourCost {
        project_id: id,
        cost_minor_units: cost.cents,
        costed_minutes: cost.costed_minutes,
        uncosted_minutes: cost.uncosted_minutes,
        uncosted_employee_count: cost.uncosted_employees.min(i32::MAX.into()) as i32,
    };
    Ok(json_response(
        StatusCode::OK,
        &GetProjectLabourCostResponse {
            cost: Some(Box::new(cost)),
        },
    ))
}
use voxie_contracts::contracts::flow::project::{
    v1::types::DeleteProjectResponse, v2::types::RestoreProjectRequest,
};
pub async fn purge(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let c = caller(&s, &u, "flow:projects:edit").await?;
    use crate::domain::statuses::Error;
    let files = s.store.purge_project(c, id).await.map_err(|e| match e {
        Error::Denied => denied(),
        Error::Conflict(msg) => onekit_error_response(StatusCode::CONFLICT, msg),
        _ => failure("Failed to purge project"),
    })?;
    if files > 0 {
        eprintln!("Flow project {id} left {files} attachment files for sweep")
    }
    s.invalidate(c.business).await;
    s.backplane
        .publish_as(
            &format!("business:{}", c.business),
            "project.purged",
            id,
            c.user,
        )
        .await;
    Ok(json_response(
        StatusCode::OK,
        &v2::PurgeProjectResponse {
            message: "Project permanently deleted".into(),
        },
    ))
}
pub async fn archive<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    recycle(&s, &u, id, V2, false).await
}
pub async fn restore(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: RestoreProjectRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("id", Some(f.id));
    checks.finish()?;
    recycle(&s, &u, f.id, true, true).await
}
async fn recycle(
    s: &Workspaces,
    u: &AuthUser,
    id: i64,
    v2: bool,
    restore: bool,
) -> Result<Response, Response> {
    let c = caller(s, u, "flow:projects:edit").await?;
    if !s.store.project_writer(c, id, true).await.unwrap_or(false) {
        return Err(denied());
    }
    let message = if restore {
        "Failed to restore project"
    } else if v2 {
        "Failed to archive project"
    } else {
        "Failed to delete project"
    };
    s.archive_project(c.business, id, restore)
        .await
        .map_err(|e| statuses::error(e, message))?;
    if !v2 {
        return Ok(json_response(
            StatusCode::OK,
            &DeleteProjectResponse {
                message: "Project archived successfully".into(),
            },
        ));
    }
    let p = s.store.project(c.business, id).await.map_err(|_| {
        failure(if restore {
            message
        } else {
            "Failed to read archived project"
        })
    })?;
    if !restore && !s.store.project_visible(c, &p).await.unwrap_or(false) {
        return Err(failure("Failed to read archived project"));
    }
    s.backplane
        .publish_as(
            &format!("business:{}", c.business),
            if restore {
                "project.restored"
            } else {
                "project.archived"
            },
            id,
            c.user,
        )
        .await;
    Ok(json_response(
        StatusCode::OK,
        &GetProjectResponse {
            project: Some(Box::new(p)),
        },
    ))
}
use crate::domain::{
    Caller,
    ProjectSetting::{self, *},
};
use voxie_contracts::contracts::flow::project::v2::types::{
    GetProjectResponse, SetProjectDeveloperModeRequest, SetProjectPointsScaleRequest,
    SetProjectVisibilityRequest,
};
pub(super) async fn caller(
    s: &Workspaces,
    u: &AuthUser,
    permission: &str,
) -> Result<Caller, Response> {
    if !u.has_app_permission(APP_FLOW, permission) || !u.has_any_app_scope(APP_FLOW) {
        return Err(denied());
    }
    Ok(Caller::for_user(business(s, u).await?, u))
}
pub async fn list<const ARCHIVED: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let page = page(q)?;
    let c = caller(&s, &u, "flow:projects:view").await?;
    let filters = (!ARCHIVED).then(|| {
        ["status", "visibility", "q"].map(|name| first_query_value(q, name).unwrap_or_default())
    });
    let (projects, total) = s.store.projects(c, filters, &page).await.map_err(|_| {
        failure(if ARCHIVED {
            "Failed to list archived projects"
        } else {
            "Failed to list projects"
        })
    })?;
    let pagination = Some(Box::new(page.response(total, projects.len())));
    Ok(json_response(
        StatusCode::OK,
        &voxie_contracts::contracts::flow::project::v2::types::ListProjectsResponse {
            projects,
            pagination,
        },
    ))
}
pub async fn detail(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let c = caller(&s, &u, "flow:projects:view").await?;
    // One answer for both, so it never says that a project someone cannot open exists.
    let missing = || onekit_error_response(StatusCode::NOT_FOUND, "Project not found");
    let p = s.store.project(c.business, id).await.map_err(|e| match e {
        sqlx::Error::RowNotFound => missing(),
        _ => failure("Failed to get project"),
    })?;
    if !s
        .store
        .project_visible(c, &p)
        .await
        .map_err(|_| failure("Failed to get project"))?
    {
        return Err(missing());
    }
    Ok(json_response(
        StatusCode::OK,
        &GetProjectResponse {
            project: Some(Box::new(p)),
        },
    ))
}
pub async fn visibility(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: SetProjectVisibilityRequest = contract_body(req).await?;
    setting(
        &s,
        &u,
        f.id,
        Visibility(f.visibility),
        "Failed to set visibility",
    )
    .await
}
pub async fn developer(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: SetProjectDeveloperModeRequest = contract_body(req).await?;
    setting(
        &s,
        &u,
        f.id,
        Developer(f.enabled),
        "Failed to set developer mode",
    )
    .await
}
pub async fn points(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: SetProjectPointsScaleRequest = contract_body(req).await?;
    setting(&s, &u, f.id, Points(f.scale), "Failed to set points scale").await
}
async fn setting(
    s: &Workspaces,
    u: &AuthUser,
    id: i64,
    change: ProjectSetting,
    message: &str,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    checks.required_positive("id", Some(id));
    match &change {
        Visibility(v) => checks.required("visibility", v),
        Points(v) => checks.required("scale", v),
        Developer(_) => {}
    }
    checks.finish()?;
    let c = caller(s, u, "flow:projects:edit").await?;
    let bad = |msg: &str| onekit_error_response(StatusCode::BAD_REQUEST, msg);
    match &change {
        Visibility(v) if !matches!(v.as_str(), "public" | "private") => return Err(bad(message)),
        Points(v) if !matches!(v.as_str(), "fibonacci" | "linear" | "tshirt") => {
            return Err(bad("points_scale must be fibonacci, linear or tshirt"))
        }
        _ => {}
    }
    if !s.store.project_writer(c, id, true).await.unwrap_or(false) {
        return Err(denied());
    }
    let mut p = s
        .store
        .project(c.business, id)
        .await
        .map_err(|_| bad(message))?;
    let changed = match &change {
        Visibility(_) if p.is_personal => return Err(bad(message)),
        Developer(_) if p.is_personal => {
            return Err(bad("the My Tasks bucket cannot be a developer project"))
        }
        Visibility(_) => true,
        Developer(v) => *v != p.developer_mode,
        Points(v) => *v != p.points_scale,
    };
    if changed {
        p = s
            .store
            .apply_setting(c, &p, change, &u.ip)
            .await
            .map_err(|e| match e {
                crate::domain::statuses::Error::Conflict(_) => statuses::error(e, message),
                _ => bad(message),
            })?;
        s.invalidate(c.business).await;
    }
    s.backplane
        .publish_as(
            &format!("business:{}", c.business),
            "project.updated",
            id,
            c.user,
        )
        .await;
    Ok(json_response(
        StatusCode::OK,
        &GetProjectResponse {
            project: Some(Box::new(p)),
        },
    ))
}
