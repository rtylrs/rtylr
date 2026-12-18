use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i32, validation_error_response,
};
use voxie_contracts::contracts::common::pagination::v1::types::PaginationResponse;
use voxie_contracts::contracts::hr::benefit::v1::types::{
    BenefitEnrollment, BenefitPlan, CreateBenefitRequest, CreateBenefitResponse,
    EnrollInBenefitRequest, EnrollInBenefitResponse, ListBenefitsRequest, ListBenefitsResponse,
    ListMyBenefitEnrollmentsRequest, ListMyBenefitEnrollmentsResponse,
};

use crate::application::BenefitsService;
use crate::domain::{BenefitEnrollment as DomainEnrollment, BenefitError, BenefitPlanInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BenefitsService>) -> Router {
    Router::new()
        .route(
            "/hr/benefit/v1/benefits",
            get(list_benefits).post(create_benefit),
        )
        .route(
            "/hr/benefit/v1/benefits/enrollments",
            axum::routing::post(enroll_in_benefit),
        )
        .route(
            "/hr/benefit/v1/benefits/enrollments/mine",
            get(list_my_benefit_enrollments),
        )
        .with_state(service)
}

fn format_time_rfc3339(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn enrollment_payload(enrollment: DomainEnrollment) -> BenefitEnrollment {
    BenefitEnrollment {
        id: enrollment.id,
        owner_id: enrollment.owner_id,
        employee_id: enrollment.employee_id,
        plan_id: enrollment.plan_id,
        status: enrollment.status,
        enrolled_at: format_time_rfc3339(enrollment.enrolled_at),
        cancelled_at: enrollment
            .cancelled_at
            .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string()),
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
    service: &BenefitsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn caller_employee(
    service: &BenefitsService,
    auth_user: &AuthUser,
) -> Result<(i64, i64), Response> {
    let business_id = resolve_business(service, auth_user).await?;
    let employee_id = service
        .resolve_employee_id(business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))?;
    Ok((business_id, employee_id))
}

async fn list_benefits(
    State(service): State<Arc<BenefitsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListBenefitsRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let plans = match service.list(business_id).await {
        Ok(plans) => plans,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list benefit plans",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListBenefitsResponse {
            plans: plans
                .into_iter()
                .map(|plan| BenefitPlan {
                    id: plan.id,
                    owner_id: plan.owner_id,
                    name: plan.name,
                    r#type: plan.plan_type,
                    provider: plan.provider,
                    cost_employer: plan.cost_employer_cents as f64 / 100.0,
                    cost_employee: plan.cost_employee_cents as f64 / 100.0,
                    is_active: plan.is_active,
                    created_at: match plan.created_at {
                        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                        None => "0001-01-01T00:00:00Z".to_string(),
                    },
                })
                .collect(),
        },
    )
}

async fn create_benefit(
    State(service): State<Arc<BenefitsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateBenefitRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return validation_error_response(vec!["name is required".to_string()]);
    }
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            business_id,
            &BenefitPlanInput {
                name,
                plan_type: req.r#type,
                provider: req.provider,
                cost_employer: req.cost_employer,
                cost_employee: req.cost_employee,
                is_active: req.is_active,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create benefit plan",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateBenefitResponse {
            id,
            message: "Benefit plan created successfully".to_string(),
        },
    )
}

async fn enroll_in_benefit(
    State(service): State<Arc<BenefitsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: EnrollInBenefitRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.plan_id.is_none() {
        return validation_error_response(vec!["plan_id is required".to_string()]);
    }
    let plan_id = req.plan_id.unwrap_or(0);
    if plan_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "plan_id is required");
    }
    let (business_id, employee_id) = match caller_employee(&service, &auth_user).await {
        Ok(result) => result,
        Err(response) => return response,
    };
    match service.enroll(business_id, employee_id, plan_id).await {
        Ok(enrollment) => json_response(
            StatusCode::OK,
            &EnrollInBenefitResponse {
                enrollment: Some(Box::new(enrollment_payload(enrollment))),
            },
        ),
        Err(BenefitError::AlreadyEnrolled) => onekit_error_response(
            StatusCode::CONFLICT,
            "Already enrolled in this benefit plan",
        ),
        Err(BenefitError::PlanNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Benefit plan not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to enroll in benefit plan",
        ),
    }
}

async fn list_my_benefit_enrollments(
    State(service): State<Arc<BenefitsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let mut page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let _ = ListMyBenefitEnrollmentsRequest::default();
    let (business_id, employee_id) = match caller_employee(&service, &auth_user).await {
        Ok(result) => result,
        Err(response) => return response,
    };
    if limit <= 0 {
        limit = 50;
    }
    if limit > 500 {
        limit = 500;
    }
    if page < 1 {
        page = 1;
    }
    let (items, total) = match service
        .list_my_enrollments(business_id, employee_id, page, limit)
        .await
    {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list benefit enrollments",
            )
        }
    };
    let total_i32 = total as i32;
    let total_pages = if limit > 0 {
        ((i64::from(total_i32) + i64::from(limit) - 1) / i64::from(limit)) as i32
    } else {
        0
    };
    json_response(
        StatusCode::OK,
        &ListMyBenefitEnrollmentsResponse {
            enrollments: items.into_iter().map(enrollment_payload).collect(),
            pagination: Some(Box::new(PaginationResponse {
                page,
                limit,
                total: total_i32,
                total_pages,
                has_next: page < total_pages,
                has_prev: page > 1,
            })),
        },
    )
}
