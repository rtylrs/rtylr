use super::*;
use crate::domain::Ranking;
use onion_platform::http::parse_query_i32;
use voxie_contracts::contracts::insights::customer::v1::types::*;
const VIEW: &str = "insights:customers:view";
fn window(q: Option<&str>) -> Result<onion_finance_reports::domain::Range, Response> {
    let raw = first_query_value(q, "period").unwrap_or_default();
    period(&raw, chrono::Utc::now().date_naive(), false)
        .ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid period"))
}
pub async fn cohort<const CHURN: bool>(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let r = window(q.as_deref())?;
    let fail = || {
        failure(if CHURN {
            "Failed to load churn analysis"
        } else {
            "Failed to load customer analytics"
        })
    };
    let (active, lapsed) = s.store.buyers(b, &r).await.map_err(|_| fail())?;
    let pct = |n: i64| {
        if active + lapsed == 0 {
            0.
        } else {
            n as f64 / (active + lapsed) as f64 * 100.
        }
    };
    let churn_rate = pct(lapsed);
    if CHURN {
        let analysis = ChurnAnalysis {
            churn_rate,
            churned_count: lapsed as i32,
            ..Default::default()
        };
        Ok(json_response(
            StatusCode::OK,
            &GetChurnAnalysisResponse {
                analysis: Some(Box::new(analysis)),
            },
        ))
    } else {
        let (total, new) = s.store.customers(b, &r).await.map_err(|_| fail())?;
        let analytics = CustomerAnalytics {
            total: total as i32,
            new_this_period: new as i32,
            retention_rate: pct(active),
            churn_rate,
            ..Default::default()
        };
        Ok(json_response(
            StatusCode::OK,
            &GetCustomerAnalyticsResponse {
                analytics: Some(Box::new(analytics)),
            },
        ))
    }
}
pub async fn ltv(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let analysis = s
        .store
        .ltv(b)
        .await
        .map_err(|_| failure("Failed to load LTV analysis"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetLTVAnalysisResponse {
            analysis: Some(Box::new(analysis)),
        },
    ))
}
pub async fn top(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let page = parse_query_i32(q, "page")?;
    let limit = parse_query_i32(q, "limit")?;
    let b = business(&s, &u, VIEW).await?;
    let range = window(q)?;
    let value = |key| first_query_value(q, key).unwrap_or_default();
    let ranking = Ranking::new(page, limit, &value("sort_by"), &value("sort_dir"))
        .map_err(|m| onekit_error_response(StatusCode::BAD_REQUEST, &m))?;
    let result = s
        .store
        .top(b, range, ranking)
        .await
        .map_err(|_| failure("Failed to load top customers"))?;
    Ok(json_response(StatusCode::OK, &result))
}
