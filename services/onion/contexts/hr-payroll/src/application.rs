use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Datelike, NaiveDate};
use onion_hr_core::application::CoreService;
use onion_platform::tenant::TenantResolver;

use crate::domain::{
    calculate_annual_base_pay, calculate_monthly_base_pay, calculate_overtime_pay,
    calculate_pay_cents, cents_to_dollars, round_to_cents, EmployeePayInfo, LegacyPayrollRecord,
    NotificationEvent, OvertimeSummary, PayrollConfigRecord, PayrollEntryRecord, PayrollError,
    PayrollJournalEntry, PayrollRecordInput, PayrollRunRecord, ShiftSummary, StaffPayRates,
    TimesheetSummary,
};

#[async_trait]
pub trait PayrollRepository: Send + Sync {
    async fn get_payroll_config(
        &self,
        business_id: i64,
    ) -> Result<Option<PayrollConfigRecord>, PayrollError>;
    async fn upsert_payroll_config(
        &self,
        business_id: i64,
        config: &PayrollConfigRecord,
    ) -> Result<(), PayrollError>;
    async fn list_all_payroll_configs(&self) -> Result<Vec<PayrollConfigRecord>, PayrollError>;
    async fn list_payroll_runs(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<PayrollRunRecord>, i64), PayrollError>;
    async fn get_payroll_run(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<Option<PayrollRunRecord>, PayrollError>;
    async fn get_payroll_run_by_period(
        &self,
        business_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<Option<PayrollRunRecord>, PayrollError>;
    async fn create_payroll_run_with_entries(
        &self,
        business_id: i64,
        run: PayrollRunRecord,
        entries: Vec<PayrollEntryRecord>,
    ) -> Result<(PayrollRunRecord, Vec<PayrollEntryRecord>), PayrollError>;
    async fn list_payroll_entries(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<Vec<PayrollEntryRecord>, PayrollError>;
    async fn list_payroll_entries_by_run(
        &self,
        business_id: i64,
        run_ids: &[i64],
    ) -> Result<HashMap<i64, Vec<PayrollEntryRecord>>, PayrollError>;
    async fn count_payroll_entries_by_run(
        &self,
        business_id: i64,
        run_ids: &[i64],
    ) -> Result<HashMap<i64, i64>, PayrollError>;
    async fn list_payroll_runs_for_employee(
        &self,
        business_id: i64,
        employee_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<PayrollRunRecord>, i64), PayrollError>;
    async fn get_payroll_entry_for_employee(
        &self,
        business_id: i64,
        run_id: i64,
        employee_id: i64,
    ) -> Result<Option<PayrollEntryRecord>, PayrollError>;
    async fn set_payroll_run_approved(
        &self,
        business_id: i64,
        run_id: i64,
        approver_id: i64,
    ) -> Result<(), PayrollError>;
    async fn set_payroll_run_exported(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<(), PayrollError>;
    async fn claim_payroll_run_for_export(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<(), PayrollError>;
    async fn release_payroll_run_export_claim(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<(), PayrollError>;
    async fn count_inactive_payroll_employees(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<i64, PayrollError>;
    async fn list_approved_timesheet_summaries(
        &self,
        business_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<Vec<TimesheetSummary>, PayrollError>;
    async fn list_approved_overtime_summaries(
        &self,
        business_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<Vec<OvertimeSummary>, PayrollError>;
    async fn list_employee_pay_info(
        &self,
        business_id: i64,
    ) -> Result<Vec<EmployeePayInfo>, PayrollError>;
    async fn get_overtime_config(&self, business_id: i64) -> Result<Option<f64>, PayrollError>;

    async fn list_payroll_records(
        &self,
        business_id: i64,
        period_label: &str,
    ) -> Result<Vec<LegacyPayrollRecord>, PayrollError>;
    async fn get_completed_shifts_for_period(
        &self,
        business_id: i64,
        period_start: NaiveDate,
        period_end: NaiveDate,
    ) -> Result<Vec<ShiftSummary>, PayrollError>;
    async fn get_staff_pay_rates_by_ids(
        &self,
        business_id: i64,
        staff_ids: &[i64],
    ) -> Result<HashMap<i64, StaffPayRates>, PayrollError>;
    async fn get_default_overtime_multiplier(
        &self,
        business_id: i64,
    ) -> Result<Option<f64>, PayrollError>;
    async fn create_payroll_records(
        &self,
        business_id: i64,
        records: &[PayrollRecordInput],
    ) -> Result<i32, PayrollError>;
    async fn mark_payroll_paid(
        &self,
        business_id: i64,
        payroll_id: i64,
    ) -> Result<(), PayrollError>;
}

#[async_trait]
pub trait FinanceJournalPoster: Send + Sync {
    async fn post_payroll_journal(&self, entry: PayrollJournalEntry) -> Result<(), PayrollError>;
}

#[async_trait]
pub trait NotificationDispatcher: Send + Sync {
    async fn dispatch(&self, event: NotificationEvent) -> Result<(), String>;
}

pub struct NoopFinancePoster;

#[async_trait]
impl FinanceJournalPoster for NoopFinancePoster {
    async fn post_payroll_journal(&self, _entry: PayrollJournalEntry) -> Result<(), PayrollError> {
        Err(PayrollError::FinanceIntegrationUnavailable)
    }
}

pub struct NoopNotifier;

#[async_trait]
impl NotificationDispatcher for NoopNotifier {
    async fn dispatch(&self, _event: NotificationEvent) -> Result<(), String> {
        Ok(())
    }
}

pub struct PayrollService {
    repository: Arc<dyn PayrollRepository>,
    tenant: Arc<dyn TenantResolver>,
    core: Option<Arc<CoreService>>,
    finance_poster: Arc<dyn FinanceJournalPoster>,
    notifier: Arc<dyn NotificationDispatcher>,
}

impl PayrollService {
    pub fn new(
        repository: Arc<dyn PayrollRepository>,
        tenant: Arc<dyn TenantResolver>,
        core: Option<Arc<CoreService>>,
    ) -> Self {
        Self {
            repository,
            tenant,
            core,
            finance_poster: Arc::new(NoopFinancePoster),
            notifier: Arc::new(NoopNotifier),
        }
    }

    pub fn with_finance_poster(mut self, poster: Arc<dyn FinanceJournalPoster>) -> Self {
        self.finance_poster = poster;
        self
    }

    pub fn set_finance_poster(&mut self, poster: Arc<dyn FinanceJournalPoster>) {
        self.finance_poster = poster;
    }

    pub fn with_notifier(mut self, notifier: Arc<dyn NotificationDispatcher>) -> Self {
        self.notifier = notifier;
        self
    }

    pub fn set_notifier(&mut self, notifier: Arc<dyn NotificationDispatcher>) {
        self.notifier = notifier;
    }

    pub fn core(&self) -> Option<&Arc<CoreService>> {
        self.core.as_ref()
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, PayrollError> {
        let core = self
            .core
            .as_ref()
            .ok_or_else(|| PayrollError::Other("hr core unavailable".to_string()))?;
        core.get_employee_id_by_user_id(business_id, user_id)
            .await
            .map_err(|error| PayrollError::Other(error.to_string()))
    }

    pub async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, PayrollError> {
        let core = self
            .core
            .as_ref()
            .ok_or_else(|| PayrollError::Other("hr core unavailable".to_string()))?;
        core.has_permission(business_id, employee_id, permission_key)
            .await
            .map_err(|error| PayrollError::Other(error.to_string()))
    }

    pub async fn has_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, PayrollError> {
        let core = self
            .core
            .as_ref()
            .ok_or_else(|| PayrollError::Other("hr core unavailable".to_string()))?;
        core.has_role(business_id, employee_id, role_id)
            .await
            .map_err(|error| PayrollError::Other(error.to_string()))
    }

    pub async fn get_payroll_config(
        &self,
        business_id: i64,
    ) -> Result<PayrollConfigRecord, PayrollError> {
        self.repository
            .get_payroll_config(business_id)
            .await?
            .ok_or(PayrollError::PayrollNotConfigured)
    }

    pub async fn upsert_payroll_config(
        &self,
        business_id: i64,
        mut config: PayrollConfigRecord,
    ) -> Result<(), PayrollError> {
        if config.period_type.is_empty() {
            config.period_type = "monthly".to_string();
        }
        if config.pay_day_of_month <= 0 || config.pay_day_of_month > 28 {
            config.pay_day_of_month = 28;
        }
        self.repository
            .upsert_payroll_config(business_id, &config)
            .await
    }

    pub async fn list_payroll_runs(
        &self,
        business_id: i64,
        mut limit: i32,
        offset: i32,
    ) -> Result<(Vec<PayrollRunRecord>, i64), PayrollError> {
        if limit <= 0 {
            limit = 20;
        }
        if limit > 100 {
            limit = 100;
        }
        self.repository
            .list_payroll_runs(business_id, limit, offset)
            .await
    }

    pub async fn get_payroll_run(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<(PayrollRunRecord, Vec<PayrollEntryRecord>), PayrollError> {
        let run = self
            .repository
            .get_payroll_run(business_id, run_id)
            .await?
            .ok_or(PayrollError::PayrollRunNotFound)?;
        let entries = self
            .repository
            .list_payroll_entries(business_id, run_id)
            .await?;
        Ok((run, entries))
    }

    pub async fn list_payroll_entries_by_run(
        &self,
        business_id: i64,
        run_ids: &[i64],
    ) -> Result<HashMap<i64, Vec<PayrollEntryRecord>>, PayrollError> {
        self.repository
            .list_payroll_entries_by_run(business_id, run_ids)
            .await
    }

    pub async fn count_payroll_entries_by_run(
        &self,
        business_id: i64,
        run_ids: &[i64],
    ) -> Result<HashMap<i64, i64>, PayrollError> {
        self.repository
            .count_payroll_entries_by_run(business_id, run_ids)
            .await
    }

    pub async fn list_my_payroll_runs(
        &self,
        business_id: i64,
        employee_id: i64,
        mut limit: i32,
        offset: i32,
    ) -> Result<(Vec<PayrollRunRecord>, i64), PayrollError> {
        if limit <= 0 {
            limit = 20;
        }
        if limit > 100 {
            limit = 100;
        }
        self.repository
            .list_payroll_runs_for_employee(business_id, employee_id, limit, offset)
            .await
    }

    pub async fn get_my_payroll_run(
        &self,
        business_id: i64,
        run_id: i64,
        employee_id: i64,
    ) -> Result<(PayrollRunRecord, PayrollEntryRecord), PayrollError> {
        let run = self
            .repository
            .get_payroll_run(business_id, run_id)
            .await?
            .ok_or(PayrollError::PayrollRunNotFound)?;
        if run.status != "approved" && run.status != "exported" {
            return Err(PayrollError::PayrollRunNotFound);
        }
        let entry = self
            .repository
            .get_payroll_entry_for_employee(business_id, run_id, employee_id)
            .await?
            .ok_or(PayrollError::PayrollRunNotFound)?;
        Ok((run, entry))
    }

    pub async fn trigger_payroll_run(
        &self,
        business_id: i64,
        created_by: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<(PayrollRunRecord, Vec<PayrollEntryRecord>), PayrollError> {
        let start_date = NaiveDate::parse_from_str(period_start, "%Y-%m-%d")
            .map_err(|_| PayrollError::InvalidDateRange)?;
        let end_date = NaiveDate::parse_from_str(period_end, "%Y-%m-%d")
            .map_err(|_| PayrollError::InvalidDateRange)?;
        if end_date < start_date {
            return Err(PayrollError::InvalidDateRange);
        }
        if self
            .repository
            .get_payroll_run_by_period(business_id, period_start, period_end)
            .await?
            .is_some()
        {
            return Err(PayrollError::PayrollRunAlreadyExists);
        }
        let config = self
            .repository
            .get_payroll_config(business_id)
            .await?
            .ok_or(PayrollError::PayrollNotConfigured)?;
        let timesheets = self
            .repository
            .list_approved_timesheet_summaries(business_id, period_start, period_end)
            .await?;
        let mut overtime_summaries = Vec::new();
        let mut default_multiplier = 0.0;
        if config.overtime_enabled {
            let multiplier = self
                .repository
                .get_overtime_config(business_id)
                .await?
                .ok_or(PayrollError::OvertimeConfigMissing)?;
            default_multiplier = multiplier;
            overtime_summaries = self
                .repository
                .list_approved_overtime_summaries(business_id, period_start, period_end)
                .await?;
        }
        let employees = self.repository.list_employee_pay_info(business_id).await?;
        let ts_map: HashMap<i64, i32> = timesheets
            .into_iter()
            .map(|summary| (summary.employee_id, summary.total_minutes))
            .collect();
        let ot_map: HashMap<i64, OvertimeSummary> = overtime_summaries
            .into_iter()
            .map(|summary| (summary.employee_id, summary))
            .collect();
        let mut entries = Vec::with_capacity(employees.len());
        let mut total_gross_cents = 0_i64;
        let mut total_net_cents = 0_i64;
        for employee in employees {
            let hours_worked =
                ts_map.get(&employee.employee_id).copied().unwrap_or(0) as f64 / 60.0;
            let overtime = ot_map.get(&employee.employee_id);
            let overtime_minutes = overtime.map(|value| value.total_minutes).unwrap_or(0);
            let weighted_minutes = overtime.map(|value| value.weighted_minutes).unwrap_or(0.0);
            let unweighted_minutes = overtime
                .map(|value| value.unweighted_minutes)
                .unwrap_or(0.0);
            let overtime_hours = overtime_minutes as f64 / 60.0;
            let hourly_rate_dollars = cents_to_dollars(employee.hourly_rate_cents);
            let monthly_salary_dollars = cents_to_dollars(employee.monthly_salary_cents);
            let base_pay = match employee.pay_type.as_str() {
                "hourly" => {
                    let mut regular_hours = hours_worked - overtime_hours;
                    if regular_hours < 0.0 {
                        regular_hours = 0.0;
                    }
                    regular_hours * hourly_rate_dollars
                }
                _ => calculate_monthly_base_pay(monthly_salary_dollars, start_date, end_date),
            };
            let mut overtime_pay = 0.0;
            if config.overtime_enabled && overtime_hours > 0.0 {
                if hourly_rate_dollars <= 0.0 {
                    return Err(PayrollError::OvertimeRateMissing);
                }
                overtime_pay = calculate_overtime_pay(
                    hourly_rate_dollars,
                    weighted_minutes,
                    unweighted_minutes,
                    default_multiplier,
                );
            }
            let (base_pay_cents, overtime_pay_cents, net_pay_cents) =
                calculate_pay_cents(base_pay, overtime_pay);
            let gross_pay_cents = net_pay_cents;
            entries.push(PayrollEntryRecord {
                owner_id: business_id,
                employee_id: employee.employee_id,
                hours_worked,
                overtime_hours,
                base_pay_cents,
                overtime_pay_cents,
                bonuses_cents: 0,
                deductions_cents: 0,
                net_pay_cents,
                ..Default::default()
            });
            total_gross_cents += gross_pay_cents;
            total_net_cents += net_pay_cents;
        }
        let run = PayrollRunRecord {
            owner_id: business_id,
            business_id,
            period_start: period_start.to_string(),
            period_end: period_end.to_string(),
            status: "in_review".to_string(),
            created_by,
            total_gross_cents,
            total_net_cents,
            ..Default::default()
        };
        self.repository
            .create_payroll_run_with_entries(business_id, run, entries)
            .await
    }

    pub async fn approve_payroll_run(
        &self,
        business_id: i64,
        run_id: i64,
        approver_user_id: i64,
        has_dash_payroll_manage: bool,
    ) -> Result<(), PayrollError> {
        let run = self
            .repository
            .get_payroll_run(business_id, run_id)
            .await?
            .ok_or(PayrollError::PayrollRunNotFound)?;
        if run.status != "in_review" {
            return Err(PayrollError::PayrollRunNotApprovable);
        }
        if run.created_by == approver_user_id {
            return Err(PayrollError::PayrollSelfApproval);
        }
        if self
            .repository
            .count_inactive_payroll_employees(business_id, run_id)
            .await?
            > 0
        {
            return Err(PayrollError::PayrollEmployeeInactive);
        }
        if has_dash_payroll_manage {
            return self
                .repository
                .set_payroll_run_approved(business_id, run_id, approver_user_id)
                .await;
        }
        let core = self
            .core
            .as_ref()
            .ok_or(PayrollError::ApprovalChainNotConfigured)?;
        let chain = core
            .get_approval_chain(business_id, "payroll")
            .await
            .map_err(|error| PayrollError::Other(error.to_string()))?;
        let Some(chain) = chain else {
            return Err(PayrollError::ApprovalChainNotConfigured);
        };
        if chain.levels.is_empty() || chain.levels.len() != 1 {
            return Err(PayrollError::PayrollApprovalChainInvalid);
        }
        let employee_id = core
            .get_employee_id_by_user_id(business_id, approver_user_id)
            .await
            .map_err(|error| PayrollError::Other(error.to_string()))?;
        let level = &chain.levels[0];
        let allowed = if level.level_order > 0 && level.level_order != 1 {
            false
        } else if level.approver_employee_id > 0 && level.approver_employee_id == employee_id {
            true
        } else if level.approver_role_id <= 0 {
            false
        } else {
            core.has_role(business_id, employee_id, level.approver_role_id)
                .await
                .map_err(|error| PayrollError::Other(error.to_string()))?
        };
        if !allowed {
            return Err(PayrollError::PayrollApproverNotAllowed);
        }
        self.repository
            .set_payroll_run_approved(business_id, run_id, approver_user_id)
            .await
    }

    pub async fn export_payroll_to_finance(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<(), PayrollError> {
        let run = self
            .repository
            .get_payroll_run(business_id, run_id)
            .await?
            .ok_or(PayrollError::PayrollRunNotFound)?;
        if self
            .repository
            .count_inactive_payroll_employees(business_id, run_id)
            .await?
            > 0
        {
            return Err(PayrollError::PayrollEmployeeInactive);
        }
        self.repository
            .claim_payroll_run_for_export(business_id, run_id)
            .await?;
        if self
            .repository
            .count_inactive_payroll_employees(business_id, run_id)
            .await?
            > 0
        {
            self.release_export_claim(business_id, run_id).await;
            return Err(PayrollError::PayrollEmployeeInactive);
        }
        let entry = PayrollJournalEntry {
            owner_id: business_id,
            business_id: run.business_id,
            run_id,
            period_start: run.period_start.clone(),
            period_end: run.period_end.clone(),
            total_gross: cents_to_dollars(run.total_gross_cents),
            total_net: cents_to_dollars(run.total_net_cents),
        };
        if let Err(error) = self.finance_poster.post_payroll_journal(entry).await {
            self.release_export_claim(business_id, run_id).await;
            return Err(error);
        }
        if let Err(error) = self
            .repository
            .set_payroll_run_exported(business_id, run_id)
            .await
        {
            return Err(error);
        }
        let entries = match self
            .repository
            .list_payroll_entries(business_id, run_id)
            .await
        {
            Ok(entries) => entries,
            Err(_) => return Ok(()),
        };
        for entry in entries {
            let mut payload = serde_json::Map::new();
            payload.insert("run_id".to_string(), serde_json::json!(run_id));
            payload.insert(
                "employee_id".to_string(),
                serde_json::json!(entry.employee_id),
            );
            payload.insert(
                "net_pay".to_string(),
                serde_json::json!(cents_to_dollars(entry.net_pay_cents)),
            );
            payload.insert(
                "period_start".to_string(),
                serde_json::json!(run.period_start),
            );
            payload.insert("period_end".to_string(), serde_json::json!(run.period_end));
            let _ = self
                .notifier
                .dispatch(NotificationEvent {
                    owner_id: business_id,
                    event_type: "payroll.payslip".to_string(),
                    subject: "Your pay slip is ready".to_string(),
                    payload,
                    user_ids: Vec::new(),
                })
                .await;
        }
        Ok(())
    }

    async fn release_export_claim(&self, business_id: i64, run_id: i64) {
        let _ = self
            .repository
            .release_payroll_run_export_claim(business_id, run_id)
            .await;
    }

    pub async fn notify_payroll_period_open(&self) -> Result<(), PayrollError> {
        let configs = self.repository.list_all_payroll_configs().await?;
        let today = chrono::Local::now().day() as i32;
        for config in configs {
            if today != config.pay_day_of_month {
                continue;
            }
            let mut payload = serde_json::Map::new();
            payload.insert(
                "period_type".to_string(),
                serde_json::json!(config.period_type),
            );
            payload.insert(
                "pay_day".to_string(),
                serde_json::json!(config.pay_day_of_month),
            );
            let _ = self
                .notifier
                .dispatch(NotificationEvent {
                    owner_id: config.owner_id,
                    event_type: "payroll.period_open".to_string(),
                    subject: "Payroll period is open".to_string(),
                    payload,
                    user_ids: Vec::new(),
                })
                .await;
        }
        Ok(())
    }

    pub async fn list_payroll_records(
        &self,
        business_id: i64,
        period_label: &str,
    ) -> Result<Vec<LegacyPayrollRecord>, PayrollError> {
        self.repository
            .list_payroll_records(business_id, period_label)
            .await
    }

    pub async fn run_payroll(
        &self,
        business_id: i64,
        period_start: &str,
        period_end: &str,
        period_label: &str,
    ) -> Result<i32, PayrollError> {
        let start_date = NaiveDate::parse_from_str(period_start, "%Y-%m-%d")
            .map_err(|error| PayrollError::Other(format!("invalid period_start date: {error}")))?;
        let end_date = NaiveDate::parse_from_str(period_end, "%Y-%m-%d")
            .map_err(|error| PayrollError::Other(format!("invalid period_end date: {error}")))?;
        let summaries = self
            .repository
            .get_completed_shifts_for_period(business_id, start_date, end_date)
            .await?;
        let staff_ids: Vec<i64> = summaries.iter().map(|summary| summary.staff_id).collect();
        let rates_by_staff = self
            .repository
            .get_staff_pay_rates_by_ids(business_id, &staff_ids)
            .await?;
        let overtime_multiplier = self
            .repository
            .get_default_overtime_multiplier(business_id)
            .await?
            .unwrap_or(1.5);
        let mut records = Vec::with_capacity(summaries.len());
        for summary in &summaries {
            let Some(rates) = rates_by_staff.get(&summary.staff_id) else {
                continue;
            };
            let mut regular_hours = summary.total_hours - summary.total_overtime_hours;
            if regular_hours < 0.0 {
                regular_hours = 0.0;
            }
            let mut base_pay = 0.0;
            let mut overtime_pay = 0.0;
            if rates.hourly_rate > 0.0 {
                base_pay = round_to_cents(regular_hours * rates.hourly_rate);
                let mut overtime_rate = rates.overtime_rate;
                if overtime_rate == 0.0 {
                    overtime_rate = rates.hourly_rate * overtime_multiplier;
                }
                overtime_pay = round_to_cents(summary.total_overtime_hours * overtime_rate);
            } else if rates.salary > 0.0 {
                base_pay = round_to_cents(calculate_annual_base_pay(
                    rates.salary,
                    start_date,
                    end_date,
                ));
            }
            let net_pay = round_to_cents(base_pay + overtime_pay);
            records.push(PayrollRecordInput {
                staff_id: summary.staff_id,
                period_start: start_date,
                period_end: end_date,
                period_label: period_label.to_string(),
                regular_hours,
                overtime_hours: summary.total_overtime_hours,
                base_pay,
                overtime_pay,
                net_pay,
            });
        }
        self.repository
            .create_payroll_records(business_id, &records)
            .await
    }

    pub async fn mark_payroll_paid(
        &self,
        business_id: i64,
        payroll_id: i64,
    ) -> Result<(), PayrollError> {
        self.repository
            .mark_payroll_paid(business_id, payroll_id)
            .await
    }
}

pub async fn notify_payroll_period_open(service: &PayrollService) -> Result<(), PayrollError> {
    service.notify_payroll_period_open().await
}
