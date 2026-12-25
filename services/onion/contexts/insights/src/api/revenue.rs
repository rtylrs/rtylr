use super::*;
use onion_platform::http::ContractChecks;
const VIEW: &str = "insights:dashboard:view";
fn range(raw: &str) -> Result<onion_finance_reports::domain::Range, Response> {
    period(raw, chrono::Utc::now().date_naive(), false)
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
        .overview(b, range(&raw)?)
        .await
        .map_err(|_| failure("Failed to load revenue overview"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn apps(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .apps(b, chrono::Utc::now().naive_utc())
        .await
        .map_err(|_| failure("Failed to load revenue by app"))?;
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
        .compare(b, range(&raw)?, annual, raw)
        .await
        .map_err(|_| failure("Failed to load revenue comparison"))?;
    Ok(json_response(StatusCode::OK, &result))
}
