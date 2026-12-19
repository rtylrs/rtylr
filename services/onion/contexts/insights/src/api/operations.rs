use super::*;
use onion_finance_reports::domain::Range;
const VIEW: &str = "insights:dashboard:view";
async fn window(s: &Insights, u: &AuthUser, q: Option<&str>) -> Result<(i64, Range), Response> {
    let b = business(s, u, VIEW).await?;
    let raw = first_query_value(q, "period").unwrap_or_default();
    let range = period(&raw, chrono::Utc::now().date_naive(), false)
        .ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid period"))?;
    Ok((b, range))
}
pub async fn summary(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .operations(b)
        .await
        .map_err(|_| failure("Failed to load operations summary"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn headcount(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (b, r) = window(&s, &u, q.as_deref()).await?;
    let result = s
        .store
        .headcount(b, r)
        .await
        .map_err(|_| failure("Failed to load headcount metrics"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn shifts(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (b, r) = window(&s, &u, q.as_deref()).await?;
    let result = s
        .store
        .shifts(b, r)
        .await
        .map_err(|_| failure("Failed to load shift metrics"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn leave(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (b, r) = window(&s, &u, q.as_deref()).await?;
    let result = s
        .store
        .leave(b, r)
        .await
        .map_err(|_| failure("Failed to load time-off metrics"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn utilization(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (b, r) = window(&s, &u, q.as_deref()).await?;
    let result = s
        .store
        .utilization(b, r)
        .await
        .map_err(|_| failure("Failed to load utilization metrics"))?;
    Ok(json_response(StatusCode::OK, &result))
}
