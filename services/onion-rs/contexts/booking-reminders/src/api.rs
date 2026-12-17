use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::booking::reminder::v1::types::{
    CreateReminderRequest, CreateReminderResponse, ListRemindersRequest, ListRemindersResponse,
    Reminder,
};

use crate::application::BookingRemindersService;
use crate::domain::{CreateReminderError, ReminderInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BookingRemindersService>) -> Router {
    Router::new()
        .route(
            "/booking/reminder/v1/reminders",
            get(list_reminders).post(create_reminder),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn reminder_payload(reminder: crate::domain::Reminder) -> Reminder {
    Reminder {
        id: reminder.id,
        owner_id: reminder.owner_id,
        business_id: reminder.business_id,
        appointment_id: reminder.appointment_id,
        r#type: reminder.reminder_type,
        scheduled_at: format_time(reminder.scheduled_at),
        sent_at: format_time(reminder.sent_at),
        created_at: format_time(reminder.created_at),
    }
}

async fn list_reminders(
    State(service): State<Arc<BookingRemindersService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListRemindersRequest::default();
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
    let reminders = match service.list(business_id).await {
        Ok(reminders) => reminders,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list reminders",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListRemindersResponse {
            reminders: reminders.into_iter().map(reminder_payload).collect(),
        },
    )
}

async fn create_reminder(
    State(service): State<Arc<BookingRemindersService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let (_parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        }
    };
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let req: CreateReminderRequest = match trimmed {
        None => CreateReminderRequest::default(),
        Some(start) if &bytes[start..] == b"null" => CreateReminderRequest::default(),
        Some(_) => match serde_json::from_slice::<CreateReminderRequest>(&bytes) {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };

    let mut violations = Vec::new();
    match req.appointment_id {
        None => violations.push("appointment_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("appointment_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.r#type.is_empty() {
        violations.push("type is required".to_string());
    }
    if req.scheduled_at.is_empty() {
        violations.push("scheduled_at is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    let reminder_type = req.r#type.trim().to_string();
    let scheduled_at = req.scheduled_at.trim().to_string();
    if req.appointment_id.unwrap_or(0) == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Appointment ID is required");
    }
    if reminder_type.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Type is required");
    }
    if scheduled_at.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "scheduled_at is required");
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
    let id = match service
        .create(
            business_id,
            &ReminderInput {
                appointment_id: req.appointment_id.unwrap_or(0),
                reminder_type,
                scheduled_at,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(CreateReminderError::AppointmentNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Appointment not found")
        }
        Err(CreateReminderError::Invalid) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create reminder",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateReminderResponse {
            id,
            message: "Reminder created".to_string(),
        },
    )
}
