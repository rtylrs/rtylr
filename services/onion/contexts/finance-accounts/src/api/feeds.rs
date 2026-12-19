use super::*;
use crate::{
    domain::feeds::{Imported, MatchError},
    reconciliation::*,
};
use onion_platform::{
    authorization::APP_FINANCE,
    http::{parse_query_i32, validation_error_response},
};
const MANAGE: &str = "finance:reconciliation:manage";
fn permission(u: &AuthUser, keys: &[&str]) -> Result<(), Response> {
    if keys
        .iter()
        .any(|key| u.has_app_permission(APP_FINANCE, key))
    {
        Ok(())
    } else {
        Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        ))
    }
}
fn bad(msg: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, msg)
}
pub async fn list(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    permission(&u, &["finance:bank_feeds:view"])?;
    let b = business(&s, &u).await?;
    let q = q.as_deref();
    let account = parse_query_i64(q, "bank_account_id")?;
    let alias = parse_query_i64(q, "account_id")?;
    let limit = parse_query_i32(q, "limit")?;
    let limit = if limit <= 0 { 20 } else { limit.min(100) };
    let offset = parse_query_i32(q, "offset")?.max(0);
    if account != 0 && alias != 0 && account != alias {
        return Err(bad(
            "account_id and bank_account_id must match when both are provided",
        ));
    }
    let account = if account == 0 { alias } else { account };
    if account < 0 {
        return Err(bad("bank_account_id must be positive"));
    }
    let mut page = s
        .store
        .feeds(b, account, limit, offset)
        .await
        .map_err(|e| match e {
            sqlx::Error::RowNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Bank account not found")
            }
            _ => failure(e, "list bank feed transactions"),
        })?;
    if !u.has_app_permission(APP_FINANCE, "finance:bank_feeds:sensitive_view") {
        for txn in &mut page.transactions {
            txn.redact()
        }
    }
    Ok(json_response(StatusCode::OK, &page))
}
pub async fn sync(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    permission(&u, &["finance:bank_feeds:sync", MANAGE])?;
    let b = business(&s, &u).await?;
    let imported = s
        .store
        .import(b)
        .await
        .map_err(|e| failure(e, "sync bank feeds"))?;
    s.backplane
        .invalidate(&[
            format!("cache:finance_bank_feeds:{b}:*"),
            format!("cache:bank_accounts:{b}:*"),
        ])
        .await;
    Ok(json_response(StatusCode::OK, &Imported { imported }))
}
pub async fn overview(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    permission(&u, &["finance:reconciliation:view", MANAGE])?;
    let b = business(&s, &u).await?;
    let overview = s
        .store
        .overview(b)
        .await
        .map_err(|e| failure(e, "load reconciliation overview"))?;
    Ok(json_response(StatusCode::OK, &overview))
}
pub async fn reconcile(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: MatchRequest = contract_body(req).await?;
    let mut errors = vec![];
    if f.bank_feed_id.is_none() {
        errors.push("bank_feed_id is required".into())
    }
    if f.target_type.is_empty() {
        errors.push("target_type is required".into())
    }
    if f.target_id.is_none() {
        errors.push("target_id is required".into())
    }
    if !errors.is_empty() {
        return Err(validation_error_response(errors));
    }
    let feed = f
        .bank_feed_id
        .filter(|v| *v > 0)
        .ok_or_else(|| bad("bank_feed_id is required"))?;
    if !matches!(f.target_type.as_str(), "invoice" | "expense") {
        return Err(bad("target_type must be 'invoice' or 'expense'"));
    }
    let target = f
        .target_id
        .filter(|v| *v > 0)
        .ok_or_else(|| bad("target_id is required"))?;
    permission(&u, &[MANAGE])?;
    let b = business(&s, &u).await?;
    let id = s
        .store
        .reconcile(b, u.user_id, feed, &f.target_type, target)
        .await
        .map_err(|e| match e {
            MatchError::Feed => {
                onekit_error_response(StatusCode::NOT_FOUND, "Bank feed transaction not found")
            }
            MatchError::Target => {
                onekit_error_response(StatusCode::NOT_FOUND, "Reconciliation target not found")
            }
            MatchError::Conflict => onekit_error_response(
                StatusCode::CONFLICT,
                "Bank feed transaction is already matched",
            ),
            MatchError::Storage => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create reconciliation match",
            ),
        })?;
    s.backplane
        .invalidate(&[format!("cache:finance_bank_feeds:{b}:*")])
        .await;
    Ok(json_response(
        StatusCode::OK,
        &MatchResponse {
            id,
            message: "Reconciliation match recorded".into(),
        },
    ))
}
