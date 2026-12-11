//! Payroll runs, self-service pay slips and the payroll config. The web
//! calls the legacy `/hr/payroll/*` routes (the onekit RunsService is not
//! registered server-side), which the generated compat contract covers; the
//! bodies are untyped, so they are parsed into the RunsService payloads here.

use crate::api::parse;
use crate::json;
use rtylr_api::contracts::hr::compat::v1::{
    CompatibilityServiceClient, GetMyPayrollRunsQuery, GetPayrollRunsQuery,
};
use rtylr_api::{ApiError, Client};
use serde_json::{json as j, Value};

pub use rtylr_api::contracts::hr::employees::payroll::runs::v1::{
    PayrollEntryPayload as Entry, PayrollRunPayload as Run,
};

#[derive(Debug, Clone, Default)]
pub struct RunList {
    pub runs: Vec<Run>,
    pub total: i64,
}

fn runs_from(path: &str, v: Value) -> Result<RunList, ApiError> {
    let total = json::i64(&v, "total");
    let runs: Vec<Run> = parse(path, Value::Array(json::list(&v, &["runs"]).to_vec()))?;
    let total = if total > 0 { total } else { runs.len() as i64 };
    Ok(RunList { runs, total })
}

fn run_from(path: &str, v: Value) -> Result<Run, ApiError> {
    let run = json::get(&v, "run").cloned().unwrap_or(v);
    parse(path, run)
}

pub fn list_runs(c: &Client, limit: i64, offset: i64) -> Result<RunList, ApiError> {
    let q = GetPayrollRunsQuery {
        limit: Some(limit as i32),
        offset: Some(offset as i32),
        ..Default::default()
    };
    runs_from(
        "/hr/payroll/runs",
        CompatibilityServiceClient(c).get_payroll_runs(&q)?,
    )
}

pub fn get_run(c: &Client, id: i64) -> Result<Run, ApiError> {
    run_from(
        "/hr/payroll/runs/{id}",
        CompatibilityServiceClient(c).get_payroll_run(id)?,
    )
}

/// The caller's own approved/exported runs; the server resolves the employee.
pub fn list_my_runs(c: &Client, limit: i64, offset: i64) -> Result<RunList, ApiError> {
    let q = GetMyPayrollRunsQuery {
        limit: Some(limit as i32),
        offset: Some(offset as i32),
        ..Default::default()
    };
    runs_from(
        "/hr/payroll/my-runs",
        CompatibilityServiceClient(c).get_my_payroll_runs(&q)?,
    )
}

pub fn get_my_run(c: &Client, id: i64) -> Result<Run, ApiError> {
    run_from(
        "/hr/payroll/my-runs/{id}",
        CompatibilityServiceClient(c).get_my_payroll_run(id)?,
    )
}

pub fn trigger_run(c: &Client, period_start: &str, period_end: &str) -> Result<(), ApiError> {
    CompatibilityServiceClient(c)
        .trigger_payroll_run(&j!({ "period_start": period_start, "period_end": period_end }))
        .map(|_| ())
}

pub fn approve_run(c: &Client, id: i64) -> Result<(), ApiError> {
    CompatibilityServiceClient(c)
        .approve_payroll_run(id, &j!({ "run_id": id }))
        .map(|_| ())
}

/// Posts an approved run to the finance journal (HR→FIN-01).
pub fn export_run(c: &Client, id: i64) -> Result<(), ApiError> {
    CompatibilityServiceClient(c)
        .export_payroll_run(id, &j!({}))
        .map(|_| ())
}

#[derive(Debug, Clone, PartialEq)]
pub struct PayrollConfig {
    pub period: String,
    pub overtime_enabled: bool,
    pub pay_day_of_month: i64,
}

impl Default for PayrollConfig {
    fn default() -> Self {
        Self {
            period: "monthly".into(),
            overtime_enabled: false,
            pay_day_of_month: 28,
        }
    }
}

impl PayrollConfig {
    pub fn from_json(v: &Value) -> Self {
        let raw = json::get(v, "config").unwrap_or(v);
        let period = Some(json::str(raw, "period"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| json::str(raw, "period_type"));
        let day = json::i64(raw, "pay_day_of_month");
        Self {
            period: if period.is_empty() {
                "monthly".into()
            } else {
                period
            },
            overtime_enabled: json::bool(raw, "overtime_enabled"),
            pay_day_of_month: if json::get(raw, "pay_day_of_month").is_some() {
                day
            } else {
                28
            },
        }
    }
}

/// A missing config (404) means "not configured yet", shown as defaults.
pub fn get_config(c: &Client) -> Result<PayrollConfig, ApiError> {
    match CompatibilityServiceClient(c).get_payroll_config() {
        Ok(v) => Ok(PayrollConfig::from_json(&v)),
        Err(ApiError::NotFound(_)) => Ok(PayrollConfig::default()),
        Err(e) => Err(e),
    }
}

pub fn save_config(c: &Client, cfg: &PayrollConfig) -> Result<(), ApiError> {
    CompatibilityServiceClient(c)
        .update_payroll_config(&j!({
            "period_type": cfg.period,
            "pay_day_of_month": cfg.pay_day_of_month,
            "overtime_enabled": cfg.overtime_enabled,
        }))
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::{runs_from, PayrollConfig};
    use serde_json::json;

    #[test]
    fn parses_runs_with_string_ids() {
        let v = json!({"runs": [{"id": "3", "status": "draft", "total_net": 10.5,
            "entries": [{"id": "1", "employee_id": "9", "net_pay": 10.5}]}], "total": "1"});
        let list = runs_from("/x", v).unwrap();
        assert_eq!(list.total, 1);
        assert_eq!(list.runs[0].id.get(), 3);
        assert_eq!(list.runs[0].entries[0].employee_id.get(), 9);
    }

    #[test]
    fn config_reads_either_shape_with_defaults() {
        let c = PayrollConfig::from_json(
            &json!({"config": {"period_type": "weekly", "overtime_enabled": "true"}}),
        );
        assert_eq!(c.period, "weekly");
        assert!(c.overtime_enabled);
        assert_eq!(c.pay_day_of_month, 28);
        assert_eq!(
            PayrollConfig::from_json(&json!({})),
            PayrollConfig::default()
        );
    }
}
