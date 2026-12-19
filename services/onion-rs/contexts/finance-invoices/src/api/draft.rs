use super::*;
use crate::domain::draft::Error;
use axum::extract::Request;
use onion_platform::http::{contract_body, contract_optional_body};
fn fields(f: &CreateInvoiceRequest, update: bool) -> ContractChecks {
    let mut c = ContractChecks::default();
    if update {
        c.required("client_name", &f.client_name);
        c.required("client_email", &f.client_email);
    }
    c.email("client_email", &f.client_email);
    c.required("issue_date", &f.issue_date);
    c.required("due_date", &f.due_date);
    c.required("currency", &f.currency);
    c.required("discount_type", &f.discount_type);
    c.required_nonnegative("discount_value", Some(f.discount_value));
    c.required_nonnegative("tax_rate", Some(f.tax_rate));
    c.nonempty_list("items", f.items.is_empty());
    c
}
pub async fn create(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f = contract_body(req).await?;
    fields(&f, false).finish()?;
    let b = access(&s, &u, "finance:invoices:create").await?;
    save(&s, b, u.user_id, None, f).await
}
pub async fn update(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<Box<UpdateInvoiceBody>> = contract_optional_body(req).await?.map(Box::new);
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    let f = body.map(|body| CreateInvoiceRequest {
        client_name: body.client_name,
        client_email: body.client_email,
        client_address: body.client_address,
        client_tax_id: body.client_tax_id,
        customer_id: None,
        project_id: body.project_id,
        issue_date: body.issue_date,
        due_date: body.due_date,
        currency: body.currency,
        discount_type: body.discount_type,
        discount_value: body.discount_value,
        tax_rate: body.tax_rate,
        notes: body.notes,
        terms: body.terms,
        items: body.items,
    });
    if let Some(f) = &f {
        c.nested("body", fields(f, true))
    }
    c.finish()?;
    let b = access(&s, &u, "finance:invoices:create").await?;
    let f = f.ok_or_else(|| {
        onekit_error_response(StatusCode::BAD_REQUEST, "Invoice body is required")
    })?;
    save(&s, b, u.user_id, Some(id), f).await
}
async fn save(
    s: &Invoices,
    b: i64,
    actor: i64,
    id: Option<i64>,
    f: CreateInvoiceRequest,
) -> Result<Response, Response> {
    let result = s.store.save(b, actor, id, f).await;
    s.invalidate(b).await;
    let saved = result.map_err(|e| match e {
        Error::Missing => missing(),
        Error::Customer => onekit_error_response(StatusCode::NOT_FOUND, "Customer not found"),
        Error::Project => onekit_error_response(StatusCode::NOT_FOUND, "Project not found"),
        Error::Invalid(m) => onekit_error_response(StatusCode::BAD_REQUEST, &m),
        Error::Locked => onekit_error_response(
            StatusCode::CONFLICT,
            "Invoice lifecycle does not allow this change",
        ),
        Error::Storage => failed(if id.is_some() {
            "Failed to update invoice"
        } else {
            "Failed to create invoice"
        }),
    })?;
    let invoice = s
        .store
        .detail(b, saved)
        .await
        .map_err(|_| {
            failed(if id.is_some() {
                "Failed to update invoice"
            } else {
                "Failed to load created invoice"
            })
        })?
        .invoice;
    Ok(if id.is_some() {
        json_response(StatusCode::OK, &UpdateInvoiceResponse { invoice })
    } else {
        json_response(StatusCode::OK, &CreateInvoiceResponse { invoice })
    })
}
