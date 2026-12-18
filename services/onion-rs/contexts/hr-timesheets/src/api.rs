use std::sync::Arc;

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use chrono::NaiveDate;
use onion_platform::auth::AuthUser;
use onion_platform::http::{first_query_value, json_response, onekit_error_response};
use voxie_contracts::contracts::hr::timesheet::v1::types::{
    ListTimesheetsRequest, ListTimesheetsResponse, TimesheetEntry,
};

use crate::application::TimesheetsService;

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<TimesheetsService>) -> Router {
    Router::new()
        .route("/hr/timesheet/v1/timesheets", get(list_timesheets))
        .with_state(service)
}

fn valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
        && NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

async fn list_timesheets(
    State(service): State<Arc<TimesheetsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let week_start = first_query_value(raw_query.as_deref(), "week_start").unwrap_or_default();
    if !week_start.is_empty() && !valid_date(&week_start) {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "week_start must be a date in YYYY-MM-DD format",
        );
    }
    let _ = ListTimesheetsRequest::default();
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    let entries = match service.get_timesheets(business_id, &week_start).await {
        Ok(entries) => entries,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get timesheets",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListTimesheetsResponse {
            timesheets: entries
                .into_iter()
                .map(|entry| TimesheetEntry {
                    staff_id: entry.staff_id,
                    staff_name: entry.staff_name,
                    week_start: entry.week_start,
                    total_hours: entry.total_hours,
                    regular_hours: entry.regular_hours,
                    overtime_hours: entry.overtime_hours,
                })
                .collect(),
        },
    )
}
