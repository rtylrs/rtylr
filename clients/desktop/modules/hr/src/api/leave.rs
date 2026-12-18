//! Leave, overtime and the leave calendar. Requests, balances, types and
//! overtime use the generated LeaveService/OvertimeService clients; the
//! calendar stays on the legacy `/hr/leave/calendar` route, whose
//! `date_from`/`date_to` filters the compat contract's query type lacks.

use crate::api::{get, parse};
use crate::json;
use rtylr_api::contracts::hr::compat::v1::CompatibilityServiceClient;
use rtylr_api::contracts::hr::leave::v1::{
    ApproveLeaveBody, CreateLeaveRequestRequest, CreateLeaveTypeRequest, LeaveServiceClient,
    ListLeaveBalancesQuery, ListLeaveRequestsQuery,
};
use rtylr_api::contracts::hr::overtime::v1::{
    ApproveOvertimeBody, CreateOvertimeRequestRequest, ListOvertimeRequestsQuery,
    OvertimeServiceClient,
};
use rtylr_api::{ApiError, Client, Int64};
use serde_json::Value;

pub use rtylr_api::contracts::hr::leave::v1::{
    LeaveBalancePayload as Balance, LeaveRequestPayload as LeaveRequest,
    LeaveTypePayload as LeaveType,
};
pub use rtylr_api::contracts::hr::overtime::v1::OvertimeRequestPayload as OvertimeRequest;

/// The caller's own employee id (`GET /hr/employees/me`).
pub fn my_employee_id(c: &Client) -> Result<i64, ApiError> {
    let v = CompatibilityServiceClient(c).get_my_employee()?;
    let emp = json::get(&v, "employee").unwrap_or(&v);
    match json::i64(emp, "id") {
        0 => Err(ApiError::NotFound(None)),
        id => Ok(id),
    }
}

pub fn leave_types(c: &Client) -> Result<Vec<LeaveType>, ApiError> {
    Ok(LeaveServiceClient(c).list_leave_types()?.leave_types)
}

pub fn create_leave_type(c: &Client, req: &CreateLeaveTypeRequest) -> Result<(), ApiError> {
    LeaveServiceClient(c).create_leave_type(req).map(|_| ())
}

pub fn requests(
    c: &Client,
    employee_id: Option<i64>,
    limit: i32,
) -> Result<Vec<LeaveRequest>, ApiError> {
    let q = ListLeaveRequestsQuery {
        employee_id: employee_id.map(Int64),
        limit: Some(limit),
        ..Default::default()
    };
    Ok(LeaveServiceClient(c).list_leave_requests(&q)?.requests)
}

pub fn create_request(c: &Client, req: &CreateLeaveRequestRequest) -> Result<(), ApiError> {
    LeaveServiceClient(c).create_leave_request(req).map(|_| ())
}

/// Rejection needs a reason; the server is told nothing else.
pub fn decide(c: &Client, id: i64, approved: bool, reason: Option<String>) -> Result<(), ApiError> {
    let body = ApproveLeaveBody {
        approved,
        rejection_reason: if approved { None } else { reason },
    };
    LeaveServiceClient(c).approve_leave(id, &body).map(|_| ())
}

pub fn balances(
    c: &Client,
    employee_id: Option<i64>,
    year: Option<i32>,
) -> Result<Vec<Balance>, ApiError> {
    let q = ListLeaveBalancesQuery {
        employee_id: employee_id.map(Int64),
        year,
    };
    Ok(LeaveServiceClient(c).list_leave_balances(&q)?.balances)
}

/// Requests overlapping `from..=to` (`YYYY-MM-DD`).
pub fn calendar(c: &Client, from: &str, to: &str) -> Result<Vec<LeaveRequest>, ApiError> {
    let path = "/hr/leave/calendar";
    let v = get(
        c,
        path,
        &[("date_from", from.to_string()), ("date_to", to.to_string())],
    )?;
    parse(path, Value::Array(json::list(&v, &["requests"]).to_vec()))
}

pub fn overtime_requests(c: &Client) -> Result<Vec<OvertimeRequest>, ApiError> {
    Ok(OvertimeServiceClient(c)
        .list_overtime_requests(&ListOvertimeRequestsQuery::default())?
        .requests)
}

pub fn create_overtime(c: &Client, req: &CreateOvertimeRequestRequest) -> Result<(), ApiError> {
    OvertimeServiceClient(c)
        .create_overtime_request(req)
        .map(|_| ())
}

pub fn decide_overtime(c: &Client, id: i64, approved: bool) -> Result<(), ApiError> {
    let body = ApproveOvertimeBody {
        approved,
        multiplier_applied: None,
        rejection_reason: None,
    };
    OvertimeServiceClient(c)
        .approve_overtime(id, &body)
        .map(|_| ())
}
