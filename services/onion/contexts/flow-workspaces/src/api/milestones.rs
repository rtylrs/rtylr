use super::*;
use crate::domain::Caller;
use chrono::{Datelike, Days, Months, Utc};
use voxie_contracts::contracts::flow::milestone::{v1::types as v1, v2::types as v2};

fn legacy(m: v2::Milestone) -> v1::Milestone {
    v1::Milestone {
        id: m.id,
        project_id: m.project_id,
        name: m.name,
        description: m.description,
        status: m.status,
        progress: m.progress,
        computed_progress: m.computed_progress,
        done_count: m.done_count,
        task_count: m.task_count,
        target_date: if m.target_date.is_empty() {
            "0001-01-01".into()
        } else {
            m.target_date
        },
        project: m.project.map(|p| {
            Box::new(v1::MilestoneProject {
                name: p.name,
                color: p.color,
            })
        }),
    }
}
fn date(raw: String, create: Option<bool>) -> Result<String, Response> {
    if raw.is_empty() || raw == "0001-01-01" {
        if create == Some(false) {
            let today = Utc::now().date_naive();
            let first = today.with_day(1).unwrap() + Months::new(1);
            return Ok((first + Days::new(today.day0().into())).to_string());
        }
        return Ok(String::new());
    }
    onion_platform::dates::parse_date_strict(&raw)
        .map(|_| raw)
        .ok_or_else(|| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                if create == Some(true) {
                    "target_date is invalid"
                } else {
                    "Invalid target_date"
                },
            )
        })
}
fn failed(modern: bool, message: &str) -> Response {
    failure(if modern {
        message
    } else {
        "Internal server error"
    })
}
pub async fn list<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let project = if V2 {
        optional(q, "project_id")?.filter(|v| *v != 0)
    } else {
        first_query_value(q, "project_id").and_then(|v| v.parse().ok())
    };
    let page = page(q)?;
    let b = business(&s, &u).await?;
    let w = if V2 {
        None
    } else {
        Some(
            views::workspace(
                &s,
                b,
                u.user_id,
                &first_query_value(q, "workspace_id").unwrap_or_default(),
            )
            .await?,
        )
    };
    let (milestones, total) = s
        .store
        .milestones(Caller::for_user(b, &u), w, project, &page)
        .await
        .map_err(|_| failed(V2, "Failed to list milestones"))?;
    let pagination = Some(Box::new(page.response(total, milestones.len())));
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::ListMilestonesResponse {
                milestones,
                pagination,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::ListMilestonesResponse {
                milestones: milestones.into_iter().map(legacy).collect(),
                pagination,
            },
        )
    })
}
pub async fn create<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let (project_id, workspace, name, description, target_date) = if V2 {
        let f: v2::CreateMilestoneRequest = contract_body(req).await?;
        checks.required_positive("project_id", f.project_id);
        (
            f.project_id.unwrap_or_default(),
            0,
            f.name,
            f.description,
            f.target_date,
        )
    } else {
        let f: v1::CreateMilestoneRequest = contract_body(req).await?;
        (
            f.project_id,
            f.workspace_id,
            f.name,
            f.description,
            f.target_date,
        )
    };
    checks.required("name", &name);
    checks.finish()?;
    let b = business(&s, &u).await?;
    let c = Caller::for_user(b, &u);
    let w = if V2 {
        None
    } else {
        Some(
            views::workspace(
                &s,
                b,
                c.user,
                &if workspace == 0 {
                    String::new()
                } else {
                    workspace.to_string()
                },
            )
            .await?,
        )
    };
    if project_id != 0
        && !s
            .store
            .project_writer(c, project_id, false)
            .await
            .unwrap_or(false)
    {
        return Err(denied());
    }
    let mut m = v2::Milestone {
        project_id,
        name,
        description,
        target_date: date(target_date, Some(V2))?,
        status: "planning".into(),
        ..Default::default()
    };
    m.id = s
        .store
        .create_milestone(c, w, &m)
        .await
        .map_err(|_| failed(V2, "Failed to create milestone"))?;
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::CreateMilestoneResponse {
                milestone: Some(Box::new(m)),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::CreateMilestoneResponse {
                milestone: Some(Box::new(legacy(m))),
            },
        )
    })
}
pub async fn update<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::UpdateMilestoneRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if V2 {
        checks.finish()?
    }
    let b = business(&s, &u).await?;
    let target_date = date(f.target_date, None)?;
    let fail = |_| failed(V2, "Failed to update milestone");
    let project_id = s.store.milestone_project(b, id).await.map_err(fail)?;
    if project_id == 0
        || !s
            .store
            .project_writer(Caller::for_user(b, &u), project_id, false)
            .await
            .unwrap_or(false)
    {
        return Err(denied());
    }
    let m = v2::Milestone {
        id,
        project_id,
        name: f.name,
        description: f.description,
        status: f.status,
        target_date,
        ..Default::default()
    };
    if !s.store.update_milestone(b, &m, V2).await.map_err(fail)? {
        return Err(denied());
    }
    Ok(json_response(
        StatusCode::OK,
        &v2::UpdateMilestoneResponse {},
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
    let b = business(&s, &u).await?;
    let fail = |_| failure("Failed to delete milestone");
    let p = s.store.milestone_project(b, id).await.map_err(fail)?;
    if p == 0 {
        return Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Milestone not found",
        ));
    }
    if !s
        .store
        .project_writer(Caller::for_user(b, &u), p, true)
        .await
        .unwrap_or(false)
        || !s.store.delete_milestone(b, p, id).await.map_err(fail)?
    {
        return Err(denied());
    }
    Ok(json_response(
        StatusCode::OK,
        &v2::DeleteMilestoneResponse {},
    ))
}
