use super::*;
use crate::domain::review::{normalize, Failure};
fn error(e: Failure) -> Response {
    use Failure::*;
    let (code,message)=match e{
        Missing=>return onekit_error_response(StatusCode::NOT_FOUND,"Expense not found"),
        Invalid(msg)=>return bad(&msg),
        Storage=>return failed("Failed to review the expense"),
        Rate=>("invalid_exchange_rate","The exchange rate must be a positive number"),
        Category=>("expense_category_not_found","Expense category not found"),
        NotRegister=>("not_register_expense","Only an expense from the Register is reviewed this way"),
        Rejected=>("register_expense_rejected","This expense was rejected. Settle it when the money comes back, or write it off"),
        NotRejected=>("register_expense_not_rejected","Only a rejected expense can be settled or written off. Reject it first"),
        Settled=>("register_expense_settled","This expense was already settled, so its review is finished"),
        WrittenOff=>("register_expense_written_off","This expense was already written off, so its review is finished"),
        Voided=>("register_expense_voided","The cashier undid this entry at the till, so there is nothing left to review"),
        Account=>("settle_account_invalid","Choose an active asset account in the currency that was paid, and not one the Register keeps"),
        Stale=>("expense_review_stale","Someone else reviewed this expense in the meantime. Look at it again before you decide"),
        Unvalued=>("expense_not_valued","This expense has no exchange rate yet. Correct it with a rate to give it its value in your business currency"),
        Unneeded=>("exchange_rate_not_needed","This expense was paid in your business currency, so it takes no exchange rate"),
        Unchanged=>("nothing_to_correct","Nothing was changed. Confirm the expense to keep it as recorded")
    };
    json_response(
        if matches!(e, Rate | Category | Account) {
            StatusCode::BAD_REQUEST
        } else {
            StatusCode::CONFLICT
        },
        &serde_json::json!({"code":code,"message":message}),
    )
}
pub async fn detail(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    c.finish()?;
    let b = caller(&s, &u, VIEW).await?;
    let result = s.read(b, id, true).await.map_err(|e| match e {
        Failure::Missing => error(e),
        _ => failed("Failed to get expense"),
    })?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn submit(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<Box<ReviewRegisterExpenseBody>> =
        contract_optional_body(req).await?.map(Box::new);
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    if let Some(body) = &body {
        let mut fields = ContractChecks::default();
        fields.required("action", &body.action);
        fields.range("review_version", body.review_version, 0, i32::MAX);
        c.nested("body", fields)
    }
    c.finish()?;
    let b = caller(&s, &u, "finance:expenses:approve").await?;
    let body = body
        .filter(|f| f.review_version.is_some())
        .ok_or_else(|| bad("The review version is required"))?;
    let body = normalize(*body).map_err(error)?;
    let name = s
        .names
        .business_user_name(b, u.user_id)
        .await
        .unwrap_or_default();
    s.store
        .review(b, id, u.user_id, &name, body)
        .await
        .map_err(error)?;
    s.invalidate(b).await;
    let expense = s.read(b, id, false).await.map_err(error)?.expense;
    Ok(json_response(
        StatusCode::OK,
        &ReviewRegisterExpenseResponse { expense },
    ))
}
