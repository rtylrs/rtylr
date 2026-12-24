use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::booking::calendar::v1::types::{
    CalendarAppointment, CalendarDay, GetCalendarRequest, GetCalendarResponse,
};

use crate::application::BookingCalendarService;

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BookingCalendarService>) -> Router {
    Router::new()
        .route("/booking/calendar/v1/calendar", get(get_calendar))
        .with_state(service)
}

fn query_values(raw: Option<String>) -> HashMap<String, String> {
    let mut values = HashMap::new();
    if let Some(raw) = raw {
        for (key, value) in url::form_urlencoded::parse(raw.as_bytes()) {
            values
                .entry(key.into_owned())
                .or_insert_with(|| value.into_owned());
        }
    }
    values
}

async fn get_calendar(
    State(service): State<Arc<BookingCalendarService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let query = query_values(raw_query);
    let req = GetCalendarRequest {
        from_date: query.get("from").cloned().unwrap_or_default(),
        to_date: query.get("to").cloned().unwrap_or_default(),
    };
    let mut violations = Vec::new();
    if req.from_date.is_empty() {
        violations.push("from_date is required".to_string());
    }
    if req.to_date.is_empty() {
        violations.push("to_date is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let from = req.from_date.trim().to_string();
    let to = req.to_date.trim().to_string();
    if from.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "from is required");
    }
    if to.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "to is required");
    }
    if auth_user.user_id == 0 {
        return onekit_error_response(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    let days = match service.get_calendar(business_id, &from, &to).await {
        Ok(days) => days,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get calendar",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetCalendarResponse {
            days: days
                .into_iter()
                .map(|day| CalendarDay {
                    date: day.date,
                    appointments: day
                        .appointments
                        .into_iter()
                        .map(|appointment| CalendarAppointment {
                            id: appointment.id,
                            business_id: appointment.business_id,
                            service_id: appointment.service_id,
                            customer_name: appointment.customer_name,
                            start_time: appointment.start_time,
                            end_time: appointment.end_time,
                            status: appointment.status,
                        })
                        .collect(),
                })
                .collect(),
        },
    )
}
