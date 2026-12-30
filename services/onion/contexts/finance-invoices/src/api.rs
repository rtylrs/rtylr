use crate::{application::Invoices, domain::Page, wire::*};
use axum::{
    extract::{Path, RawQuery, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    http::{
        contract_optional_body, first_query_value, json_response, onekit_error_response,
        parse_query_i64, ContractChecks,
    },
};
use std::sync::Arc;
mod draft;
pub fn router(s: Arc<Invoices>) -> Router {
    Router::new()
        .route(
            "/finance/invoices/v1/invoices",
            get(list).post(draft::create),
        )
        .route(
            "/finance/invoices/payments/v1/invoices/{invoice_id}/payment",
            axum::routing::post(payment),
        )
        .route(
            "/finance/invoices/v1/invoices/{id}/status",
            axum::routing::patch(status),
        )
        .route("/finance/invoices/v1/invoices/billable-time", get(billable))
        .route(
            "/finance/invoices/v1/invoices/{id}/send",
            axum::routing::post(send),
        )
        .route(
            "/finance/invoices/v1/invoices/{id}",
            get(detail).delete(delete).put(draft::update),
        )
        .route(
            "/finance/invoices/v1/invoices/{id}/project",
            axum::routing::put(project),
        )
        .with_state(s)
}
async fn access(s: &Invoices, u: &AuthUser, key: &str) -> Result<i64, Response> {
    s.business(u, key).await.ok_or_else(|| {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    })
}
async fn viewer(s: &Invoices, u: &AuthUser) -> Result<i64, Response> {
    access(s, u, "finance:invoices:view").await
}
async fn status(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: axum::extract::Request,
) -> Result<Response, Response> {
    use crate::domain::StatusError;
    let body: Option<Box<UpdateInvoiceStatusBody>> =
        contract_optional_body(req).await?.map(Box::new);
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    if let Some(body) = &body {
        let mut fields = ContractChecks::default();
        fields.required("status", &body.status);
        c.nested("body", fields);
    }
    c.finish()?;
    let b = access(&s, &u, "finance:invoices:create").await?;
    let bad = |m: &str| onekit_error_response(StatusCode::BAD_REQUEST, m);
    let to = body.ok_or_else(|| bad("Status is required"))?.status;
    crate::domain::validate_status(&to).map_err(bad)?;
    let result = s.store.status(b, id, &to).await;
    s.invalidate(b).await;
    result.map_err(|e| match e {
        StatusError::Missing => missing(),
        StatusError::HasPayment => onekit_error_response(
            StatusCode::CONFLICT,
            "This invoice has a payment and cannot be voided.",
        ),
        StatusError::Closed => onekit_error_response(
            StatusCode::CONFLICT,
            "Invoice lifecycle does not allow this change",
        ),
        StatusError::Storage => failed("Failed to update invoice status"),
    })?;
    if matches!(to.as_str(), "void" | "cancelled") {
        s.resolve(b, id).await;
    }
    Ok(json_response(
        StatusCode::OK,
        &UpdateInvoiceStatusResponse {
            message: "Invoice status updated successfully".into(),
        },
    ))
}
async fn payment(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: axum::extract::Request,
) -> Result<Response, Response> {
    use crate::{
        domain::{method, PaymentError},
        payments::*,
    };
    let mut p: RecordPaymentRequest = onion_platform::http::contract_body(req).await?;
    let mut c = ContractChecks::default();
    p.invoice_id = c.positive_path_id("invoice_id", &raw)?;
    c.required_nonnegative("amount", Some(p.amount));
    c.required("currency", &p.currency);
    c.required("payment_date", &p.payment_date);
    c.required("method", &p.method);
    c.required("reference", &p.reference);
    c.finish()?;
    let b = access(&s, &u, "finance:invoices:create").await?;
    let bad = |m: &str| onekit_error_response(StatusCode::BAD_REQUEST, m);
    if p.amount <= 0. {
        return Err(bad("Amount must be greater than zero"));
    }
    p.method = method(&p.method)
        .ok_or_else(|| bad("Invalid payment method"))?
        .into();
    if p.reference
        .trim()
        .to_lowercase()
        .starts_with("pos-register-")
    {
        return Err(bad("payment reference is reserved for till payments"));
    }
    if onion_platform::dates::parse_date_strict(&p.payment_date).is_none() {
        return Err(failed("Failed to record payment"));
    }
    let result = s.store.pay(b, p).await;
    s.invalidate(b).await;
    let payment = result.map_err(|e| match e {
        PaymentError::Missing => missing(),
        PaymentError::Excess => bad("payment cannot exceed the remaining amount due"),
        PaymentError::Nothing => bad("Amount must be greater than zero"),
        PaymentError::Closed => onekit_error_response(
            StatusCode::CONFLICT,
            "Invoice lifecycle does not allow this change",
        ),
        PaymentError::Storage => failed("Failed to record payment"),
    })?;
    if s.announce(b, u.user_id, &payment).await.is_err() {
        eprintln!("Failed to announce invoice payment {}", payment.id);
    }
    Ok(json_response(
        StatusCode::OK,
        &RecordPaymentResponse {
            payment: Some(Box::new(payment)),
            message: "Payment recorded successfully".into(),
        },
    ))
}
async fn send(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    c.finish()?;
    let b = access(&s, &u, "finance:invoices:send").await?;
    let invoice = s
        .store
        .detail(b, id)
        .await
        .map_err(|e| match e {
            sqlx::Error::RowNotFound => missing(),
            _ => failed("Failed to load invoice"),
        })?
        .invoice
        .ok_or_else(missing)?;
    if matches!(invoice.status.as_str(), "paid" | "cancelled" | "void") {
        return Err(onekit_error_response(
            StatusCode::CONFLICT,
            "Terminal invoices cannot be sent",
        ));
    }
    let result = s.store.send(b, &invoice).await;
    s.invalidate(b).await;
    result.map_err(|_| failed("Failed to send invoice"))?;
    Ok(json_response(
        StatusCode::OK,
        &SendInvoiceResponse {
            message: "Invoice sent successfully".into(),
        },
    ))
}
fn missing() -> Response {
    onekit_error_response(StatusCode::NOT_FOUND, "Invoice not found")
}
async fn project(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: axum::extract::Request,
) -> Result<Response, Response> {
    use crate::domain::ProjectError;
    let f: Option<Box<SetInvoiceProjectBody>> = contract_optional_body(req).await?.map(Box::new);
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    let project = f.and_then(|body| body.project_id);
    c.finish()?;
    if project.is_some_and(|v| v < 0) {
        return Err(onion_platform::http::validation_error_response(vec![
            "body: project_id must be greater than or equal to 0".into(),
        ]));
    }
    let b = access(&s, &u, "finance:invoices:create").await?;
    let project = project.ok_or_else(|| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "project_id is required; send 0 to clear it",
        )
    })?;
    let result = s.store.project(b, id, project).await;
    s.invalidate(b).await;
    result.map_err(|e| match e {
        ProjectError::Missing => onekit_error_response(StatusCode::NOT_FOUND, "Project not found"),
        ProjectError::Invoice => missing(),
        ProjectError::Locked => onekit_error_response(
            StatusCode::CONFLICT,
            "Cancelled and void invoices cannot change project",
        ),
        ProjectError::Invalid => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid invoice status")
        }
        ProjectError::Storage => failed("Failed to set invoice project"),
    })?;
    let invoice = s
        .store
        .detail(b, id)
        .await
        .map_err(|e| match e {
            sqlx::Error::RowNotFound => missing(),
            _ => failed("Failed to set invoice project"),
        })?
        .invoice;
    Ok(json_response(
        StatusCode::OK,
        &SetInvoiceProjectResponse { invoice },
    ))
}
async fn delete(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    c.finish()?;
    let b = access(&s, &u, "finance:invoices:create").await?;
    let draft = |v: &GetInvoiceResponse| v.invoice.as_ref().is_some_and(|i| i.status == "draft");
    let before = s.store.detail(b, id).await.map_err(|e| match e {
        sqlx::Error::RowNotFound => missing(),
        _ => failed("Failed to load invoice"),
    })?;
    if !draft(&before) {
        return Err(onekit_error_response(
            StatusCode::CONFLICT,
            "Only draft invoices can be deleted",
        ));
    }
    let result = s.store.delete_draft(b, id).await;
    s.invalidate(b).await;
    result.map_err(|_| failed("Failed to delete invoice"))?;
    s.resolve(b, id).await;
    match s.store.detail(b, id).await {
        Err(sqlx::Error::RowNotFound) => Ok(json_response(
            StatusCode::OK,
            &DeleteInvoiceResponse {
                message: "Invoice deleted successfully".into(),
            },
        )),
        Err(_) => Err(failed("Failed to verify invoice deletion")),
        Ok(v) => Err(onekit_error_response(
            StatusCode::CONFLICT,
            if draft(&v) {
                "Invoice could not be deleted"
            } else {
                "Invoice status changed before deletion"
            },
        )),
    }
}
fn failed(message: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message)
}
fn page(q: Option<&str>) -> Result<Page, Response> {
    Ok(Page::new(
        parse_query_i64(q, "page")?,
        parse_query_i64(q, "page_size")?,
    ))
}
async fn list(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let value = |k| first_query_value(q, k).unwrap_or_default();
    let f = ListInvoicesRequest {
        status: value("status"),
        search: value("search"),
        customer_id: Some(parse_query_i64(q, "customer_id")?),
        project_id: Some(parse_query_i64(q, "project_id")?),
        date_from: value("date_from"),
        date_to: value("date_to"),
        page: parse_query_i64(q, "page")?,
        page_size: parse_query_i64(q, "page_size")?,
    };
    let b = viewer(&s, &u).await?;
    let result = s
        .store
        .list(b, f)
        .await
        .map_err(|_| failed("Failed to list invoices"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn billable(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let p = page(q.as_deref())?;
    let b = viewer(&s, &u).await?;
    let result = s
        .store
        .billable(b, p)
        .await
        .map_err(|_| failed("Failed to list billable time entries"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn detail(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = viewer(&s, &u).await?;
    let result = s.store.detail(b, id).await.map_err(|e| match e {
        sqlx::Error::RowNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Invoice not found")
        }
        _ => failed("Failed to get invoice"),
    })?;
    Ok(json_response(StatusCode::OK, &result))
}
