use super::*;
use axum::extract::RawQuery;
use onion_platform::http::parse_query_i64;
#[cfg(test)]
mod tests;

/// The suppliers a new expense or a new bill can name: id and name only, so
/// the caller needs no right in Operations.
pub async fn list(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let page = parse_query_i64(q.as_deref(), "page")?.max(1);
    let size = parse_query_i64(q.as_deref(), "page_size")?;
    let page_size = if size < 1 { 50 } else { size.min(500) };
    let offset = (page - 1).saturating_mul(page_size).min(i32::MAX.into());
    let b = caller_with_any(&s, &u, &[CREATE, MANAGE_BILLS]).await?;
    let (suppliers, has_more) = s
        .store
        .suppliers(b, page_size, offset)
        .await
        .map_err(|_| failed("Failed to list suppliers"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListExpenseSuppliersResponse {
            suppliers,
            page,
            page_size,
            has_more,
        },
    ))
}
