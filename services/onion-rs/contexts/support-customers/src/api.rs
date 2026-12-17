use std::sync::Arc;

use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i32, validation_error_response,
};
use voxie_contracts::contracts::support::customer::v1::types::{
    Customer, GetCustomerResponse, ListCustomersRequest, ListCustomersResponse,
};

use crate::application::SupportCustomersService;
use crate::domain::{Customer as DomainCustomer, CustomerError};

pub fn router(service: Arc<SupportCustomersService>) -> Router {
    Router::new()
        .route("/support/customer/v1/customers", get(list_customers))
        .route("/support/customer/v1/customers/{id}", get(get_customer))
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn customer_payload(customer: DomainCustomer) -> Customer {
    Customer {
        id: customer.id,
        business_id: customer.business_id,
        name: customer.name,
        email: customer.email,
        phone: customer.phone,
        customer_id: None,
        total_tickets: customer.total_tickets,
        last_ticket_at: format_time(customer.last_ticket_at),
        created_at: format_time(customer.created_at),
    }
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn list_customers(
    State(service): State<Arc<SupportCustomersService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let mut page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut page_size = match parse_query_i32(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if page < 1 {
        page = 1;
    }
    if page_size < 1 {
        page_size = 20;
    }
    let _ = ListCustomersRequest::default();
    let business_id = auth_user.business_id;
    let (items, total) = match service.list(business_id, page, page_size).await {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list support customers",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListCustomersResponse {
            customers: items.into_iter().map(customer_payload).collect(),
            total: total as i32,
            page,
            page_size,
        },
    )
}

async fn get_customer(
    State(service): State<Arc<SupportCustomersService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let customer = match service.get_by_id(auth_user.business_id, id).await {
        Ok(customer) => customer,
        Err(CustomerError::NotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Support customer not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get support customer",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetCustomerResponse {
            customer: Some(Box::new(customer_payload(customer))),
        },
    )
}
