//! Dashboard, reports, HR settings and the setup wizard.
//!
//! Non-contract or loosely-typed calls: `/hr/reports/generate` (compat, sent
//! as JSON), and the dashboard widgets endpoint, read raw because its `data`
//! entries arrive either as JSON objects or JSON-encoded strings.

use crate::config::HrConfig;
use crate::json;
use rtylr_api::contracts::hr::compat::v1::{
    CompatibilityServiceClient, GetEmployeesQuery, GetExpiringDocumentsQuery, GetShiftsQuery,
};
use rtylr_api::contracts::hr::dashboard::v1::DashboardServiceClient;
use rtylr_api::contracts::hr::department::v1::{CreateDepartmentRequest, DepartmentServiceClient};
use rtylr_api::contracts::hr::leave::v1::{LeaveServiceClient, ListLeaveBalancesQuery};
use rtylr_api::contracts::hr::staff::v1::{ListStaffQuery, StaffServiceClient};
use rtylr_api::contracts::hr::work_schedule::v1::{
    CreateWorkScheduleRequest, WorkScheduleServiceClient,
};
use rtylr_api::{ApiError, Client};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

// ---- Dashboard ---------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub total_staff: i64,
    pub on_shift_today: i64,
    pub pending_time_off: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    pub id: i64,
    pub widget_type: String,
    pub position_x: i64,
    pub position_y: i64,
    pub width: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Dashboard {
    pub stats: Stats,
    pub widgets: Vec<Widget>,
    /// Widget type → its payload, already decoded.
    pub data: BTreeMap<String, Value>,
}

pub fn dashboard(c: &Client) -> Result<Dashboard, ApiError> {
    let s = DashboardServiceClient(c).get_hr_dashboard()?.stats;
    let stats = Stats {
        total_staff: s.total_staff.get(),
        on_shift_today: s.on_shift_today.get(),
        pending_time_off: s.pending_time_off.get(),
    };
    let raw = crate::api::get(c, "/hr/dashboard/v1/dashboard/widgets", &[])?;
    let (widgets, data) = parse_widgets(&raw);
    Ok(Dashboard {
        stats,
        widgets,
        data,
    })
}

pub fn parse_widgets(raw: &Value) -> (Vec<Widget>, BTreeMap<String, Value>) {
    let widgets = json::array(raw, "widgets")
        .iter()
        .map(|w| Widget {
            id: json::i64(w, "id"),
            widget_type: json::str(w, "widget_type"),
            position_x: json::i64(w, "position_x"),
            position_y: json::i64(w, "position_y"),
            width: json::i64(w, "width"),
        })
        .collect();
    let mut data = BTreeMap::new();
    if let Some(Value::Object(map)) = json::get(raw, "data") {
        for (k, entry) in map {
            let payload = match json::get(entry, "data") {
                Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::Null),
                Some(v) => v.clone(),
                None => Value::Null,
            };
            if !payload.is_null() {
                data.insert(k.clone(), payload);
            }
        }
    }
    (widgets, data)
}

/// Reads `snake_case` or `camelCase` numbers from a widget payload.
pub fn num(v: &Value, snake: &str, camel: &str) -> f64 {
    json::opt_f64(v, snake)
        .or_else(|| json::opt_f64(v, camel))
        .unwrap_or(0.0)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StaffLite {
    pub id: i64,
    pub name: String,
    pub role: String,
    pub status: String,
    pub employment_type: String,
    pub start_date: String,
}

pub fn staff(c: &Client) -> Result<Vec<StaffLite>, ApiError> {
    let q = ListStaffQuery {
        search: Some(String::new()),
        department_id: Some(String::new()),
        status: Some(String::new()),
    };
    let res = StaffServiceClient(c).list_staff(&q)?;
    Ok(res
        .staff
        .into_iter()
        .map(|s| StaffLite {
            id: s.id.get(),
            name: {
                let n = format!("{} {}", s.first_name, s.last_name)
                    .trim()
                    .to_string();
                if n.is_empty() {
                    s.email.clone()
                } else {
                    n
                }
            },
            role: s.role,
            status: s.status,
            employment_type: s.employment_type,
            start_date: s.start_date,
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct LeaveLine {
    pub kind: String,
    pub used: f64,
    pub entitled: f64,
    pub remaining: f64,
}

/// The caller's own leave balances for `year`, labelled with type names.
pub fn my_leave_balances(c: &Client, year: i32) -> Result<Vec<LeaveLine>, ApiError> {
    let me = CompatibilityServiceClient(c).get_my_employee()?;
    let id = json::get(&me, "employee")
        .map(|e| json::i64(e, "id"))
        .unwrap_or(0);
    if id == 0 {
        return Ok(vec![]);
    }
    let leave = LeaveServiceClient(c);
    let balances = leave.list_leave_balances(&ListLeaveBalancesQuery {
        employee_id: Some(id.into()),
        year: Some(year),
    })?;
    let types = leave.list_leave_types()?;
    Ok(balances
        .balances
        .into_iter()
        .map(|b| LeaveLine {
            kind: types
                .leave_types
                .iter()
                .find(|t| t.id == b.leave_type_id && !t.name.is_empty())
                .map(|t| t.name.clone())
                .unwrap_or_else(|| format!("#{}", b.leave_type_id)),
            used: b.used_days,
            entitled: b.entitled_days,
            remaining: b.remaining_days,
        })
        .collect())
}

pub fn expiring_documents(c: &Client, days: i32) -> Result<usize, ApiError> {
    let q = GetExpiringDocumentsQuery {
        days: Some(days),
        ..Default::default()
    };
    let v = CompatibilityServiceClient(c).get_expiring_documents(&q)?;
    Ok(json::list(&v, &["documents"]).len())
}

pub fn overtime_alerts(c: &Client) -> Result<usize, ApiError> {
    let q = GetShiftsQuery {
        view: Some("overtime".into()),
        ..Default::default()
    };
    let v = CompatibilityServiceClient(c).get_shifts(&q)?;
    Ok(json::list(&v, &["alerts"]).len())
}

// ---- Reports ---------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct ReportRequest {
    pub report_type: String,
    pub date_from: String,
    pub date_to: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub report_type: String,
    pub generated_at: i64,
    pub columns: Vec<String>,
    pub rows: Vec<Map<String, Value>>,
}

pub fn generate_report(c: &Client, r: &ReportRequest) -> Result<Report, ApiError> {
    let body = json!({ "request": {
        "report_type": r.report_type,
        "date_from": r.date_from,
        "date_to": r.date_to,
        "format": "json",
    }});
    let v = crate::api::post(c, "/hr/reports/generate", body)?;
    Ok(parse_report(&v))
}

pub fn parse_report(v: &Value) -> Report {
    let root = json::get(v, "report").unwrap_or(v);
    // The typed contract carries the table as a JSON string in `data`.
    let decoded;
    let table = match json::get(root, "data") {
        Some(Value::String(s)) if json::get(root, "rows").is_none() => {
            decoded = serde_json::from_str::<Value>(s).unwrap_or(Value::Null);
            &decoded
        }
        _ => root,
    };
    let rows: Vec<Map<String, Value>> = json::list(table, &["rows"])
        .iter()
        .filter_map(|r| r.as_object().cloned())
        .collect();
    let mut columns = json::strings(table, "columns");
    if columns.is_empty() {
        if let Some(first) = rows.first() {
            columns = first.keys().cloned().collect();
        }
    }
    Report {
        report_type: json::str(root, "report_type"),
        generated_at: json::i64(root, "generated_at"),
        columns,
        rows,
    }
}

// ---- HR settings ---------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct HrSettings {
    pub work_week_start: String,
    pub weekly_hours: f64,
    pub overtime_after_hours: f64,
    pub pto_policy_days: f64,
    pub currency: String,
    pub industry: String,
}

pub const SETTINGS_CURRENCIES: [&str; 3] = ["USD", "EUR", "GBP"];

impl HrSettings {
    /// `/hr/config` lacks most of these; fall back like the web's schema.
    pub fn from_config(raw: &Value) -> Self {
        let wws = json::str(raw, "work_week_start");
        let currency = [
            json::str(raw, "currency"),
            json::str(raw, "default_currency"),
        ]
        .into_iter()
        .find(|c| !c.is_empty())
        .unwrap_or_default();
        Self {
            work_week_start: if wws == "Sunday" {
                wws
            } else {
                "Monday".into()
            },
            weekly_hours: json::opt_f64(raw, "weekly_hours").unwrap_or(40.0),
            overtime_after_hours: json::opt_f64(raw, "overtime_after_hours").unwrap_or(40.0),
            pto_policy_days: json::opt_f64(raw, "pto_policy_days").unwrap_or(20.0),
            currency: if SETTINGS_CURRENCIES.contains(&currency.as_str()) {
                currency
            } else {
                "USD".into()
            },
            industry: json::str(raw, "industry"),
        }
    }

    pub fn to_payload(&self) -> Value {
        json!({
            "default_currency": self.currency,
            "work_week_start": self.work_week_start,
            "overtime_after_hours": self.overtime_after_hours,
            "pto_policy_days": self.pto_policy_days,
            "currency": self.currency,
            "weekly_hours": self.weekly_hours,
            "industry": self.industry,
        })
    }
}

pub fn save_settings(c: &Client, s: &HrSettings) -> Result<HrConfig, ApiError> {
    CompatibilityServiceClient(c).update_config(&s.to_payload())?;
    crate::config::fetch(c)
}

/// Partial `PUT /hr/config`; returns the stored config.
pub fn upsert_config(c: &Client, patch: Value) -> Result<HrConfig, ApiError> {
    let v = CompatibilityServiceClient(c).update_config(&patch)?;
    match json::get(&v, "config") {
        Some(cfg) => Ok(HrConfig::from_json(cfg)),
        None => crate::config::fetch(c),
    }
}

// ---- Setup wizard ---------------------------------------------------------------

pub const STEP_KEYS: [&str; 8] = [
    "company_profile",
    "work_schedule",
    "org_structure",
    "locations",
    "roles_permissions",
    "payroll",
    "notifications",
    "employees",
];

#[derive(Debug, Clone, Default)]
pub struct SetupStatus {
    pub completed: Vec<String>,
    pub config: HrConfig,
}

pub fn setup_status(c: &Client) -> Result<SetupStatus, ApiError> {
    let v = CompatibilityServiceClient(c).get_setup_status()?;
    let completed = json::array(&v, "steps")
        .iter()
        .filter(|s| json::get(s, "completed_at").is_some())
        .map(|s| json::str(s, "step_key"))
        .collect();
    let config = crate::config::fetch(c)?;
    Ok(SetupStatus { completed, config })
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkSchedule {
    pub name: String,
    pub working_days: Vec<String>,
    pub start_time: String,
    pub end_time: String,
    pub break_minutes: i32,
    pub contracted_hours_per_week: f64,
    pub daily_ot_threshold_minutes: i32,
    pub weekly_ot_threshold_minutes: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewLocation {
    pub name: String,
    pub address: String,
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StepData {
    None,
    Company {
        name: String,
        timezone: String,
        currency: String,
    },
    Schedule(WorkSchedule),
    Departments(Vec<String>),
    Locations(Vec<NewLocation>),
    Payroll {
        period: String,
        pay_day_of_month: i32,
        overtime: bool,
    },
}

/// Mirrors the web's `persistSetupStepData`, then ticks the step.
pub fn complete_step(c: &Client, key: &str, data: &StepData) -> Result<(), ApiError> {
    let compat = CompatibilityServiceClient(c);
    match data {
        StepData::None => {}
        StepData::Company {
            name,
            timezone,
            currency,
        } => {
            compat.update_config(&json!({
                "company_name": name, "default_currency": currency, "default_timezone": timezone,
            }))?;
        }
        StepData::Schedule(s) => {
            let res =
                WorkScheduleServiceClient(c).create_work_schedule(&CreateWorkScheduleRequest {
                    name: s.name.clone(),
                    working_days: s.working_days.clone(),
                    start_time: s.start_time.clone(),
                    end_time: s.end_time.clone(),
                    break_minutes: s.break_minutes,
                    contracted_hours_per_week: s.contracted_hours_per_week,
                    daily_ot_threshold_minutes: s.daily_ot_threshold_minutes,
                    weekly_ot_threshold_minutes: s.weekly_ot_threshold_minutes,
                })?;
            let id = res.schedule.id.get();
            if id != 0 {
                compat.update_config(&json!({ "default_work_schedule_id": id.to_string() }))?;
            }
        }
        StepData::Departments(names) => {
            let client = DepartmentServiceClient(c);
            for name in names {
                client.create_department(&CreateDepartmentRequest {
                    name: name.clone(),
                    ..Default::default()
                })?;
            }
        }
        StepData::Locations(locations) => {
            for (i, l) in locations.iter().enumerate() {
                let mut body =
                    json!({ "name": l.name, "address": l.address, "is_default": i == 0 });
                if let Some(tz) = &l.timezone {
                    body["timezone"] = json!(tz);
                }
                compat.create_location(&body)?;
            }
        }
        StepData::Payroll {
            period,
            pay_day_of_month,
            overtime,
        } => {
            compat.update_payroll_config(&json!({
                "period_type": period, "pay_day_of_month": pay_day_of_month, "overtime_enabled": overtime,
            }))?;
        }
    }
    compat.complete_setup_step(key, &json!({}))?;
    Ok(())
}

/// Writes the completion marker that releases the HR app.
pub fn finish_setup(c: &Client, now_unix: i64) -> Result<HrConfig, ApiError> {
    upsert_config(c, json!({ "setup_completed_at": now_unix.to_string() }))
}

#[derive(Debug, Clone, PartialEq)]
pub struct EmployeeRow {
    pub name: String,
    pub job_title: String,
    pub contract_type: String,
    pub status: String,
}

pub fn first_employees(c: &Client) -> Result<Vec<EmployeeRow>, ApiError> {
    let q = GetEmployeesQuery {
        limit: Some(50),
        offset: Some(0),
        ..Default::default()
    };
    let v = CompatibilityServiceClient(c).get_employees(&q)?;
    Ok(json::list(&v, &["employees"])
        .iter()
        .map(|e| {
            let name = format!(
                "{} {}",
                json::str(e, "first_name"),
                json::str(e, "last_name")
            )
            .trim()
            .to_string();
            let contract = Some(json::str(e, "contract_type"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| json::str(e, "employment_type"));
            EmployeeRow {
                name: if name.is_empty() {
                    json::str(e, "email")
                } else {
                    name
                },
                job_title: json::str(e, "job_title"),
                contract_type: contract,
                status: json::str(e, "status"),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{parse_report, parse_widgets, HrSettings};
    use serde_json::json;

    #[test]
    fn widget_data_accepts_objects_and_encoded_strings() {
        let raw = json!({
            "widgets": [{"id": "3", "widget_type": "headcount", "position_x": 0, "position_y": 1, "width": 4}],
            "data": {
                "headcount": {"widget_type": "headcount", "data": "{\"total\": 5}"},
                "team_attendance": {"data": {"present": 2}},
                "broken": {"data": "not json"}
            }
        });
        let (widgets, data) = parse_widgets(&raw);
        assert_eq!(widgets[0].id, 3);
        assert_eq!(data["headcount"]["total"], 5);
        assert_eq!(data["team_attendance"]["present"], 2);
        assert!(!data.contains_key("broken"));
    }

    #[test]
    fn reports_read_direct_and_wrapped_payloads() {
        let direct = parse_report(
            &json!({"report_type": "headcount", "generated_at": 10, "columns": ["a"], "rows": [{"a": 1}]}),
        );
        assert_eq!(direct.columns, vec!["a"]);
        assert_eq!(direct.rows.len(), 1);
        let wrapped = parse_report(
            &json!({"report": {"report_type": "turnover", "data": "{\"rows\":[{\"x\":1,\"y\":2}]}"}}),
        );
        assert_eq!(wrapped.report_type, "turnover");
        assert_eq!(wrapped.columns, vec!["x", "y"]);
    }

    #[test]
    fn settings_fall_back_to_web_defaults() {
        let s = HrSettings::from_config(&json!({"default_currency": "EUR"}));
        assert_eq!(s.currency, "EUR");
        assert_eq!(s.work_week_start, "Monday");
        assert_eq!(s.weekly_hours, 40.0);
        assert_eq!(s.pto_policy_days, 20.0);
        assert_eq!(
            HrSettings::from_config(&json!({"currency": "JPY"})).currency,
            "USD"
        );
        assert_eq!(s.to_payload()["default_currency"], "EUR");
    }
}
