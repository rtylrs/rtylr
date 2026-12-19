use super::*;
use crate::bank::*;
use onion_platform::{
    authorization::APP_FINANCE,
    http::{first_query_value, parse_query_i32},
};
use voxie_contracts::contracts::common::pagination::v1::types::PaginationResponse;
pub async fn list(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let page = parse_query_i32(q, "page")?.max(1);
    let limit = parse_query_i32(q, "limit")?;
    let limit = if limit < 1 { 100 } else { limit.min(500) };
    let f = ListBankAccountsRequest {
        page,
        limit,
        sort_by: first_query_value(q, "sort_by").unwrap_or_default(),
        sort_dir: first_query_value(q, "sort_dir").unwrap_or_default(),
    };
    let b = business(&s, &u).await?;
    let (accounts, total) = s
        .store
        .banks(b, &f)
        .await
        .map_err(|e| failure(e, "list bank accounts"))?;
    let total_pages = total / limit + i32::from(total % limit != 0);
    let pagination = Some(Box::new(PaginationResponse {
        page,
        limit,
        total,
        total_pages,
        has_next: page < total_pages,
        has_prev: page > 1,
    }));
    Ok(json_response(
        StatusCode::OK,
        &ListBankAccountsResponse {
            accounts,
            pagination,
        },
    ))
}
pub async fn detail(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    c.finish()?;
    let b = business(&s, &u).await?;
    let account = s.store.bank(b, id).await.map_err(|e| match e {
        sqlx::Error::RowNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Bank account not found")
        }
        _ => failure(e, "get bank account"),
    })?;
    Ok(json_response(
        StatusCode::OK,
        &GetBankAccountResponse {
            account: Some(Box::new(account)),
        },
    ))
}
pub async fn create(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateBankAccountRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required("name", &f.name);
    c.required("account_type", &f.account_type);
    c.required_nonnegative("balance", f.balance);
    c.required("currency", &f.currency);
    c.finish()?;
    let b = business(&s, &u).await?;
    if !u.has_any_app_scope(APP_FINANCE)
        || !u.has_app_permission(APP_FINANCE, "finance:bank_feeds:manage")
    {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        ));
    }
    let (mut account, cents) = crate::domain::bank_input(f)
        .map_err(|msg| onekit_error_response(StatusCode::BAD_REQUEST, &msg))?;
    account.id = s
        .store
        .add_bank(b, &account, cents)
        .await
        .map_err(|e| failure(e, "create bank account"))?;
    s.backplane
        .invalidate(&[format!("cache:bank_accounts:{b}:*")])
        .await;
    let account = s.store.bank(b, account.id).await.unwrap_or(account);
    Ok(json_response(
        StatusCode::OK,
        &CreateBankAccountResponse {
            account: Some(Box::new(account)),
        },
    ))
}
