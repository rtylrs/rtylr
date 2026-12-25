use super::*;
use onion_platform::http::ContractChecks;
const VIEW: &str = "insights:dashboard:view";
async fn range(
    s: &Insights,
    b: i64,
    raw: &str,
) -> Result<onion_finance_reports::domain::Range, Response> {
    period(raw, today(s, b).await?, false)
        .ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid period"))
}
pub async fn overview(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let raw = first_query_value(q.as_deref(), "period").unwrap_or_default();
    let result = s
        .store
        .overview(b, range(&s, b, &raw).await?)
        .await
        .map_err(|e| unreadable("Failed to load revenue overview", e))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn apps(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let raw = first_query_value(q.as_deref(), "period").unwrap_or_default();
    let result = s
        .store
        .apps(b, range(&s, b, &raw).await?)
        .await
        .map_err(|e| unreadable("Failed to load revenue by app", e))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn compare(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let compare = first_query_value(q.as_deref(), "compare_to").unwrap_or_default();
    let mut checks = ContractChecks::default();
    checks.required("compare_to", &compare);
    checks.finish()?;
    let b = business(&s, &u, VIEW).await?;
    let annual = match compare.trim() {
        "previous_period" => false,
        "same_period_last_year" => true,
        _ => {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Invalid compare_to",
            ))
        }
    };
    let raw = first_query_value(q.as_deref(), "period").unwrap_or_default();
    let result = s
        .store
        .compare(b, range(&s, b, &raw).await?, annual, raw)
        .await
        .map_err(|e| unreadable("Failed to load revenue comparison", e))?;
    Ok(json_response(StatusCode::OK, &result))
}
