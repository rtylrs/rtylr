use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::hub::billing::v1::types::{
    BillingSummary, GetBillingSummaryRequest, GetBillingSummaryResponse, ListInvoicesRequest,
    ListInvoicesResponse,
};

use crate::application::BillingService;

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BillingService>) -> Router {
    Router::new()
        .route("/hub/billing/v1/summary", get(get_billing_summary))
        .route("/hub/billing/v1/invoices", get(list_invoices))
        .with_state(service)
}

fn can_view_billing(auth_user: &AuthUser) -> bool {
    auth_user.is_business_admin()
        || auth_user.has_dashboard_permission("hub:billing:view")
        || auth_user.has_dashboard_permission("hub:billing:manage")
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

async fn get_billing_summary(
    State(service): State<Arc<BillingService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = GetBillingSummaryRequest::default();
    if !can_view_billing(&auth_user) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let summary = match service.get_summary(auth_user.business_id).await {
        Ok(summary) => summary,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get billing summary",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetBillingSummaryResponse {
            summary: Some(Box::new(BillingSummary {
                plan: summary.plan,
                status: summary.status,
                current_usage: summary.current_usage,
                usage_limit: summary.usage_limit,
                next_billing_date: format_time(summary.next_billing_date),
            })),
        },
    )
}

async fn list_invoices(
    State(service): State<Arc<BillingService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListInvoicesRequest::default();
    if !can_view_billing(&auth_user) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let invoices = match service.list_invoices(auth_user.business_id).await {
        Ok(invoices) => invoices,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list invoices",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListInvoicesResponse {
            invoices: invoices
                .into_iter()
                .map(
                    |invoice| voxie_contracts::contracts::hub::billing::v1::types::Invoice {
                        id: invoice.id,
                        amount: invoice.amount,
                        currency: invoice.currency,
                        status: invoice.status,
                        issued_at: format_time(invoice.issued_at),
                        paid_at: format_time(invoice.paid_at),
                    },
                )
                .collect(),
        },
    )
}
