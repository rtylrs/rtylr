use super::*;
use crate::domain::Caller;
use voxie_contracts::contracts::flow::insights::{v1::types as v1, v2::types as v2};

fn clamp(value: i64) -> i32 {
    value.clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

async fn context(s: &Workspaces, u: &AuthUser) -> Result<Caller, Response> {
    Ok(Caller::for_user(business(s, u).await?, u))
}

async fn workspace(s: &Workspaces, c: Caller, raw: &str) -> Result<i64, Response> {
    let requested = if raw.is_empty() { "personal" } else { raw };
    views::workspace(s, c.business, c.user, requested)
        .await
        .map_err(|_| denied())
}

fn workload_initials(name: &str) -> String {
    let parts = name.split_whitespace().collect::<Vec<_>>();
    if parts.len() >= 2 {
        let first = parts[0].chars().next().unwrap_or_default();
        let last = parts[parts.len() - 1].chars().next().unwrap_or_default();
        format!(
            "{}{}",
            first.to_uppercase().collect::<String>(),
            last.to_uppercase().collect::<String>()
        )
    } else {
        name.chars()
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
            .unwrap_or_default()
    }
}

pub async fn legacy_overview(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let ws = first_query_value(raw.as_deref(), "workspace_id").unwrap_or_default();
    let c = context(&s, &u).await?;
    let ws = workspace(&s, c, &ws).await?;
    let (snapshot, members) = s
        .flow_insights_v1(c, ws)
        .await
        .map_err(|_| failure("Internal server error"))?;
    let mut velocity = Vec::with_capacity(snapshot.velocity.len());
    let mut throughput = Vec::with_capacity(snapshot.velocity.len());
    for point in snapshot.velocity {
        throughput.push(v1::ThroughputPoint {
            week: point.cycle.clone(),
            completed: point.completed as i32,
        });
        velocity.push(v1::VelocityPoint {
            cycle: point.cycle,
            completed: point.completed as i32,
            total: point.total as i32,
            completion_rate: point.completion_rate,
        });
    }
    let burndown = snapshot
        .burndown
        .into_iter()
        .map(|point| v1::BurndownPoint {
            day: point.day,
            ideal: point.ideal,
            actual: point.actual,
        })
        .collect();
    let time_by_member = members
        .into_iter()
        .map(|member| v1::MemberTime {
            id: member.id,
            name: member.name,
            hours: member.hours,
        })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &v1::GetInsightsResponse {
            velocity,
            burndown,
            cycle_time: snapshot.cycle_time,
            time_by_member,
            throughput,
            total_tasks: snapshot.total_tasks as i32,
            done_tasks: snapshot.done_tasks as i32,
        },
    ))
}

pub async fn overview(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let c = context(&s, &u).await?;
    let (snapshot, members) = s
        .flow_insights_v2(c)
        .await
        .map_err(|_| failure("Internal server error"))?;
    let velocity = snapshot
        .velocity
        .into_iter()
        .map(|point| v2::VelocityPoint {
            cycle: point.cycle,
            completed: clamp(point.completed),
            total: clamp(point.total),
            completion_rate: point.completion_rate,
        })
        .collect();
    let burndown = snapshot
        .burndown
        .into_iter()
        .map(|point| v2::BurndownPoint {
            day: point.day,
            ideal: point.ideal,
            actual: point.actual,
        })
        .collect();
    let throughput = snapshot
        .throughput
        .into_iter()
        .map(|(week, completed)| v2::ThroughputPoint {
            week,
            completed: clamp(completed),
        })
        .collect();
    let time_by_member = members
        .into_iter()
        .map(|member| v2::MemberTime {
            id: member.id,
            name: member.name,
            hours: member.hours,
        })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &v2::GetInsightsResponse {
            velocity,
            burndown,
            cycle_time: snapshot.cycle_time,
            time_by_member,
            throughput,
            total_tasks: clamp(snapshot.total_tasks),
            done_tasks: clamp(snapshot.done_tasks),
        },
    ))
}

pub async fn legacy_workload(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let page = page(q)?;
    let c = context(&s, &u).await?;
    let ws = workspace(
        &s,
        c,
        &first_query_value(q, "workspace_id").unwrap_or_default(),
    )
    .await?;
    let (rows, total) = s
        .store
        .team_workload(ws, &page)
        .await
        .map_err(|_| failure("Internal server error"))?;
    let users = rows.iter().map(|row| row.user_id).collect::<Vec<_>>();
    let mut people = s
        .store
        .contacts(c.business, users.iter().copied())
        .await
        .map_err(|_| failure("Internal server error"))?;
    let mut open = s.store.workload_tasks(ws, &users).await.unwrap_or_default();
    let mut members = Vec::with_capacity(rows.len());
    for row in rows {
        let (name, _) = people.remove(&row.user_id).unwrap_or_default();
        let tasks = open
            .remove(&row.user_id)
            .unwrap_or_default()
            .into_iter()
            .map(|task| v1::TeamTaskSummary {
                id: task.id.to_string(),
                title: task.title,
                status: task.status,
                priority: task.priority,
                due_date: task.due_date,
            })
            .collect();
        let count = row.task_count as f64;
        members.push(v1::TeamMemberWorkload {
            id: row.user_id.to_string(),
            initials: workload_initials(&name),
            name,
            capacity: 8,
            assigned_hours: count * 5.0,
            load: (count / 8.0).min(1.0),
            tasks,
        });
    }
    let pagination = Some(Box::new(page.response(total, members.len())));
    Ok(json_response(
        StatusCode::OK,
        &v1::GetTeamWorkloadResponse {
            members,
            pagination,
        },
    ))
}

pub async fn workload(
    State(_s): State<Arc<Workspaces>>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let page = page(raw.as_deref())?;
    Ok(json_response(
        StatusCode::OK,
        &v2::GetTeamWorkloadResponse {
            members: vec![],
            pagination: Some(Box::new(page.response(0, 0))),
        },
    ))
}

pub async fn legacy_roadmap(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let page = page(q)?;
    let c = context(&s, &u).await?;
    let ws = workspace(
        &s,
        c,
        &first_query_value(q, "workspace_id").unwrap_or_default(),
    )
    .await?;
    let (rows, total) = s
        .store
        .legacy_insights_roadmap(ws, &page)
        .await
        .map_err(|_| failure("Internal server error"))?;
    let projects = rows
        .into_iter()
        .map(|project| v1::RoadmapProject {
            id: project.id.to_string(),
            name: project.name,
            color: project.color,
            start_date: project.start_date,
            target_date: project.target_date,
            progress: if project.task_count > 0 {
                ((project.done_count as f64 / project.task_count as f64) * 100.0) as i32
            } else {
                0
            },
            done_count: project.done_count as i32,
            task_count: project.task_count as i32,
            description: project.description,
            workspace_id: project.workspace_id.to_string(),
        })
        .collect::<Vec<_>>();
    let pagination = Some(Box::new(page.response(total, projects.len())));
    Ok(json_response(
        StatusCode::OK,
        &v1::GetRoadmapResponse {
            projects,
            pagination,
        },
    ))
}

pub async fn roadmap(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let page = page(raw.as_deref())?;
    let c = context(&s, &u).await?;
    let (projects, total) = s
        .store
        .projects(c, Some(["".into(), "".into(), "".into()]), &page)
        .await
        .map_err(|_| failure("Internal server error"))?;
    let projects = projects
        .into_iter()
        .map(|project| v2::RoadmapProject {
            id: project.id.to_string(),
            name: project.name,
            color: project.color,
            start_date: project.start_date,
            target_date: project.due_date,
            progress: if project.task_count > 0 {
                project.completed_count * 100 / project.task_count
            } else {
                0
            },
            done_count: project.completed_count,
            task_count: project.task_count,
            description: project.description,
        })
        .collect::<Vec<_>>();
    let pagination = Some(Box::new(page.response(total, projects.len())));
    Ok(json_response(
        StatusCode::OK,
        &v2::GetRoadmapResponse {
            projects,
            pagination,
        },
    ))
}
