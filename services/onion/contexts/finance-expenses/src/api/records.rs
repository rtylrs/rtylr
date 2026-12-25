use super::*;
use crate::domain::{self, Change, Error};
use axum::extract::RawQuery;
use onion_platform::http::parse_query_i64;
#[cfg(test)]
mod supplier_tests;

pub async fn list(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let page = parse_query_i64(q.as_deref(), "page")?.max(1);
    let size = parse_query_i64(q.as_deref(), "page_size")?;
    let page_size = if size < 1 { 50 } else { size.min(500) };
    let offset = (page - 1).saturating_mul(page_size).min(i32::MAX.into());
    let supplier = Some(parse_query_i64(q.as_deref(), "supplier_id")?).filter(|v| *v > 0);
    let b = caller(&s, &u, VIEW).await?;
    let mut expenses = s
        .store
        .list(b, supplier, page_size, offset)
        .await
        .map_err(|_| failed("Failed to list expenses"))?;
    for e in &mut expenses {
        if let Some(url) = s.files.delivery(&s.store.0, b, &e.receipt_url).await {
            e.receipt_url = url
        }
    }
    Ok(json_response(
        StatusCode::OK,
        &ListExpensesResponse {
            page,
            page_size,
            has_more: expenses.len() == page_size as usize,
            expenses,
        },
    ))
}
fn checks(f: &CreateExpenseRequest) -> ContractChecks {
    let mut c = ContractChecks::default();
    c.required_nonnegative("amount", Some(f.amount));
    c.required("currency", &f.currency);
    c.required("description", &f.description);
    c.required("expense_date", &f.expense_date);
    c
}
async fn prepare(
    s: &Expenses,
    b: i64,
    f: &mut CreateExpenseRequest,
    msg: &str,
) -> Result<(), Response> {
    domain::validate(f).map_err(bad)?;
    f.receipt_url = f.receipt_url.trim().into();
    if s.files.is_file(&f.receipt_url) {
        f.receipt_url = s
            .files
            .owned(&s.store.0, b, &f.receipt_url)
            .await
            .map_err(|_| failed("Failed to verify receipt file"))?
            .ok_or_else(|| bad("The receipt file must belong to this business"))?;
    }
    if let Some(id) = f.category_id.filter(|v| *v != 0) {
        s.store.category(b, id).await.map_err(|e| match e {
            CategoryError::Missing => bad("Expense category not found"),
            _ => failed(msg),
        })?;
    }
    if let Some(id) = f.supplier_id.filter(|v| *v != 0) {
        if !s.store.supplier(b, id).await.map_err(|_| failed(msg))? {
            return Err(json_response(
                StatusCode::BAD_REQUEST,
                &serde_json::json!({"code":"expense_supplier_not_found","message":"Supplier not found"}),
            ));
        }
    }
    Ok(())
}
fn error(e: Error, op: &str) -> Response {
    let conflict = |m| onekit_error_response(StatusCode::CONFLICT, m);
    let refusal = |code: &str, message: &str| {
        json_response(
            StatusCode::CONFLICT,
            &serde_json::json!({"code":code,"message":message}),
        )
    };
    match e{
        Error::Missing=>onekit_error_response(StatusCode::NOT_FOUND,"Expense not found"),
        Error::Immutable=>conflict(if op=="delete expense"{"Approved expenses cannot be deleted"}else{"Approved expenses cannot be edited"}),
        Error::Transition=>conflict("Expense review status transitions are one-way"),
        Error::Category=>bad("Expense category not found"),
        Error::Kept=>refusal("register_expense_not_deletable","An expense from the Register cannot be deleted. Its cash has already left the drawer"),
        Error::Reject=>refusal("register_expense_not_rejectable","An expense from the Register is rejected from its own page, with a reason. Its cash has already left the drawer"),
        Error::NeedsReview=>refusal("register_expense_needs_review","An expense from the Register is not changed here. Confirm, correct or reject it in its review"),
        Error::Storage=>failed(&format!("Failed to {op}"))
    }
}
pub async fn create(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut f: CreateExpenseRequest = contract_body(req).await?;
    checks(&f).finish()?;
    let b = caller(&s, &u, CREATE).await?;
    prepare(&s, b, &mut f, "Failed to create expense").await?;
    let expense_id = s
        .store
        .create(b, u.user_id, &f)
        .await
        .map_err(|_| failed("Failed to create expense"))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &CreateExpenseResponse {
            expense_id,
            message: "Expense created successfully".into(),
        },
    ))
}
pub async fn update(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<Box<UpdateExpenseBody>> = contract_optional_body(req).await?.map(Box::new);
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    let f = body.map(|body| {
        let UpdateExpenseBody {
            category_id,
            amount,
            currency,
            description,
            vendor,
            supplier_id,
            receipt_url,
            payment_method,
            is_tax_deductible,
            tax_amount,
            notes,
            expense_date,
        } = *body;
        CreateExpenseRequest {
            category_id,
            amount,
            currency,
            description,
            vendor,
            supplier_id,
            receipt_url,
            payment_method,
            is_tax_deductible,
            tax_amount,
            notes,
            expense_date,
        }
    });
    if let Some(f) = &f {
        c.nested("body", checks(f))
    }
    c.finish()?;
    let b = caller(&s, &u, CREATE).await?;
    let mut f = f.ok_or_else(|| bad("Expense body is required"))?;
    prepare(&s, b, &mut f, "Failed to update expense").await?;
    s.store
        .change(b, id, Change::Update(&f))
        .await
        .map_err(|e| error(e, "update expense"))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateExpenseResponse {
            message: "Expense updated successfully".into(),
        },
    ))
}
pub async fn delete(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    c.finish()?;
    let b = caller(&s, &u, CREATE).await?;
    s.store
        .change(b, id, Change::Delete)
        .await
        .map_err(|e| error(e, "delete expense"))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &DeleteExpenseResponse {
            message: "Expense deleted successfully".into(),
        },
    ))
}
pub async fn status(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<Box<UpdateExpenseStatusBody>> =
        contract_optional_body(req).await?.map(Box::new);
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    if let Some(body) = &body {
        let mut nested = ContractChecks::default();
        nested.required("status", &body.status);
        c.nested("body", nested);
    }
    c.finish()?;
    let b = caller(&s, &u, "finance:expenses:approve").await?;
    let next = body.ok_or_else(|| bad("Status is required"))?.status;
    if !matches!(next.as_str(), "pending" | "approved" | "rejected") {
        return Err(bad("Invalid expense status"));
    }
    s.store
        .change(b, id, Change::Status(&next))
        .await
        .map_err(|e| error(e, "update expense status"))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateExpenseStatusResponse {
            message: "Expense status updated successfully".into(),
        },
    ))
}
