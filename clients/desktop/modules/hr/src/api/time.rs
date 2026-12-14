//! Attendance, breaks, time entries, timesheets and the operations board.
//! Compat (`hr.compat.v1`) bodies are untyped and parsed here; breaks have no
//! contract at all and go through the REST helpers.

use crate::json;
use rtylr_api::contracts::hr::attendance::v1::{
    AttendanceClockInRequest, AttendanceClockOutRequest, AttendanceRecordPayload,
    AttendanceServiceClient, ListAttendanceQuery,
};
use rtylr_api::contracts::hr::compat::v1::{
    CompatibilityServiceClient, GetAvailabilityQuery, GetShiftsQuery, GetTimeEntriesQuery,
    GetTimesheetsQuery,
};
use rtylr_api::contracts::hr::department::v1::DepartmentServiceClient;
use rtylr_api::contracts::hr::payroll::v1::{ListPayrollQuery, PayrollServiceClient};
use rtylr_api::contracts::hr::staff::v1::{ListStaffQuery, StaffServiceClient};
use rtylr_api::contracts::hr::time_entry::v1::{
    CreateTimeEntryRequest, TimeEntryPayload, TimesheetPayload,
};
use rtylr_api::{ApiError, Client};
use serde_json::{json, Value};

fn compat(c: &Client) -> CompatibilityServiceClient<'_> {
    CompatibilityServiceClient(c)
}

fn parse_list<T: serde::de::DeserializeOwned>(
    path: &str,
    v: &Value,
    keys: &[&str],
) -> Result<Vec<T>, ApiError> {
    super::parse(path, Value::Array(json::list(v, keys).to_vec()))
}

// ---- Self ----------------------------------------------------------------------

/// The caller's own `hr_employees.id`, which differs from the hub user id.
pub fn my_employee_id(c: &Client) -> Result<i64, ApiError> {
    let v = compat(c).get_my_employee()?;
    let id = json::get(&v, "employee")
        .map(|e| json::i64(e, "id"))
        .unwrap_or(0);
    if id > 0 {
        Ok(id)
    } else {
        Err(ApiError::NotFound(None))
    }
}

// ---- Attendance ------------------------------------------------------------------

pub fn list_attendance(c: &Client) -> Result<Vec<AttendanceRecordPayload>, ApiError> {
    Ok(AttendanceServiceClient(c)
        .list_attendance(&ListAttendanceQuery::default())?
        .records)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    pub id: i64,
    pub name: String,
    pub is_default: bool,
}

/// Locations with a valid positive id, as the web filters them.
pub fn list_locations(c: &Client) -> Result<Vec<Location>, ApiError> {
    let v = compat(c).list_locations()?;
    Ok(json::list(&v, &["locations"])
        .iter()
        .filter_map(|l| {
            let id = json::i64(l, "id");
            (id > 0).then(|| Location {
                id,
                name: json::str(l, "name"),
                is_default: json::bool(l, "is_default"),
            })
        })
        .collect())
}

pub fn clock_in(
    c: &Client,
    method: &str,
    location_id: Option<i64>,
    pin: Option<String>,
) -> Result<(), ApiError> {
    AttendanceServiceClient(c).attendance_clock_in(&AttendanceClockInRequest {
        method: method.into(),
        location_id: location_id.map(Into::into),
        pin,
        ..Default::default()
    })?;
    Ok(())
}

pub fn clock_out(c: &Client, record_id: i64) -> Result<(), ApiError> {
    AttendanceServiceClient(c).attendance_clock_out(&AttendanceClockOutRequest {
        attendance_record_id: record_id.into(),
    })?;
    Ok(())
}

/// `PUT /hr/employees/me/pin`; the web sends the hub user id as `employee_id`.
pub fn set_pin(c: &Client, user_id: i64, pin: &str) -> Result<(), ApiError> {
    compat(c).update_employee_pin(&json!({ "employee_id": user_id, "pin": pin }))?;
    Ok(())
}

// ---- Breaks (no contract) -----------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct BreakLog {
    pub id: i64,
    pub employee_id: i64,
    pub staff_id: i64,
    pub staff_name: String,
    pub start: String,
    pub end: String,
    pub duration_min: Option<f64>,
    pub kind: String,
}

impl BreakLog {
    pub fn from_json(v: &Value) -> Self {
        Self {
            id: json::i64(v, "id"),
            employee_id: json::i64(v, "employee_id"),
            staff_id: json::i64(v, "staff_id"),
            staff_name: json::str(v, "staff_name"),
            start: json::str(v, "start"),
            end: json::str(v, "end"),
            duration_min: json::opt_f64(v, "duration_min"),
            kind: json::str(v, "type"),
        }
    }

    pub fn is_open(&self) -> bool {
        self.end.is_empty()
    }
}

const BREAKS: &str = "/hr/shifts/breaks";

pub fn list_breaks(c: &Client) -> Result<Vec<BreakLog>, ApiError> {
    let v = super::get(c, BREAKS, &[])?;
    Ok(json::list(&v, &["breaks"])
        .iter()
        .map(BreakLog::from_json)
        .collect())
}

pub fn start_break(
    c: &Client,
    staff_id: i64,
    staff_name: &str,
    kind: &str,
) -> Result<(), ApiError> {
    let mut body = json!({ "type": kind });
    if staff_id > 0 {
        body["staff_id"] = json!(staff_id);
    }
    if !staff_name.is_empty() {
        body["staff_name"] = json!(staff_name);
    }
    super::post(c, BREAKS, body)?;
    Ok(())
}

pub fn end_break(c: &Client, id: i64) -> Result<(), ApiError> {
    super::post(c, &format!("{BREAKS}/{id}/end"), json!({}))?;
    Ok(())
}

// ---- Time entries --------------------------------------------------------------------

pub fn list_time_entries(
    c: &Client,
    date: &str,
    employee_id: i64,
) -> Result<Vec<TimeEntryPayload>, ApiError> {
    let q = GetTimeEntriesQuery {
        date: Some(date.into()),
        employee_id: Some(employee_id.to_string()),
        ..Default::default()
    };
    let v = compat(c).get_time_entries(&q)?;
    parse_list("/hr/time-entries", &v, &["entries"])
}

pub fn create_time_entry(c: &Client, req: &CreateTimeEntryRequest) -> Result<(), ApiError> {
    let body = serde_json::to_value(req).map_err(|e| ApiError::Encode(e.to_string()))?;
    compat(c).create_time_entry(&body)?;
    Ok(())
}

pub fn delete_time_entry(c: &Client, id: i64) -> Result<(), ApiError> {
    compat(c).delete_time_entry(id)?;
    Ok(())
}

// ---- Timesheets ------------------------------------------------------------------------

pub fn list_timesheets(
    c: &Client,
    status: Option<String>,
) -> Result<Vec<TimesheetPayload>, ApiError> {
    let v = compat(c).get_timesheets(&GetTimesheetsQuery {
        status,
        ..Default::default()
    })?;
    parse_list("/hr/timesheets", &v, &["timesheets"])
}

pub fn get_timesheet(c: &Client, id: i64) -> Result<TimesheetPayload, ApiError> {
    let v = compat(c).get_timesheet(id)?;
    let inner = json::get(&v, "timesheet")
        .cloned()
        .ok_or(ApiError::NotFound(None))?;
    super::parse("/hr/timesheets/{id}", inner)
}

pub fn submit_timesheet(c: &Client, id: i64) -> Result<(), ApiError> {
    compat(c).submit_timesheet(id, &json!({}))?;
    Ok(())
}

pub fn approve_timesheet(c: &Client, id: i64) -> Result<(), ApiError> {
    compat(c).approve_timesheet(id, &json!({}))?;
    Ok(())
}

pub fn reject_timesheet(c: &Client, id: i64, reason: Option<String>) -> Result<(), ApiError> {
    let body = match reason {
        Some(r) => json!({ "rejection_reason": r }),
        None => json!({}),
    };
    compat(c).reject_timesheet(id, &body)?;
    Ok(())
}

// ---- Operations ------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct StaffRef {
    pub id: i64,
    pub name: String,
    pub department: String,
}

pub fn list_staff(c: &Client) -> Result<Vec<StaffRef>, ApiError> {
    let staff = StaffServiceClient(c).list_staff(&ListStaffQuery {
        search: Some(String::new()),
        department_id: Some(String::new()),
        status: Some(String::new()),
    })?;
    let departments = DepartmentServiceClient(c).list_departments()?.departments;
    Ok(staff
        .staff
        .into_iter()
        .map(|s| {
            let name = format!("{} {}", s.first_name, s.last_name)
                .trim()
                .to_string();
            StaffRef {
                id: s.id.get(),
                name: if name.is_empty() {
                    s.email.clone()
                } else {
                    name
                },
                department: departments
                    .iter()
                    .find(|d| d.id == s.department_id)
                    .map(|d| d.name.clone())
                    .unwrap_or_default(),
            }
        })
        .collect())
}

/// One payroll line as the operations labor tiles read it.
#[derive(Debug, Clone, PartialEq)]
pub struct LaborRow {
    pub staff_id: i64,
    pub hours: f64,
    pub base_pay: f64,
    pub overtime: f64,
    pub deductions: f64,
}

pub fn list_labor(c: &Client) -> Result<Vec<LaborRow>, ApiError> {
    let res = PayrollServiceClient(c).list_payroll(&ListPayrollQuery {
        period_label: Some(String::new()),
    })?;
    Ok(res
        .records
        .into_iter()
        .map(|r| LaborRow {
            staff_id: r.staff_id,
            hours: r.regular_hours + r.overtime_hours,
            base_pay: r.base_pay,
            overtime: r.overtime_pay,
            deductions: r.deductions,
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct SwapRequest {
    pub id: i64,
    pub requester: String,
    pub target: String,
    pub shift_day: String,
    pub reason: String,
    pub status: String,
}

pub fn list_swaps(c: &Client) -> Result<Vec<SwapRequest>, ApiError> {
    let v = compat(c).get_shifts(&GetShiftsQuery {
        view: Some("swaps".into()),
        ..Default::default()
    })?;
    Ok(json::list(&v, &["swaps"])
        .iter()
        .map(|s| SwapRequest {
            id: json::i64(s, "id"),
            requester: json::str(s, "requester"),
            target: json::str(s, "target"),
            shift_day: json::str(s, "shift_day"),
            reason: json::str(s, "reason"),
            status: Some(json::str(s, "status"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Pending".into()),
        })
        .collect())
}

pub fn create_swap(
    c: &Client,
    requester_id: i64,
    shift_day: &str,
    reason: &str,
) -> Result<(), ApiError> {
    compat(c)
        .upsert_shift(&json!({ "staff_id": requester_id, "date": shift_day, "notes": reason }))?;
    Ok(())
}

pub fn resolve_swap(c: &Client, id: i64, accepted: bool) -> Result<(), ApiError> {
    let status = if accepted { "accepted" } else { "rejected" };
    compat(c).update_shift(&json!({ "id": id, "status": status }))?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct AvailabilityRow {
    pub id: i64,
    pub staff_id: i64,
    pub day_of_week: Option<i64>,
    pub specific_date: String,
    pub is_available: bool,
    pub start_time: String,
    pub end_time: String,
}

pub fn list_availability(c: &Client) -> Result<Vec<AvailabilityRow>, ApiError> {
    let q = GetAvailabilityQuery {
        limit: Some(200),
        offset: Some(0),
        ..Default::default()
    };
    let v = compat(c).get_availability(&q)?;
    Ok(json::list(&v, &["entries"])
        .iter()
        .map(|a| AvailabilityRow {
            id: json::i64(a, "id"),
            staff_id: json::i64(a, "staff_id"),
            day_of_week: json::get(a, "day_of_week").map(|_| json::i64(a, "day_of_week")),
            specific_date: json::str(a, "specific_date"),
            // The server drops a false `is_available`; absent reads as false.
            is_available: json::bool(a, "is_available"),
            start_time: json::str(a, "start_time"),
            end_time: json::str(a, "end_time"),
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct OvertimeAlert {
    pub id: i64,
    pub staff_name: String,
    pub hours_this_week: f64,
    pub threshold: f64,
    pub triggered_at: String,
}

pub fn list_overtime_alerts(c: &Client) -> Result<Vec<OvertimeAlert>, ApiError> {
    let v = compat(c).get_shifts(&GetShiftsQuery {
        view: Some("overtime".into()),
        ..Default::default()
    })?;
    Ok(json::list(&v, &["alerts"])
        .iter()
        .map(|a| OvertimeAlert {
            id: json::i64(a, "id"),
            staff_name: json::str(a, "staff_name"),
            hours_this_week: json::f64(a, "hours_this_week"),
            threshold: json::f64(a, "threshold"),
            triggered_at: json::str(a, "triggered_at"),
        })
        .collect())
}

/// Hours policy from `/hr/config`, with the web's defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct HoursPolicy {
    pub weekly_hours: f64,
    pub overtime_after_hours: f64,
    pub currency: String,
}

pub fn hours_policy(c: &Client) -> Result<HoursPolicy, ApiError> {
    let v = compat(c).get_config()?;
    let cfg = json::get(&v, "config").cloned().unwrap_or(Value::Null);
    let currency = [
        json::str(&cfg, "currency"),
        json::str(&cfg, "default_currency"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_else(|| "USD".into());
    Ok(HoursPolicy {
        weekly_hours: json::opt_f64(&cfg, "weekly_hours").unwrap_or(40.0),
        overtime_after_hours: json::opt_f64(&cfg, "overtime_after_hours").unwrap_or(40.0),
        currency,
    })
}

#[cfg(test)]
mod tests {
    use super::BreakLog;
    use serde_json::json;

    #[test]
    fn break_rows_read_string_ids_and_open_state() {
        let b = BreakLog::from_json(
            &json!({"id": "4", "staff_name": "Ali", "start": "2026-12-10T12:00:00Z", "type": "Lunch"}),
        );
        assert_eq!(b.id, 4);
        assert!(b.is_open());
        let done = BreakLog::from_json(
            &json!({"id": 5, "end": "2026-12-10T12:30:00Z", "duration_min": 30}),
        );
        assert!(!done.is_open());
        assert_eq!(done.duration_min, Some(30.0));
    }
}
