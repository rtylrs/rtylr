use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::hr::dashboard::v1::types::{
    DashboardStats, DashboardWidgetPayload, GetDashboardWidgetsRequest,
    GetDashboardWidgetsResponse, GetHRDashboardRequest, GetHRDashboardResponse,
    UpdateDashboardWidgetsRequest, UpdateDashboardWidgetsResponse,
};

use crate::application::HrDashboardService;
use crate::domain::{DashboardWidget, DashboardWidgetInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<HrDashboardService>) -> Router {
    Router::new()
        .route("/hr/dashboard/v1/dashboard", get(get_hr_dashboard))
        .route(
            "/hr/dashboard/v1/dashboard/widgets",
            get(get_dashboard_widgets).put(update_dashboard_widgets),
        )
        .with_state(service)
}

fn unix_or_zero(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(-62_135_596_800)
}

fn widget_payload(widget: DashboardWidget) -> DashboardWidgetPayload {
    DashboardWidgetPayload {
        id: widget.id,
        owner_id: widget.owner_id,
        role_id: widget.role_id,
        widget_type: widget.widget_type,
        position_x: widget.position_x,
        position_y: widget.position_y,
        width: widget.width,
        height: widget.height,
        config: if widget.config.is_empty() {
            b"{}".to_vec()
        } else {
            widget.config
        },
        created_at: unix_or_zero(widget.created_at),
        updated_at: unix_or_zero(widget.updated_at),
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

fn authenticated(auth_user: AuthUser) -> Result<AuthUser, Response> {
    if auth_user.user_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(auth_user)
}

async fn resolve_business(
    service: &HrDashboardService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn get_hr_dashboard(
    State(service): State<Arc<HrDashboardService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = GetHRDashboardRequest::default();
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let stats = match service.load_stats(business_id).await {
        Ok(stats) => stats,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get dashboard stats",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetHRDashboardResponse {
            stats: Some(Box::new(DashboardStats {
                total_staff: stats.total_staff,
                on_shift_today: stats.on_shift_today,
                pending_time_off: stats.pending_time_off,
                payroll_draft: stats.payroll_draft,
            })),
        },
    )
}

async fn get_dashboard_widgets(
    State(service): State<Arc<HrDashboardService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = GetDashboardWidgetsRequest::default();
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let widgets = match service.get_widgets(business_id).await {
        Ok(widgets) => widgets,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get dashboard widgets",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetDashboardWidgetsResponse {
            widgets: widgets.into_iter().map(widget_payload).collect(),
            data: HashMap::new(),
        },
    )
}

async fn update_dashboard_widgets(
    State(service): State<Arc<HrDashboardService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateDashboardWidgetsRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.widgets.is_empty() {
        return validation_error_response(vec!["widgets must have at least 1 items".to_string()]);
    }
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut widgets = Vec::with_capacity(req.widgets.len());
    for widget in req.widgets {
        if widget.position_x < 0 || widget.position_y < 0 {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "widget position values must be non-negative",
            );
        }
        if widget.width < 0 || widget.height < 0 {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "widget width and height must be non-negative",
            );
        }
        widgets.push(DashboardWidgetInput {
            owner_id: auth_user.user_id,
            business_id,
            role_id: widget.role_id,
            widget_type: widget.widget_type,
            position_x: widget.position_x,
            position_y: widget.position_y,
            width: widget.width,
            height: widget.height,
            config: widget.config,
        });
    }
    if service.upsert_widgets(business_id, &widgets).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update dashboard widgets",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateDashboardWidgetsResponse { success: true },
    )
}
