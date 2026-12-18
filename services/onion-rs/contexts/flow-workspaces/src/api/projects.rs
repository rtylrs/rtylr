use super::*;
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
        .map_err(|_| failure(message))?;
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
    let p = s.store.project(c.business, id).await.map_err(|e| match e {
        sqlx::Error::RowNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Project not found")
        }
        _ => failure("Failed to get project"),
    })?;
    if !s.store.project_visible(c, &p).await.unwrap_or(false) {
        return Err(denied());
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
            .map_err(|_| bad(message))?;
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
