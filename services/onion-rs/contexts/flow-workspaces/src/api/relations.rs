use super::*;
use crate::domain::{
    relations::{Edge, GROUPS},
    statuses::Error,
    task_initials, Caller,
};
use voxie_contracts::contracts::flow::task::v2::types as v;
fn error(e: Error, msg: &str) -> Response {
    match e {
        Error::Missing => onekit_error_response(StatusCode::NOT_FOUND, "Relation not found"),
        Error::Duplicate => onekit_error_response(
            StatusCode::CONFLICT,
            "These tasks already have this relation",
        ),
        _ => statuses::error(e, msg),
    }
}
async fn writer(
    s: &Workspaces,
    u: &AuthUser,
    id: i64,
    dependency: bool,
) -> Result<Caller, Response> {
    let c = if dependency {
        Caller::for_user(business(s, u).await?, u)
    } else {
        projects::caller(s, u, "flow:tasks:edit").await?
    };
    if !s.store.task_writer(c, id, false).await.unwrap_or(false) {
        return Err(denied());
    }
    Ok(c)
}
async fn publish(s: &Workspaces, c: Caller, edge: &Edge, added: bool) {
    s.store.relation_activity(c, edge, added).await;
    for id in [edge.task, edge.other] {
        let Ok(t) = s.store.task_notice(c.business, id).await else {
            continue;
        };
        s.backplane
            .publish_as(&format!("task:{id}"), "task.updated", id, c.user)
            .await;
        if t.project > 0 {
            s.backplane
                .publish_as(
                    &format!("project:{}", t.project),
                    "task.updated",
                    id,
                    c.user,
                )
                .await;
        }
        s.backplane
            .publish_as(
                &format!("business:{}", c.business),
                "business.task_updated",
                id,
                c.user,
            )
            .await;
    }
}
pub async fn add<const DEP: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("task_id", &raw)?;
    let mut fields = ContractChecks::default();
    let (other, kind, direction) = if DEP {
        let body: Option<v::AddTaskDependencyBody> = contract_body(req).await?;
        if let Some(f) = &body {
            fields.required_positive("depends_on_task_id", Some(f.depends_on_task_id))
        }
        (
            body.unwrap_or_default().depends_on_task_id,
            "blocks".into(),
            "inward".into(),
        )
    } else {
        let body: Option<v::AddTaskRelationBody> = contract_body(req).await?;
        if let Some(f) = &body {
            fields.required_positive("other_task_id", Some(f.other_task_id));
            fields.required("type", &f.r#type)
        }
        let f = body.unwrap_or_default();
        (f.other_task_id, f.r#type, f.direction)
    };
    checks.nested("body", fields);
    checks.finish()?;
    let c = writer(&s, &u, id, DEP).await?;
    if other == 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            if DEP {
                "depends_on_task_id is required"
            } else {
                "other_task_id is required"
            },
        ));
    }
    let msg = if DEP {
        "Failed to add dependency"
    } else {
        "Failed to add relation"
    };
    let edge = Edge::new(id, other, kind, &direction).map_err(|e| error(e, msg))?;
    if !s.store.task_visible(c, other).await {
        return Err(denied());
    }
    let relation_id = s
        .store
        .add_edge(c, &edge, DEP)
        .await
        .map_err(|e| error(e, msg))?;
    if DEP {
        return Ok(json_response(
            StatusCode::OK,
            &v::AddTaskDependencyResponse {
                message: "Dependency added".into(),
            },
        ));
    }
    publish(&s, c, &edge, true).await;
    Ok(json_response(
        StatusCode::OK,
        &v::AddTaskRelationResponse {
            relation_id,
            message: "Relation added".into(),
        },
    ))
}
pub async fn remove<const DEP: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path((raw, target)): Path<(String, String)>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("task_id", &raw)?;
    let other = checks.positive_path_id(
        if DEP {
            "depends_on_task_id"
        } else {
            "relation_id"
        },
        &target,
    )?;
    checks.finish()?;
    let c = writer(&s, &u, id, DEP).await?;
    if DEP {
        s.store
            .remove_dependency(c.business, id, other)
            .await
            .map_err(|_| failure("Failed to remove dependency"))?;
        return Ok(json_response(
            StatusCode::OK,
            &v::RemoveTaskDependencyResponse {
                message: "Dependency removed".into(),
            },
        ));
    }
    let edge = s
        .store
        .remove_edge(c.business, id, other)
        .await
        .map_err(|e| error(e, "Failed to remove relation"))?;
    publish(&s, c, &edge, false).await;
    Ok(json_response(
        StatusCode::OK,
        &v::RemoveTaskRelationResponse {
            message: "Relation removed".into(),
        },
    ))
}
pub async fn list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("task_id", &raw)?;
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:tasks:view").await?;
    if !s.store.task_visible(c, id).await {
        return Err(denied());
    }
    let mut groups = GROUPS.map(|(kind, direction, label)| v::TaskRelationGroup {
        r#type: kind.into(),
        direction: direction.into(),
        relation: label.into(),
        tasks: vec![],
    });
    for (e, mut task) in s
        .store
        .relations(c.business, id)
        .await
        .map_err(|_| failure("Failed to list relations"))?
    {
        let Some(slot) = e.group(id) else { continue };
        if !s.store.task_visible(c, task.task_id).await {
            continue;
        }
        if let Some(user) = task.assignee_id {
            let (name, _) = s
                .identity
                .member_contact(c.business, user)
                .await
                .map_err(|_| failure("Failed to list relations"))?
                .unwrap_or_default();
            task.assignee_initials = task_initials(&name);
            task.assignee_name = name;
        }
        groups[slot].tasks.push(task);
    }
    Ok(json_response(
        StatusCode::OK,
        &v::ListTaskRelationsResponse {
            groups: groups.into_iter().filter(|g| !g.tasks.is_empty()).collect(),
        },
    ))
}
