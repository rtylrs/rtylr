use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use chrono::DateTime;
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::booking::appointment::v1::types::{
    Appointment, CreateAppointmentRequest, CreateAppointmentResponse, DeleteAppointmentResponse,
    ListAppointmentsResponse, ListTodayAppointmentsResponse, UpdateAppointmentRequest,
    UpdateAppointmentResponse,
};

use crate::application::BookingAppointmentsService;
use crate::domain::{AppointmentError, AppointmentInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BookingAppointmentsService>) -> Router {
    Router::new()
        .route(
            "/booking/appointment/v1/appointments",
            get(list_appointments).post(create_appointment),
        )
        .route(
            "/booking/appointment/v1/appointments/today",
            get(list_today_appointments),
        )
        .route(
            "/booking/appointment/v1/appointments/{id}",
            axum::routing::put(update_appointment).delete(delete_appointment),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn appointment_payload(appointment: crate::domain::Appointment) -> Appointment {
    Appointment {
        id: appointment.id,
        owner_id: appointment.owner_id,
        business_id: appointment.business_id,
        service_id: appointment.service_id,
        resource_id: appointment.resource_id,
        staff_id: appointment.staff_id,
        customer_name: appointment.customer_name,
        customer_email: appointment.customer_email,
        customer_phone: appointment.customer_phone,
        start_time: format_time(appointment.start_time),
        end_time: format_time(appointment.end_time),
        status: appointment.status,
        notes: appointment.notes,
        created_at: format_time(appointment.created_at),
        updated_at: format_time(appointment.updated_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(T::default()),
        Some(start) if &bytes[start..] == b"null" => Ok(T::default()),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

async fn resolve_business(
    service: &BookingAppointmentsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    if auth_user.user_id == 0 {
        return Err(onekit_error_response(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
        ));
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn validate_times(start_time: &str, end_time: &str, require_both: bool) -> Result<(), Response> {
    if require_both && (start_time.is_empty() || end_time.is_empty()) {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Start and end time are required",
        ));
    }
    let start = if start_time.is_empty() {
        None
    } else {
        Some(DateTime::parse_from_rfc3339(start_time).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                "start_time must be in RFC3339 format",
            )
        })?)
    };
    let end = if end_time.is_empty() {
        None
    } else {
        Some(DateTime::parse_from_rfc3339(end_time).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                "end_time must be in RFC3339 format",
            )
        })?)
    };
    if let (Some(start), Some(end)) = (start, end) {
        if !(start < end) {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "start_time must be before end_time",
            ));
        }
    }
    Ok(())
}

fn map_write_error(error: AppointmentError, not_found: bool, fallback: &str) -> Response {
    match error {
        AppointmentError::TimeSlotUnavailable => {
            onekit_error_response(StatusCode::CONFLICT, "appointment time slot is unavailable")
        }
        AppointmentError::InvalidStatus => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid appointment status transition",
        ),
        AppointmentError::InvalidReference => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "appointment reference is not owned by the business",
        ),
        AppointmentError::NotFound if not_found => {
            onekit_error_response(StatusCode::NOT_FOUND, "Appointment not found")
        }
        AppointmentError::NotFound | AppointmentError::Other(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, fallback)
        }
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

async fn list_appointments(
    State(service): State<Arc<BookingAppointmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let appointments = match service.list(business_id).await {
        Ok(appointments) => appointments,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list appointments",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListAppointmentsResponse {
            appointments: appointments.into_iter().map(appointment_payload).collect(),
        },
    )
}

async fn list_today_appointments(
    State(service): State<Arc<BookingAppointmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let appointments = match service.list_today(business_id).await {
        Ok(appointments) => appointments,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list today appointments",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListTodayAppointmentsResponse {
            appointments: appointments.into_iter().map(appointment_payload).collect(),
        },
    )
}

async fn create_appointment(
    State(service): State<Arc<BookingAppointmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateAppointmentRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.service_id {
        None => violations.push("service_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("service_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.customer_name.is_empty() {
        violations.push("customer_name is required".to_string());
    }
    if req.start_time.is_empty() {
        violations.push("start_time is required".to_string());
    }
    if req.end_time.is_empty() {
        violations.push("end_time is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let service_id = req.service_id.unwrap_or(0);
    if service_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "service_id is required");
    }
    let customer_name = req.customer_name.trim().to_string();
    if customer_name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "customer_name is required");
    }
    let start_time = req.start_time.trim().to_string();
    let end_time = req.end_time.trim().to_string();
    if start_time.is_empty() || end_time.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Start and end time are required");
    }
    if let Err(response) = validate_times(&start_time, &end_time, true) {
        return response;
    }
    let input = AppointmentInput {
        service_id,
        resource_id: req.resource_id,
        staff_id: req.staff_id,
        customer_name,
        customer_email: req.customer_email,
        customer_phone: req.customer_phone,
        start_time,
        end_time,
        status: req.status,
        notes: req.notes,
        marketing_opt_in: req.marketing_opt_in == Some(true),
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service.create(business_id, &input).await {
        Ok(id) => id,
        Err(error) => return map_write_error(error, false, "Failed to create appointment"),
    };
    json_response(
        StatusCode::OK,
        &CreateAppointmentResponse {
            id,
            message: "Appointment created".to_string(),
        },
    )
}

async fn update_appointment(
    State(service): State<Arc<BookingAppointmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateAppointmentRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let start_time = req.start_time.trim().to_string();
    let end_time = req.end_time.trim().to_string();
    if let Err(response) = validate_times(&start_time, &end_time, true) {
        return response;
    }
    let input = AppointmentInput {
        service_id: req.service_id,
        resource_id: req.resource_id,
        staff_id: req.staff_id,
        customer_name: req.customer_name,
        customer_email: req.customer_email,
        customer_phone: req.customer_phone,
        start_time,
        end_time,
        status: req.status,
        notes: req.notes,
        marketing_opt_in: false,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service.update(business_id, req.id, &input).await {
        return map_write_error(error, true, "Failed to update appointment");
    }
    json_response(
        StatusCode::OK,
        &UpdateAppointmentResponse {
            message: "Appointment updated".to_string(),
        },
    )
}

async fn delete_appointment(
    State(service): State<Arc<BookingAppointmentsService>>,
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
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service.delete(business_id, id).await {
        return map_write_error(error, true, "Failed to delete appointment");
    }
    json_response(
        StatusCode::OK,
        &DeleteAppointmentResponse {
            message: "Appointment deleted".to_string(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::SqlxAppointmentRepository;
    use onion_platform::authorization::EffectiveAccess;

    struct AnyBusiness;

    #[async_trait::async_trait]
    impl onion_platform::tenant::TenantResolver for AnyBusiness {
        async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
            Ok(business)
        }
    }

    #[tokio::test]
    async fn only_business_admins_can_read_customer_details() {
        // Nothing listens here, so a request that gets past the access check fails with a 500.
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(200))
            .connect_lazy("mysql://root@127.0.0.1:1/none")
            .unwrap();
        let service = Arc::new(BookingAppointmentsService::new(
            Arc::new(SqlxAppointmentRepository::new(pool)),
            Arc::new(AnyBusiness),
        ));
        for (is_admin, expected) in [
            (false, StatusCode::FORBIDDEN),
            (true, StatusCode::INTERNAL_SERVER_ERROR),
        ] {
            let user = AuthUser {
                user_id: 1,
                business_id: 1,
                effective_access: Some(EffectiveAccess {
                    is_admin,
                    ..Default::default()
                }),
                ..Default::default()
            };
            for response in [
                list_appointments(State(service.clone()), Extension(user.clone())).await,
                list_today_appointments(State(service.clone()), Extension(user.clone())).await,
            ] {
                assert_eq!(response.status(), expected);
            }
        }
    }
}
