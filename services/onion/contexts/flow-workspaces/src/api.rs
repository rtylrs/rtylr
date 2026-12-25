use crate::{
    application::Workspaces,
    domain::{role, Change, Page, MAX_COLOR_CHARS},
    wire::*,
};
use axum::{
    extract::{Path, RawQuery, Request, State},
    http::StatusCode,
    response::Response,
    routing::{get, put},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::{APP_CRM, APP_FLOW},
    http::{
        contract_body, first_query_value, json_response, onekit_error_response, parse_query_i32,
        parse_query_i64, ContractChecks,
    },
};
use std::sync::Arc;
mod activity;
mod attachments;
#[cfg(test)]
mod colors_tests;
mod columns;
mod comments;
mod cycles;
mod dashboard;
mod days;
#[cfg(test)]
mod days_tests;
mod elsewhere;
#[cfg(test)]
mod elsewhere_tests;
mod fields;
#[cfg(test)]
mod follow_ups_tests;
mod follows;
mod github;
mod github_webhook;
mod hierarchy;
mod insights;
mod labels;
mod links;
mod logs;
#[cfg(test)]
mod logs_tests;
mod milestones;
mod project_members;
mod projects;
mod relations;
mod releases;
mod statuses;
pub(crate) mod task_create;
mod task_search;
mod task_templates;
mod view_settings;
#[cfg(test)]
mod view_settings_tests;
mod views;
mod work_types;
pub fn router(s: Arc<Workspaces>) -> Router {
    Router::new()
        .route(
            "/flow/cycle/v1/cycles",
            get(cycles::legacy_list).post(cycles::legacy_create),
        )
        .route("/flow/cycle/v1/cycles/{id}", put(cycles::legacy_update))
        .route(
            "/flow/cycle/v2/cycles",
            get(cycles::list).post(cycles::create),
        )
        .route("/flow/cycle/v2/cycles/tasks/order", put(cycles::move_task))
        .route(
            "/flow/cycle/v2/cycles/{id}",
            get(cycles::detail)
                .put(cycles::update)
                .delete(cycles::delete),
        )
        .route(
            "/flow/cycle/v2/cycles/{id}/start",
            axum::routing::post(cycles::start),
        )
        .route(
            "/flow/cycle/v2/cycles/{id}/unfinished-tasks",
            get(cycles::unfinished),
        )
        .route(
            "/flow/cycle/v2/cycles/{id}/complete",
            axum::routing::post(cycles::complete),
        )
        .route("/flow/cycle/v2/cycles/{id}/capacity", get(cycles::capacity))
        .route("/flow/insights/v1/overview", get(insights::legacy_overview))
        .route(
            "/flow/insights/v1/team/workload",
            get(insights::legacy_workload),
        )
        .route("/flow/insights/v1/roadmap", get(insights::legacy_roadmap))
        .route("/flow/insights/v2/overview", get(insights::overview))
        .route("/flow/insights/v2/team/workload", get(insights::workload))
        .route("/flow/insights/v2/roadmap", get(insights::roadmap))
        .route(
            "/flow/github/webhook",
            axum::routing::post(github_webhook::webhook),
        )
        .route(
            "/flow/github/v2/connection",
            get(github::connection).delete(github::disconnect),
        )
        .route(
            "/flow/github/v2/install",
            axum::routing::post(github::start_install),
        )
        .route(
            "/flow/github/v2/install/complete",
            axum::routing::post(github::complete_install),
        )
        .route("/flow/github/v2/repositories", get(github::repositories))
        .route(
            "/flow/github/v2/project-repositories",
            get(github::project_repositories).put(github::set_project_repositories),
        )
        .route(
            "/flow/github/v2/link",
            get(github::my_link)
                .post(github::start_link)
                .delete(github::unlink),
        )
        .route(
            "/flow/github/v2/link/complete",
            axum::routing::post(github::complete_link),
        )
        .route(
            "/flow/github/v2/tasks/{task_id}/pull-requests",
            get(github::task_pull_requests),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/duplicate",
            axum::routing::post(task_create::duplicate),
        )
        .route(
            "/flow/task/v2/tasks/import",
            axum::routing::post(task_create::import),
        )
        .route(
            "/flow/task/v2/tasks",
            get(task_search::business_list).post(task_create::create),
        )
        .route(
            "/flow/task/v1/tasks",
            get(task_search::list).post(task_create::legacy),
        )
        .route(
            "/flow/task/v1/tasks/subtasks",
            axum::routing::post(task_create::subtask::<false>),
        )
        .route(
            "/flow/task/v2/tasks/subtasks",
            axum::routing::post(task_create::subtask::<true>),
        )
        .route(
            "/flow/task/v1/tasks/{task_id}/status",
            axum::routing::patch(statuses::legacy::<false>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/status",
            axum::routing::patch(statuses::legacy::<true>),
        )
        .route(
            "/flow/task/v1/tasks/{task_id}",
            get(hierarchy::detail::<false>)
                .put(task_create::update::<false>)
                .delete(hierarchy::delete::<false>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}",
            get(hierarchy::detail::<true>)
                .put(task_create::update::<true>)
                .delete(hierarchy::delete::<true>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/business",
            get(elsewhere::task),
        )
        .route(
            "/flow/project/v2/projects/{id}/business",
            get(elsewhere::project),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/parent",
            axum::routing::patch(hierarchy::parent),
        )
        .route("/flow/task/v2/tasks/field-values", put(fields::values))
        .route(
            "/flow/task/v1/tasks/search",
            get(task_search::search::<false>),
        )
        .route(
            "/flow/task/v2/tasks/search",
            get(task_search::search::<true>),
        )
        .route(
            "/flow/task/v1/tasks/{task_id}/subtasks",
            get(hierarchy::subtasks::<false>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/subtasks",
            get(hierarchy::subtasks::<true>),
        )
        .route(
            "/flow/task/v1/tasks/my-project",
            get(projects::mine::<false>),
        )
        .route(
            "/flow/task/v2/tasks/my-project",
            get(projects::mine::<true>),
        )
        .route("/flow/task/v2/tasks/epic-rollups", get(hierarchy::rollups))
        .route(
            "/flow/task/v1/tasks/{task_id}/dependencies",
            axum::routing::post(relations::add::<true>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/dependencies",
            axum::routing::post(relations::add::<true>),
        )
        .route(
            "/flow/task/v1/tasks/{task_id}/dependencies/{depends_on_task_id}",
            axum::routing::delete(relations::remove::<true>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/dependencies/{depends_on_task_id}",
            axum::routing::delete(relations::remove::<true>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/relations",
            get(relations::list).post(relations::add::<false>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/relations/{relation_id}",
            axum::routing::delete(relations::remove::<false>),
        )
        .route(
            "/flow/task/v2/tasks/templates",
            get(task_templates::list).put(task_templates::set),
        )
        .route(
            "/flow/project/v2/projects/purged/{id}",
            axum::routing::delete(projects::purge),
        )
        .route(
            "/flow/project/v2/projects/{id}/releases",
            get(releases::list),
        )
        .route(
            "/flow/project/v2/projects/releases",
            axum::routing::post(releases::create),
        )
        .route(
            "/flow/project/v2/projects/releases/{id}",
            axum::routing::delete(releases::undo),
        )
        .route(
            "/flow/project/v2/projects/releases/{id}/changelog",
            get(releases::read).put(releases::save),
        )
        .route(
            "/flow/project/v2/projects/releases/{id}/internal",
            put(releases::internal),
        )
        .route(
            "/flow/project/v1/projects/move",
            put(project_members::move_project),
        )
        .route(
            "/flow/project/v1/projects/members/invite",
            axum::routing::post(project_members::invite),
        )
        .route(
            "/flow/project/v2/projects/members/invite",
            axum::routing::post(project_members::invite),
        )
        .route(
            "/flow/project/v1/projects/members",
            get(project_members::list::<false>)
                .post(project_members::add)
                .delete(project_members::remove),
        )
        .route(
            "/flow/project/v2/projects/members",
            get(project_members::list::<true>)
                .post(project_members::add)
                .delete(project_members::remove),
        )
        .route(
            "/flow/project/v1/projects/members/role",
            put(project_members::update),
        )
        .route(
            "/flow/project/v2/projects/members/role",
            put(project_members::update),
        )
        .route(
            "/flow/project/v1/projects/transfer",
            put(project_members::transfer),
        )
        .route(
            "/flow/project/v2/projects/transfer",
            put(project_members::transfer),
        )
        .route(
            "/flow/project/v1/projects/columns/move",
            put(columns::move_task::<false>),
        )
        .route(
            "/flow/project/v2/projects/columns/move",
            put(columns::move_task::<true>),
        )
        .route(
            "/flow/project/v1/projects/columns",
            get(columns::list::<false>).post(columns::create::<false>),
        )
        .route(
            "/flow/project/v2/projects/columns",
            get(columns::list::<true>).post(columns::create::<true>),
        )
        .route(
            "/flow/project/v1/projects/columns/{id}",
            put(columns::update::<false>).delete(columns::delete::<false>),
        )
        .route(
            "/flow/project/v2/projects/columns/{id}",
            put(columns::update::<true>).delete(columns::delete::<true>),
        )
        .route(
            "/flow/project/v1/projects/{id}/labour-cost",
            get(projects::labour),
        )
        .route(
            "/flow/project/v2/projects/{id}/labour-cost",
            get(projects::labour),
        )
        .route(
            "/flow/project/v2/projects",
            get(projects::list::<false>).post(projects::create::<true>),
        )
        .route(
            "/flow/project/v1/projects",
            get(projects::legacy_list).post(projects::create::<false>),
        )
        .route(
            "/flow/project/v2/projects/archived",
            get(projects::list::<true>),
        )
        .route(
            "/flow/project/v2/projects/{id}",
            get(projects::detail)
                .delete(projects::archive::<true>)
                .put(projects::update::<true>),
        )
        .route(
            "/flow/project/v1/projects/{id}",
            axum::routing::delete(projects::archive::<false>).put(projects::update::<false>),
        )
        .route(
            "/flow/project/v2/projects/{id}/view-settings/{view}",
            get(view_settings::get).put(view_settings::save),
        )
        .route(
            "/flow/project/v2/projects/archived/restore",
            put(projects::restore),
        )
        .route(
            "/flow/project/v2/projects/visibility",
            put(projects::visibility),
        )
        .route(
            "/flow/project/v2/projects/developer-mode",
            put(projects::developer),
        )
        .route(
            "/flow/project/v2/projects/points-scale",
            put(projects::points),
        )
        .route(
            "/flow/task/v1/tasks/{task_id}/comments",
            axum::routing::post(comments::add),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/comments",
            axum::routing::post(comments::add),
        )
        .route(
            "/flow/task/v1/tasks/comments/{id}",
            axum::routing::delete(comments::delete),
        )
        .route(
            "/flow/task/v2/tasks/comments/{id}",
            put(comments::update).delete(comments::delete),
        )
        .route(
            "/flow/task/v2/follows/tasks/{task_id}",
            get(follows::read).put(follows::write),
        )
        .route(
            "/flow/task/v2/mention-groups/tasks/{task_id}",
            get(follows::groups),
        )
        .route("/flow/task/v2/tasks/{task_id}/links", get(links::list))
        .route(
            "/flow/task/v2/tasks/links",
            axum::routing::post(links::create),
        )
        .route(
            "/flow/task/v2/tasks/links/{id}",
            axum::routing::delete(links::delete),
        )
        .route(
            "/flow/task/v1/tasks/{task_id}/activity",
            get(activity::list::<false>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/activity",
            get(activity::list::<true>),
        )
        .route(
            "/flow/task/v1/tasks/attachments",
            axum::routing::post(attachments::create),
        )
        .route(
            "/flow/task/v2/tasks/attachments",
            axum::routing::post(attachments::create),
        )
        .route(
            "/flow/task/v1/tasks/{task_id}/attachments",
            get(attachments::list::<false>),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/attachments",
            get(attachments::list::<true>),
        )
        .route(
            "/flow/task/v1/tasks/attachments/{id}",
            axum::routing::delete(attachments::delete),
        )
        .route(
            "/flow/task/v2/tasks/attachments/{id}",
            axum::routing::delete(attachments::delete),
        )
        .route(
            "/flow/task/v1/tasks/{task_id}/time-logs",
            get(logs::list::<false>).post(logs::create),
        )
        .route(
            "/flow/task/v2/tasks/{task_id}/time-logs",
            get(logs::list::<true>).post(logs::create),
        )
        .route(
            "/flow/task/v1/tasks/time-logs/{id}",
            axum::routing::delete(logs::delete),
        )
        .route(
            "/flow/task/v2/tasks/time-logs/{id}",
            axum::routing::delete(logs::delete),
        )
        .route("/flow/task/v1/tasks/my", get(dashboard::assigned))
        .route("/flow/task/v2/tasks/my", get(dashboard::assigned_v2))
        .route(
            "/flow/dashboard/v1/dashboard",
            get(dashboard::get_dashboard::<false>),
        )
        .route(
            "/flow/dashboard/v2/dashboard",
            get(dashboard::get_dashboard::<true>),
        )
        .route(
            "/flow/field/v2/fields",
            get(fields::list).post(fields::create),
        )
        .route("/flow/field/v2/fields/order", put(fields::order))
        .route(
            "/flow/field/v2/fields/{id}",
            put(fields::update).delete(fields::delete),
        )
        .route(
            "/flow/milestone/v1/milestones",
            get(milestones::list::<false>).post(milestones::create::<false>),
        )
        .route(
            "/flow/milestone/v2/milestones",
            get(milestones::list::<true>).post(milestones::create::<true>),
        )
        .route(
            "/flow/milestone/v1/milestones/{id}",
            put(milestones::update::<false>),
        )
        .route(
            "/flow/milestone/v2/milestones/{id}",
            put(milestones::update::<true>).delete(milestones::delete),
        )
        .route(
            "/flow/status/v2/status-template",
            get(statuses::template).put(statuses::replace),
        )
        .route(
            "/flow/status/v2/statuses",
            get(statuses::list).post(statuses::create),
        )
        .route("/flow/status/v2/statuses/order", put(statuses::order))
        .route(
            "/flow/status/v2/statuses/{id}",
            put(statuses::update).delete(statuses::delete),
        )
        .route("/flow/status/v2/tasks/status", put(statuses::set))
        .route(
            "/flow/view/v1/views",
            get(views::list::<false>).post(views::create::<false>),
        )
        .route(
            "/flow/view/v2/views",
            get(views::list::<true>).post(views::create::<true>),
        )
        .route(
            "/flow/view/v1/views/{id}",
            put(views::update::<false>).delete(views::delete::<false>),
        )
        .route(
            "/flow/view/v2/views/{id}",
            put(views::update::<true>).delete(views::delete::<true>),
        )
        .route("/flow/time/v1/work-days/team", get(days::team::<false>))
        .route("/flow/time/v2/work-days/team", get(days::team::<true>))
        .route("/flow/time/v2/work-days/planned", get(days::planned))
        .route(
            "/flow/time/v1/work-days/{work_day_id}/lines",
            axum::routing::post(days::add),
        )
        .route(
            "/flow/time/v2/work-days/{work_day_id}/lines",
            axum::routing::post(days::add),
        )
        .route(
            "/flow/time/v1/work-days/lines/{id}",
            axum::routing::patch(days::edit).delete(days::remove),
        )
        .route(
            "/flow/time/v2/work-days/lines/{id}",
            axum::routing::patch(days::edit).delete(days::remove),
        )
        .route(
            "/flow/time/v1/work-days",
            get(days::read::<false>).put(days::save::<false>),
        )
        .route(
            "/flow/time/v2/work-days",
            get(days::read::<true>).put(days::save::<true>),
        )
        .route("/flow/time/v1/work-days/range", get(days::range::<false>))
        .route("/flow/time/v2/work-days/range", get(days::range::<true>))
        .route(
            "/flow/time/v1/work-types",
            get(work_types::list::<false>).post(work_types::create::<false>),
        )
        .route(
            "/flow/time/v2/work-types",
            get(work_types::list::<true>).post(work_types::create::<true>),
        )
        .route(
            "/flow/time/v1/work-types/{id}",
            put(work_types::update::<false>).delete(work_types::archive),
        )
        .route(
            "/flow/time/v2/work-types/{id}",
            put(work_types::update::<true>).delete(work_types::archive),
        )
        .route("/flow/presence/today", get(presence))
        .route("/flow/profile/v1/profile/{user_id}", get(profile))
        .route("/flow/label/v1/tasks/labels", put(labels::set::<false>))
        .route("/flow/label/v2/tasks/labels", put(labels::set::<true>))
        .route(
            "/flow/label/v1/labels",
            get(labels::list::<false>).post(labels::create::<false>),
        )
        .route(
            "/flow/label/v2/labels",
            get(labels::list::<true>).post(labels::create::<true>),
        )
        .route(
            "/flow/label/v1/labels/{id}",
            put(labels::update::<false>).delete(labels::delete::<false>),
        )
        .route(
            "/flow/label/v2/labels/{id}",
            put(labels::update::<true>).delete(labels::delete::<true>),
        )
        .route("/flow/workspace/v1/workspaces", get(list).post(create))
        .route(
            "/flow/workspace/v1/workspaces/{id}",
            put(update).delete(delete),
        )
        .route(
            "/flow/workspace/v1/workspaces/members",
            get(retired).post(add).delete(remove),
        )
        .route(
            "/flow/workspace/v1/workspaces/members/role",
            put(update_role),
        )
        .with_state(s)
}
fn denied() -> Response {
    onekit_error_response(
        StatusCode::FORBIDDEN,
        "You don't have permission to access this resource",
    )
}
async fn presence(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u).await?;
    let today = chrono::Utc::now().date_naive().to_string();
    let result = s
        .store
        .presence(b, u.user_id, &today)
        .await
        .map_err(|_| failure("Failed to load presence"))?
        .ok_or_else(denied)?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn profile(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::flow::profile::v1::types::*;
    let mut c = ContractChecks::default();
    let user_id = c.positive_path_id("user_id", &raw)?;
    c.finish()?;
    let b = business(&s, &u).await?;
    let (name, email) = s
        .store
        .contact(b, user_id)
        .await
        .map_err(|_| failure("Failed to load profile"))?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Profile not found"))?;
    let public_projects = s
        .store
        .public_projects(b, user_id)
        .await
        .map_err(|_| failure("Failed to load profile"))?;
    let profile = Profile {
        user_id,
        initials: crate::domain::initials(&name),
        name,
        email,
        public_projects,
        ..Default::default()
    };
    Ok(json_response(
        StatusCode::OK,
        &GetProfileResponse {
            profile: Some(Box::new(profile)),
        },
    ))
}
fn failure(message: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message)
}
async fn business(s: &Workspaces, u: &AuthUser) -> Result<i64, Response> {
    s.identity
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
fn page(q: Option<&str>) -> Result<Page, Response> {
    Ok(Page::new(
        parse_query_i32(q, "page")?,
        parse_query_i32(q, "limit")?,
    ))
}
fn color_fits(c: &mut ContractChecks, color: &str) {
    c.max_chars("color", color, MAX_COLOR_CHARS)
}
fn fields(name: &str, description: &str, icon: &str, color: &str) -> ContractChecks {
    let mut c = ContractChecks::default();
    for (k, v) in [
        ("name", name),
        ("description", description),
        ("icon", icon),
        ("color", color),
    ] {
        c.required(k, v)
    }
    color_fits(&mut c, color);
    c
}
async fn list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let p = page(q.as_deref())?;
    let b = business(&s, &u).await?;
    let result = s
        .store
        .list(b, p)
        .await
        .map_err(|_| failure("Failed to list workspaces"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateWorkspaceRequest = contract_body(req).await?;
    fields(&f.name, &f.description, &f.icon, &f.color).finish()?;
    let b = business(&s, &u).await?;
    let result = s.store.create(b, u.user_id, f).await;
    s.invalidate(b).await;
    let w = result.map_err(|_| failure("Failed to create workspace"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreateWorkspaceResponse {
            workspace: Some(Box::new(w)),
        },
    ))
}
async fn update(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    let f: Option<UpdateWorkspaceBody> = contract_body(req).await?;
    if let Some(v) = &f {
        c.nested("body", fields(&v.name, &v.description, &v.icon, &v.color))
    }
    c.finish()?;
    let b = business(&s, &u).await?;
    if !s.admin(b, id, &u).await {
        return Err(denied());
    }
    let result = s.store.update(b, id, f.unwrap_or_default()).await;
    s.invalidate(b).await;
    result.map_err(|_| failure("Failed to update workspace"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateWorkspaceResponse {
            message: "Workspace updated successfully".into(),
        },
    ))
}
async fn delete(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    c.finish()?;
    let b = business(&s, &u).await?;
    if !s.admin(b, id, &u).await {
        return Err(denied());
    }
    let result = s.store.delete(b, id).await;
    s.invalidate(b).await;
    result.map_err(|_| failure("Failed to delete workspace"))?;
    Ok(json_response(
        StatusCode::OK,
        &DeleteWorkspaceResponse {
            message: "Workspace deleted successfully".into(),
        },
    ))
}
fn optional(q: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    first_query_value(q, key)
        .map(|_| parse_query_i64(q, key))
        .transpose()
}
async fn retired(RawQuery(q): RawQuery) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    c.required_positive("workspace_id", optional(q.as_deref(), "workspace_id")?);
    page(q.as_deref())?;
    c.finish()?;
    Err(onekit_error_response(
        StatusCode::GONE,
        "Workspace member listing is retired; use project members",
    ))
}
async fn add(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: AddWorkspaceMemberRequest = contract_body(req).await?;
    member(&s, &u, f.workspace_id, f.user_id, Some(&f.role), false).await
}
async fn update_role(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: UpdateWorkspaceMemberRoleRequest = contract_body(req).await?;
    member(&s, &u, f.workspace_id, f.user_id, Some(&f.role), true).await
}
async fn remove(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    member(
        &s,
        &u,
        optional(q.as_deref(), "workspace_id")?,
        optional(q.as_deref(), "user_id")?,
        None,
        false,
    )
    .await
}
async fn member(
    s: &Workspaces,
    u: &AuthUser,
    id: Option<i64>,
    user: Option<i64>,
    raw: Option<&str>,
    update: bool,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    c.required_positive("workspace_id", id);
    c.required_positive("user_id", user);
    if let Some(r) = raw {
        c.required("role", r)
    }
    c.finish()?;
    let permission = if update {
        "flow:managers:manage"
    } else {
        "flow:team:manage"
    };
    if !u.has_app_permission(APP_FLOW, permission) || !u.has_any_app_scope(APP_FLOW) {
        return Err(denied());
    }
    let b = business(s, u).await?;
    let (id, user) = (id.unwrap_or_default(), user.unwrap_or_default());
    let invalid = || {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "role must be admin, member, or viewer",
        )
    };
    let canonical = raw.and_then(role);
    if update && canonical.is_none() {
        return Err(invalid());
    }
    if !s.admin(b, id, u).await {
        return Err(denied());
    }
    let (op, message) = match (raw, canonical) {
        (None, _) => (Change::Remove, "Failed to remove workspace member"),
        (_, Some(r)) if update => (Change::Update(r), "Failed to update role"),
        (_, Some(r)) => {
            match s.identity.effective_access(b, user).await {
                Err(e) if e == "forbidden" => {
                    return Err(onekit_error_response(
                        StatusCode::NOT_FOUND,
                        "No such person in this business",
                    ))
                }
                Err(_) => return Err(failure("Failed to add workspace member")),
                Ok(_) => {}
            }
            (Change::Add(r), "Failed to add workspace member")
        }
        _ => return Err(invalid()),
    };
    if !s
        .store
        .change(id, user, op)
        .await
        .map_err(|_| failure(message))?
    {
        return Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "That person is not a member",
        ));
    }
    Ok(if raw.is_none() {
        s.backplane
            .publish_as(&format!("user:{user}"), "workspace.evicted", id, u.user_id)
            .await;
        json_response(
            StatusCode::OK,
            &RemoveWorkspaceMemberResponse {
                message: "Member removed successfully".into(),
            },
        )
    } else if update {
        json_response(
            StatusCode::OK,
            &UpdateWorkspaceMemberRoleResponse {
                message: "Role updated".into(),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &AddWorkspaceMemberResponse {
                message: "Member added successfully".into(),
            },
        )
    })
}
