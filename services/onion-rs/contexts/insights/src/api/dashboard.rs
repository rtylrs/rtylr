use super::*;
const VIEW: &str = "insights:dashboard:view";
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
