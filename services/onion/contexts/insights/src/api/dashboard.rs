use super::*;
const VIEW: &str = "insights:dashboard:view";
pub async fn projects(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .projects(b, u.user_id)
        .await
        .map_err(|_| failure("Failed to load projects"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn project(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    axum::extract::Path(raw): axum::extract::Path<String>,
) -> Result<Response, Response> {
    use onion_platform::authorization::{APP_FINANCE, APP_FLOW};
    let mut checks = onion_platform::http::ContractChecks::default();
    let id = checks.positive_path_id("project_id", &raw)?;
    checks.finish()?;
    let b = business(&s, &u, VIEW).await?;
    let bypass = u.effective_access.as_ref().is_some_and(|a| {
        a.is_owner
            || a.is_admin
            || a.apps.iter().any(|app| {
                app.app_id == APP_FLOW && app.permissions.iter().any(|v| v == "flow:team:manage")
            })
    });
    let finance = u.has_app_permission(APP_FINANCE, "finance:invoices:view");
    let result = s
        .store
        .project_dashboard(
            b,
            u.user_id,
            id,
            bypass,
            finance,
            chrono::Utc::now().naive_utc(),
        )
        .await
        .map_err(|_| failure("Failed to load project dashboard"))?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Project not found"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn summary(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .summary(b, chrono::Utc::now().naive_utc())
        .await
        .map_err(|_| failure("Failed to load insights dashboard"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn sales(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .sales(b, chrono::Utc::now().naive_utc())
        .await
        .map_err(|_| failure("Failed to load sales summary"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn delivery(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .delivery(b)
        .await
        .map_err(|_| failure("Failed to load Flow insights"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn roadmap(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .roadmap(b)
        .await
        .map_err(|_| failure("Failed to load Flow roadmap"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn workload(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .workload(b)
        .await
        .map_err(|_| failure("Failed to load Flow workload"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn hours(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .hours(b, chrono::Utc::now().naive_utc())
        .await
        .map_err(|_| failure("Failed to load hours summary"))?;
    Ok(json_response(StatusCode::OK, &result))
}
