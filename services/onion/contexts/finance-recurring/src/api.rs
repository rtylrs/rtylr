use crate::{
    application::{invalidate, Schedules},
    domain::normalize,
    wire::*,
};
use axum::{
    extract::{Path, RawQuery, Request, State},
    http::StatusCode,
    response::Response,
    routing::{get, patch},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::APP_FINANCE,
    http::{contract_body, json_response, onekit_error_response, parse_query_i64, ContractChecks},
};
use std::sync::Arc;
pub fn router(s: Arc<Schedules>) -> Router {
    Router::new()
        .route(
            "/finance/recurring-invoice/v1/recurring-invoices",
            get(list).post(create),
        )
        .route(
            "/finance/recurring-invoice/v1/recurring-invoices/{id}",
            get(detail).put(update),
        )
        .route(
            "/finance/recurring-invoice/v1/recurring-invoices/{id}/pause",
            patch(active::<false>),
        )
        .route(
            "/finance/recurring-invoice/v1/recurring-invoices/{id}/resume",
            patch(active::<true>),
        )
        .with_state(s)
}
async fn business(s: &Schedules, u: &AuthUser, write: bool) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(
        APP_FINANCE,
        if write {
            "finance:recurring_invoices:manage"
        } else {
            "finance:recurring_invoices:view"
        },
    ) {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
fn failure(e: sqlx::Error, op: &str) -> Response {
    if matches!(e, sqlx::Error::RowNotFound) {
        return onekit_error_response(StatusCode::NOT_FOUND, "Recurring invoice not found");
    }
    onekit_error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        &format!("Failed to {op} recurring invoice"),
    )
}
fn bad(msg: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, msg)
}
fn path(raw: &str) -> Result<i64, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", raw)?;
    c.finish()?;
    Ok(id)
}
async fn list(
    State(s): State<Arc<Schedules>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let page = parse_query_i64(q.as_deref(), "page")?.max(1);
    let size = parse_query_i64(q.as_deref(), "page_size")?;
    let page_size = if size < 1 { 50 } else { size.min(500) };
    let offset = (page - 1).saturating_mul(page_size).min(i32::MAX.into());
    let b = business(&s, &u, false).await?;
    let mut recurring_invoices =
        s.store
            .read(b, None, page_size + 1, offset)
            .await
            .map_err(|_| {
                onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to list recurring invoices",
                )
            })?;
    let has_more = recurring_invoices.len() > page_size as usize;
    recurring_invoices.truncate(page_size as usize);
    Ok(json_response(
        StatusCode::OK,
        &ListRecurringInvoicesResponse {
            recurring_invoices,
            page,
            page_size,
            has_more,
        },
    ))
}
async fn detail(
    State(s): State<Arc<Schedules>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let b = business(&s, &u, false).await?;
    let invoice = s
        .store
        .read(b, Some(id), 1, 0)
        .await
        .map_err(|e| failure(e, "get"))?
        .pop()
        .ok_or_else(|| failure(sqlx::Error::RowNotFound, "get"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetRecurringInvoiceResponse {
            invoice: Some(Box::new(invoice)),
        },
    ))
}
async fn create(
    State(s): State<Arc<Schedules>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateRecurringInvoiceRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required_positive("template_invoice_id", f.template_invoice_id);
    c.required("frequency", &f.frequency);
    c.required_date("next_invoice_date", &f.next_invoice_date);
    c.finish()?;
    let b = business(&s, &u, true).await?;
    let input = normalize(UpdateRecurringInvoiceBody {
        template_invoice_id: f.template_invoice_id,
        frequency: f.frequency,
        next_invoice_date: f.next_invoice_date,
        end_date: f.end_date,
        is_active: f.is_active,
    })
    .map_err(bad)?;
    let id = s
        .store
        .save(b, None, input)
        .await
        .map_err(|e| failure(e, "create"))?;
    invalidate(&s.backplane, b).await;
    Ok(json_response(
        StatusCode::OK,
        &CreateRecurringInvoiceResponse {
            id,
            message: "Recurring invoice created successfully".into(),
        },
    ))
}
async fn update(
    State(s): State<Arc<Schedules>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: UpdateRecurringInvoiceRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    if let Some(body) = &f.body {
        let mut fields = ContractChecks::default();
        fields.required("frequency", &body.frequency);
        fields.required_date("next_invoice_date", &body.next_invoice_date);
        c.nested("body", fields)
    }
    c.finish()?;
    let b = business(&s, &u, true).await?;
    let input = normalize(
        *f.body
            .ok_or_else(|| bad("Recurring invoice body is required"))?,
    )
    .map_err(bad)?;
    s.store
        .save(b, Some(id), input)
        .await
        .map_err(|e| failure(e, "update"))?;
    invalidate(&s.backplane, b).await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateRecurringInvoiceResponse {
            message: "Recurring invoice updated successfully".into(),
        },
    ))
}
async fn active<const ON: bool>(
    State(s): State<Arc<Schedules>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let b = business(&s, &u, true).await?;
    s.store
        .active(b, id, ON)
        .await
        .map_err(|e| failure(e, if ON { "resume" } else { "pause" }))?;
    invalidate(&s.backplane, b).await;
    Ok(if ON {
        json_response(
            StatusCode::OK,
            &ResumeRecurringInvoiceResponse {
                message: "Recurring invoice resumed".into(),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &PauseRecurringInvoiceResponse {
                message: "Recurring invoice paused".into(),
            },
        )
    })
}
