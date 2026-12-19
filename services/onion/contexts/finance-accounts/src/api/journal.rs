use super::*;
use crate::journal::*;
use onion_platform::http::parse_query_i32;
use voxie_contracts::contracts::common::pagination::v1::types::PaginationResponse;
pub async fn list(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let page = parse_query_i32(q.as_deref(), "page")?.max(1);
    let limit = parse_query_i32(q.as_deref(), "limit")?;
    let limit = if limit < 1 { 50 } else { limit };
    let size = limit.min(500);
    let b = business(&s, &u).await?;
    s.sync(b).await;
    let mut entries = s
        .store
        .entries(b, None, size + 1, (page - 1).wrapping_mul(size))
        .await
        .map_err(|e| failure(e, "list journal entries"))?;
    let has_next = entries.len() > size as usize;
    entries.truncate(size as usize);
    let pagination = Some(Box::new(PaginationResponse {
        page,
        limit,
        has_next,
        has_prev: page > 1,
        ..Default::default()
    }));
    Ok(json_response(
        StatusCode::OK,
        &ListJournalEntriesResponse {
            entries,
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
    let entry = s
        .store
        .entries(b, Some(id), 1, 0)
        .await
        .map_err(|e| failure(e, "get journal entry"))?
        .pop()
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Journal entry not found"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetJournalEntryResponse {
            entry: Some(Box::new(entry)),
        },
    ))
}
pub async fn create(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateJournalEntryRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required("date", &f.date);
    c.required("description", &f.description);
    c.min_items("lines", f.lines.len(), 1);
    c.finish()?;
    let b = business(&s, &u).await?;
    let bad = |m: &str| onekit_error_response(StatusCode::BAD_REQUEST, m);
    let date = f.date.trim();
    if date.is_empty() {
        return Err(bad("date is required"));
    }
    if date.len() != 10 || chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
        return Err(bad("date must be in YYYY-MM-DD format"));
    }
    let postings = crate::domain::validate(&f.lines)
        .map_err(|e| bad(&format!("invalid journal entry: {e}")))?;
    let id=s.store.draft(b,u.user_id,date,&f.description,&postings).await.map_err(|e|match e{
        sqlx::Error::RowNotFound=>bad("invalid journal entry: every account_id must belong to the active business chart of accounts"),
        _=>failure(e,"create journal entry")
    })?;
    s.backplane
        .invalidate(&[format!("cache:journal:{b}:*")])
        .await;
    let entry = JournalEntry {
        id,
        date: date.into(),
        description: f.description,
        lines: f.lines,
        status: "draft".into(),
        ..Default::default()
    };
    Ok(json_response(
        StatusCode::OK,
        &CreateJournalEntryResponse {
            entry: Some(Box::new(entry)),
        },
    ))
}
