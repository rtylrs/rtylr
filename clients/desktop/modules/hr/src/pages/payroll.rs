//! Payroll runs, run detail, self-service pay slips and the payroll config.

use crate::api::payroll::{self as api, Entry, PayrollConfig, Run, RunList};
use crate::config::{self, gated};
use crate::ui::{self, Choice, ChoiceState};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputState},
    table::TableState,
};
use rtylr_ui::prelude::*;

const RUN_STATUSES: [&str; 5] = ["all", "draft", "in_review", "approved", "exported"];
const PERIODS: [&str; 3] = ["weekly", "biweekly", "monthly"];

// ---- Pure logic ---------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RunTotals {
    pub gross: f64,
    pub net: f64,
    pub pending: usize,
}

pub fn run_totals(runs: &[Run]) -> RunTotals {
    RunTotals {
        gross: runs.iter().map(|r| r.total_gross).sum(),
        net: runs.iter().map(|r| r.total_net).sum(),
        pending: runs.iter().filter(|r| r.status == "in_review").count(),
    }
}

pub fn filter_runs(runs: &[Run], status: &str) -> Vec<Run> {
    runs.iter()
        .filter(|r| status == "all" || r.status == status)
        .cloned()
        .collect()
}

pub fn entry_gross(e: &Entry) -> f64 {
    e.base_pay + e.overtime_pay + e.bonuses
}

pub fn deductions_exceed_gross(e: &Entry) -> bool {
    e.deductions > entry_gross(e)
}

pub fn total_deductions(entries: &[Entry]) -> f64 {
    entries.iter().map(|e| e.deductions).sum()
}

/// The current calendar month, which the web's "Trigger New Run" pays.
pub fn month_period(today: jiff::civil::Date) -> (String, String) {
    (
        today.first_of_month().to_string(),
        today.last_of_month().to_string(),
    )
}

/// Same columns as the web's CSV export.
pub fn entries_csv(run: &Run) -> String {
    let mut out =
        String::from("Employee ID,Hours Worked,Base Pay,Overtime Pay,Deductions,Bonuses,Net Pay\n");
    for e in &run.entries {
        out.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            e.employee_id,
            e.hours_worked,
            e.base_pay,
            e.overtime_pay,
            e.deductions,
            e.bonuses,
            e.net_pay
        ));
    }
    out
}

/// A positive integer id, or nothing (the web's `payrollRunParamsSchema`).
pub fn positive_id(raw: Option<&str>) -> Option<i64> {
    raw.and_then(|s| s.trim().parse::<i64>().ok())
        .filter(|n| *n > 0)
}

/// `payrollConfigSchema`: a known period and a pay day of 1–28.
pub fn validate_config(
    period: &str,
    pay_day: &str,
) -> Result<(String, i64), (Option<String>, Option<String>)> {
    let period_ok = PERIODS.contains(&period);
    let day = pay_day
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|d| (1..=28).contains(d));
    match (period_ok, day) {
        (true, Some(d)) => Ok((period.to_string(), d)),
        (p, d) => Err((
            (!p).then(|| t("hrCommon.required")),
            d.is_none().then(|| {
                t_args(
                    "desktopHr.payroll.payDayRange",
                    &[("min", "1"), ("max", "28")],
                )
            }),
        )),
    }
}

fn period_label(run: &Run) -> String {
    format!(
        "{} – {}",
        format::date(&run.period_start),
        format::date(&run.period_end)
    )
}

fn run_status(status: &str) -> AnyElement {
    ui::status_tag("hrPayroll.statuses", status)
}

fn money(v: f64) -> String {
    format::money(v, &config::currency())
}

fn dash_or_money(v: f64) -> String {
    if v > 0.0 {
        money(v)
    } else {
        "—".into()
    }
}

/// The web's `PayrollConfigRequired` state.
fn config_required(cx: &App) -> AnyElement {
    widgets::page(
        "hr-payroll-required",
        widgets::page_header(
            t("hrPayroll.title"),
            Some(t("hrPayroll.subtitle").into()),
            vec![],
            cx,
        ),
        widgets::empty_state(
            IconName::Settings,
            t("hrPayroll.configRequired"),
            Some(t("hrPayroll.configRequiredDescription").into()),
            Some(
                Button::new("go-config")
                    .outline()
                    .small()
                    .label(t("hrPayroll.goToConfig"))
                    .on_click(|_, _, cx| navigate("/settings/hr/payroll-config", cx))
                    .into_any_element(),
            ),
            cx,
        ),
    )
    .into_any_element()
}

fn payroll_ready() -> bool {
    config::cached().is_some_and(|c| c.payroll_configured())
}

fn run_card<V: 'static>(ix: usize, run: &Run, to: String, cx: &mut Context<V>) -> AnyElement {
    let sub = format!(
        "{} · {}: {}",
        t_count("hrPayroll.employeeCount", run.entries.len() as i64, &[]),
        t("hrPayroll.netTotal"),
        money(run.total_net)
    );
    widgets::card(cx)
        .id(SharedString::from(format!("run-{ix}")))
        .cursor_pointer()
        .hover(|s| s.bg(cx.theme().accent))
        .gap_1()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .child(div().font_semibold().text_sm().child(period_label(run)))
                .child(run_status(&run.status)),
        )
        .child(widgets::muted(sub, cx))
        .on_click(move |_, _, cx| navigate(to.clone(), cx))
        .into_any_element()
}

// ---- Payroll runs (`/hr/payroll`) ------------------------------------------------

pub fn payroll(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, _, cx| {
        if payroll_ready() {
            cx.new(Payroll::new).into()
        } else {
            cx.new(|_| ConfigRequired).into()
        }
    })
}

struct ConfigRequired;

impl Render for ConfigRequired {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        config_required(cx)
    }
}

struct Payroll {
    data: Loadable<RunList>,
    status: usize,
    triggering: bool,
    _task: Option<Task<()>>,
    _action: Option<Task<()>>,
}

impl Payroll {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            data: Loadable::Idle,
            status: 0,
            triggering: false,
            _task: None,
            _action: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(
            cx,
            |c| api::list_runs(c, 50, 0),
            |this, r, _| this.data = r.into(),
        ));
    }

    fn trigger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.triggering {
            return;
        }
        self.triggering = true;
        let (start, end) = month_period(format::today());
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| api::trigger_run(c, &start, &end),
            |this, r, window, cx| {
                this.triggering = false;
                match r {
                    Ok(()) => {
                        notify::success(window, t("hrPayroll.runTriggered"), cx);
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }
}

impl Render for Payroll {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_run = can(cx, "hr:payroll:execute");
        let mut actions = vec![];
        if can_run {
            actions.push(
                ui::primary_button("trigger-run", t("hrPayroll.triggerRun"), IconName::Play)
                    .disabled(self.triggering)
                    .on_click(cx.listener(|this, _, window, cx| this.trigger(window, cx)))
                    .into_any_element(),
            );
        }
        let header = widgets::page_header(
            t("hrPayroll.title"),
            Some(t("hrPayroll.subtitle").into()),
            actions,
            cx,
        );
        let body = match &self.data {
            Loadable::Ready(list) => {
                let totals = run_totals(&list.runs);
                let status = RUN_STATUSES[self.status];
                let runs = filter_runs(&list.runs, status);
                let tiles = widgets::tile_row(
                    vec![
                        widgets::stat_tile(
                            t("hrPayroll.stats.totalGross"),
                            money(totals.gross),
                            None,
                            cx,
                        ),
                        widgets::stat_tile(
                            t("hrPayroll.stats.totalNet"),
                            money(totals.net),
                            None,
                            cx,
                        ),
                        widgets::stat_tile(
                            t("hrPayroll.stats.pendingRuns"),
                            totals.pending.to_string(),
                            None,
                            cx,
                        ),
                    ],
                    cx,
                );
                let tabs = ui::tabs(
                    "run-status",
                    RUN_STATUSES
                        .iter()
                        .map(|s| t(&format!("hrPayroll.statuses.{s}")).into())
                        .collect(),
                    self.status,
                    cx,
                    |this, ix, _, cx| {
                        this.status = ix;
                        cx.notify();
                    },
                );
                let list_el = if runs.is_empty() {
                    let action = if self.status != 0 {
                        Button::new("clear-filter")
                            .outline()
                            .small()
                            .label(t("hrCommon.clearFilters"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.status = 0;
                                cx.notify();
                            }))
                    } else if can_run {
                        Button::new("empty-trigger")
                            .outline()
                            .small()
                            .label(t("hrPayroll.triggerRun"))
                            .on_click(cx.listener(|this, _, window, cx| this.trigger(window, cx)))
                    } else {
                        Button::new("empty-refresh")
                            .outline()
                            .small()
                            .label(t("hrCommon.refresh"))
                            .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                    };
                    widgets::empty_state(
                        IconName::DollarSign,
                        t("hrPayroll.emptyTitle"),
                        Some(t("hrPayroll.emptyDescription").into()),
                        Some(action.into_any_element()),
                        cx,
                    )
                    .into_any_element()
                } else {
                    v_flex()
                        .gap_2()
                        .children(
                            runs.iter().enumerate().map(|(ix, r)| {
                                run_card(ix, r, format!("/hr/payroll/{}", r.id), cx)
                            }),
                        )
                        .into_any_element()
                };
                v_flex()
                    .gap_4()
                    .child(tiles)
                    .child(tabs)
                    .child(list_el)
                    .into_any_element()
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        widgets::page("hr-payroll", header, body)
    }
}

// ---- Run detail (`/hr/payroll/:id`) ----------------------------------------------

pub fn payroll_run(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |m, window, cx| {
        if !payroll_ready() {
            return cx.new(|_| ConfigRequired).into();
        }
        let id = positive_id(m.param("id"));
        cx.new(|cx| RunDetail::new(id, window, cx)).into()
    })
}

struct RunDetail {
    id: Option<i64>,
    data: Loadable<Run>,
    busy: bool,
    table: Entity<TableState<RecordTable<Entry>>>,
    _task: Option<Task<()>>,
    _action: Option<Task<()>>,
}

fn entry_columns() -> Vec<ColumnDef<Entry>> {
    vec![
        ColumnDef::new("employee", t("hrPayroll.table.employee"), |e: &Entry| {
            t_args(
                "hrPayroll.table.employeeId",
                &[("id", &e.employee_id.to_string())],
            )
            .into()
        })
        .width(240.)
        .view(|e, _, cx| {
            let label = t_args(
                "hrPayroll.table.employeeId",
                &[("id", &e.employee_id.to_string())],
            );
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .child(div().truncate().child(label))
                .when(deductions_exceed_gross(e), |d| {
                    d.child(widgets::status_tag(
                        t("hrPayroll.table.deductionsExceedGross"),
                        Tone::Danger,
                    ))
                })
                .into_any_element()
        }),
        ColumnDef::new("hours", t("hrPayroll.table.hours"), |e: &Entry| {
            format!("{}h", format::number(e.hours_worked, 2)).into()
        })
        .width(100.)
        .end(),
        ColumnDef::new("base", t("hrPayroll.table.basePay"), |e: &Entry| {
            money(e.base_pay).into()
        })
        .width(140.)
        .end(),
        ColumnDef::new("ot", t("hrPayroll.table.overtimePay"), |e: &Entry| {
            dash_or_money(e.overtime_pay).into()
        })
        .width(140.)
        .end(),
        ColumnDef::new("ded", t("hrPayroll.table.deductions"), |e: &Entry| {
            dash_or_money(e.deductions).into()
        })
        .width(140.)
        .end(),
        ColumnDef::new("bonus", t("hrPayroll.table.bonuses"), |e: &Entry| {
            dash_or_money(e.bonuses).into()
        })
        .width(140.)
        .end(),
        ColumnDef::new("net", t("hrPayroll.table.netPay"), |e: &Entry| {
            money(e.net_pay).into()
        })
        .width(150.)
        .end()
        .sortable(|a, b| a.net_pay.total_cmp(&b.net_pay)),
    ]
}

impl RunDetail {
    fn new(id: Option<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let table = record_table(
            entry_columns(),
            vec![],
            t("hrPayroll.emptyTitle"),
            window,
            cx,
        );
        let mut this = Self {
            id,
            data: Loadable::Idle,
            busy: false,
            table,
            _task: None,
            _action: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id else { return };
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(
            cx,
            move |c| api::get_run(c, id),
            |this, r, cx| {
                if let Ok(run) = &r {
                    set_rows(&this.table, run.entries.clone(), cx);
                }
                this.data = r.into();
            },
        ));
    }

    fn act(&mut self, approve: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.id else { return };
        self.busy = true;
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                if approve {
                    api::approve_run(c, id)
                } else {
                    api::export_run(c, id)
                }
            },
            move |this, r, window, cx| {
                this.busy = false;
                match r {
                    Ok(()) => {
                        let msg = if approve {
                            "hrPayroll.runApproved"
                        } else {
                            "hrPayroll.runDetail.posted"
                        };
                        notify::success(window, t(msg), cx);
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn confirm(&mut self, approve: bool, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let (title, body) = if approve {
            (
                t("hrPayroll.runDetail.approve"),
                t("desktopHr.payroll.approveConfirm"),
            )
        } else {
            (
                t("hrPayroll.runDetail.postToJournal"),
                t("desktopHr.payroll.postConfirm"),
            )
        };
        notify::confirm(window, cx, title, body, false, move |window, cx| {
            let _ = this.update(cx, |this, cx| this.act(approve, window, cx));
        });
    }

    fn export_csv(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(run) = self.data.ready().cloned() else {
            return;
        };
        let name = format!("payroll-run-{}-{}.csv", run.id, run.period_start);
        let csv = entries_csv(&run);
        self._action = Some(spawn_blocking(
            window,
            cx,
            move || save_to_downloads(&name, &csv),
            |_, r, window, cx| match r {
                Ok(path) => notify::success(
                    window,
                    t_args("desktopHr.payroll.csvSaved", &[("path", &path)]),
                    cx,
                ),
                Err(_) => notify::error(window, t("desktop.errors.generic"), cx),
            },
        ));
    }
}

/// Writes `contents` into the user's Downloads folder (or home) and returns
/// the path, standing in for the browser download the web triggers.
fn save_to_downloads(name: &str, contents: &str) -> std::io::Result<String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from);
    let Some(home) = home else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no home directory",
        ));
    };
    let downloads = home.join("Downloads");
    let dir = if downloads.is_dir() { downloads } else { home };
    let path = dir.join(name);
    std::fs::write(&path, contents)?;
    Ok(path.display().to_string())
}

impl Render for RunDetail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let not_found = || {
            widgets::empty_state(
                IconName::DollarSign,
                t("hrPayroll.runDetail.notFound"),
                Some(t("hrPayroll.runDetail.notFoundDescription").into()),
                Some(
                    Button::new("back-runs")
                        .outline()
                        .small()
                        .label(t("hrPayroll.backToRuns"))
                        .on_click(|_, _, cx| navigate("/hr/payroll", cx))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element()
        };
        let back = ui::back_button("/hr/payroll");
        let (header, body) = match (&self.data, self.id) {
            (_, None) | (Loadable::Failed(ApiError::NotFound(_)), _) => (
                widgets::page_header(t("hrPayroll.title"), None, vec![], cx).into_any_element(),
                not_found(),
            ),
            (Loadable::Ready(run), _) => {
                let can_run = can(cx, "hr:payroll:execute");
                let mut actions = vec![run_status(&run.status)];
                if can_run && run.status == "in_review" {
                    actions.push(
                        ui::primary_button(
                            "approve-run",
                            t("hrPayroll.runDetail.approve"),
                            IconName::CircleCheck,
                        )
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.confirm(true, window, cx)))
                        .into_any_element(),
                    );
                }
                if can_run && run.status == "approved" {
                    actions.push(
                        ui::primary_button(
                            "post-run",
                            t("hrPayroll.runDetail.postToJournal"),
                            IconName::BookUp2,
                        )
                        .disabled(self.busy)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.confirm(false, window, cx)),
                        )
                        .into_any_element(),
                    );
                }
                if can_run {
                    actions.push(
                        Button::new("export-csv")
                            .outline()
                            .small()
                            .icon(IconName::Download)
                            .label(t("hrPayroll.runDetail.exportCsv"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.export_csv(window, cx)),
                            )
                            .into_any_element(),
                    );
                }
                let header = widgets::page_header(
                    period_label(run),
                    Some(
                        t_count(
                            "hrPayroll.runDetail.subtitle",
                            run.entries.len() as i64,
                            &[],
                        )
                        .into(),
                    ),
                    actions,
                    cx,
                )
                .into_any_element();
                let tiles = widgets::tile_row(
                    vec![
                        widgets::stat_tile(
                            t("hrPayroll.stats.totalGross"),
                            money(run.total_gross),
                            None,
                            cx,
                        ),
                        widgets::stat_tile(
                            t("hrPayroll.stats.totalDeductions"),
                            money(total_deductions(&run.entries)),
                            None,
                            cx,
                        ),
                        widgets::stat_tile(
                            t("hrPayroll.stats.totalNet"),
                            money(run.total_net),
                            None,
                            cx,
                        ),
                    ],
                    cx,
                );
                let rows = run.entries.len();
                let body = v_flex()
                    .gap_4()
                    .child(tiles)
                    .child(
                        div()
                            .w_full()
                            .h(ui::table_height(rows))
                            .child(table_view(&self.table)),
                    )
                    .into_any_element();
                (header, body)
            }
            (other, _) => (
                widgets::page_header(t("hrPayroll.title"), None, vec![], cx).into_any_element(),
                widgets::loadable(
                    other,
                    cx.listener(|this, _, _, cx| this.load(cx)),
                    |_| div().into_any_element(),
                    cx,
                ),
            ),
        };
        widgets::page(
            "hr-payroll-run",
            v_flex().gap_2().child(div().child(back)).child(header),
            body,
        )
    }
}

// ---- My pay slips (`/hr/payroll/my-payslips`) -------------------------------------

pub fn my_payslips(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, _, cx| cx.new(MyPaySlips::new).into())
}

struct MyPaySlips {
    data: Loadable<RunList>,
    _task: Option<Task<()>>,
}

impl MyPaySlips {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            data: Loadable::Idle,
            _task: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(
            cx,
            |c| api::list_my_runs(c, 50, 0),
            |this, r, _| this.data = r.into(),
        ));
    }
}

impl Render for MyPaySlips {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = widgets::page_header(
            t("hrPayroll.paySlip.myPaySlips"),
            Some(t("hrPayroll.paySlip.myPaySlipsSubtitle").into()),
            vec![],
            cx,
        );
        let body = match &self.data {
            Loadable::Ready(list) if list.runs.is_empty() => widgets::empty_state(
                IconName::FileText,
                t("hrPayroll.paySlip.emptyTitle"),
                Some(t("hrPayroll.paySlip.emptyDescription").into()),
                Some(
                    Button::new("refresh")
                        .outline()
                        .small()
                        .label(t("hrCommon.refresh"))
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element(),
            Loadable::Ready(list) => {
                let runs = list.runs.clone();
                v_flex()
                    .gap_2()
                    .children(runs.iter().enumerate().map(|(ix, r)| {
                        run_card(
                            ix,
                            r,
                            format!("/hr/payroll/my-payslips/view?runId={}", r.id),
                            cx,
                        )
                    }))
                    .into_any_element()
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        widgets::page("hr-my-payslips", header, body)
    }
}

// ---- Pay slip (`/hr/payroll/my-payslips/view?runId=`) ------------------------------

pub fn payslip(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |m, _, cx| {
        if !payroll_ready() {
            return cx.new(|_| ConfigRequired).into();
        }
        let id = positive_id(m.query("runId"));
        cx.new(|cx| PaySlip::new(id, cx)).into()
    })
}

struct PaySlip {
    id: Option<i64>,
    data: Loadable<Run>,
    _task: Option<Task<()>>,
}

impl PaySlip {
    fn new(id: Option<i64>, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            id,
            data: Loadable::Idle,
            _task: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id else { return };
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(
            cx,
            move |c| api::get_my_run(c, id),
            |this, r, _| this.data = r.into(),
        ));
    }
}

fn breakdown_row(label: String, value: String, bold: bool, cx: &App) -> AnyElement {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .text_sm()
        .when(bold, |d| d.font_semibold())
        .child(div().text_start(cx).child(label))
        .child(div().text_end(cx).child(value))
        .into_any_element()
}

impl Render for PaySlip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let back = ui::back_button("/hr/payroll/my-payslips");
        let not_found = |cx: &App| {
            widgets::empty_state(
                IconName::FileText,
                t("hrPayroll.paySlip.notFound"),
                Some(t("hrPayroll.paySlip.notFoundDescription").into()),
                Some(
                    Button::new("back-slips")
                        .outline()
                        .small()
                        .label(t("hrPayroll.paySlip.backToSlips"))
                        .on_click(|_, _, cx| navigate("/hr/payroll/my-payslips", cx))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element()
        };
        let mut subtitle = None;
        let body = match (&self.data, self.id) {
            (_, None) | (Loadable::Failed(ApiError::NotFound(_)), _) => not_found(cx),
            (Loadable::Ready(run), _) => match run.entries.first() {
                None => not_found(cx),
                Some(e) => {
                    subtitle = Some(period_label(run));
                    let gross = entry_gross(e);
                    widgets::readable(600., cx)
                        .child(
                            widgets::card(cx)
                                .child(
                                    v_flex()
                                        .gap_1()
                                        .child(div().font_semibold().text_start(cx).child(t_args(
                                            "hrPayroll.table.employeeId",
                                            &[("id", &e.employee_id.to_string())],
                                        )))
                                        .child(widgets::muted(
                                            format!(
                                                "{}: {}",
                                                t("hrPayroll.paySlip.period"),
                                                period_label(run)
                                            ),
                                            cx,
                                        ))
                                        .child(div().child(run_status(&run.status))),
                                )
                                .child(widgets::section_title(t("hrPayroll.paySlip.earnings"), cx))
                                .child(breakdown_row(
                                    t("hrPayroll.table.basePay"),
                                    money(e.base_pay),
                                    false,
                                    cx,
                                ))
                                .child(breakdown_row(
                                    t("hrPayroll.table.overtimePay"),
                                    money(e.overtime_pay),
                                    false,
                                    cx,
                                ))
                                .child(breakdown_row(
                                    t("hrPayroll.table.bonuses"),
                                    money(e.bonuses),
                                    false,
                                    cx,
                                ))
                                .child(breakdown_row(
                                    t("hrPayroll.paySlip.grossPay"),
                                    money(gross),
                                    true,
                                    cx,
                                ))
                                .child(widgets::section_title(
                                    t("hrPayroll.paySlip.deductionsSection"),
                                    cx,
                                ))
                                .child(breakdown_row(
                                    t("hrPayroll.table.deductions"),
                                    format!("-{}", money(e.deductions)),
                                    false,
                                    cx,
                                ))
                                .child(
                                    h_flex()
                                        .flex_row_dir(cx)
                                        .w_full()
                                        .justify_between()
                                        .pt_3()
                                        .text_lg()
                                        .font_semibold()
                                        .child(t("hrPayroll.table.netPay"))
                                        .child(
                                            div()
                                                .text_color(cx.theme().success)
                                                .child(money(e.net_pay)),
                                        ),
                                ),
                        )
                        .into_any_element()
                }
            },
            (other, _) => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        widgets::page(
            "hr-payslip",
            v_flex()
                .gap_2()
                .child(div().child(back))
                .child(widgets::page_header(
                    t("hrPayroll.paySlip.title"),
                    subtitle.map(Into::into),
                    vec![],
                    cx,
                )),
            body,
        )
    }
}

// ---- Payroll config (`/settings/hr/payroll-config`) ---------------------------------

pub fn payroll_settings(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| PayrollSettings::new(window, cx)).into()
    })
}

struct PayrollSettings {
    data: Loadable<PayrollConfig>,
    period: Entity<ChoiceState>,
    pay_day: Entity<InputState>,
    overtime: bool,
    errors: (Option<String>, Option<String>),
    notice: Option<String>,
    saving: bool,
    _task: Option<Task<()>>,
}

impl PayrollSettings {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let period = ui::select(
            PERIODS
                .iter()
                .map(|p| Choice::t(*p, &format!("hrPayroll.config.periods.{p}")))
                .collect(),
            Some("monthly"),
            window,
            cx,
        );
        let pay_day = ui::input_with(window, cx, "28");
        let mut this = Self {
            data: Loadable::Idle,
            period,
            pay_day,
            overtime: false,
            errors: (None, None),
            notice: None,
            saving: false,
            _task: None,
        };
        this.load(window, cx);
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._task = Some(spawn_api_in(
            window,
            cx,
            api::get_config,
            |this, r, window, cx| {
                if let Ok(c) = &r {
                    ui::set_choices(
                        &this.period,
                        PERIODS
                            .iter()
                            .map(|p| Choice::t(*p, &format!("hrPayroll.config.periods.{p}")))
                            .collect(),
                        Some(&c.period),
                        window,
                        cx,
                    );
                    ui::set_text(&this.pay_day, c.pay_day_of_month.to_string(), window, cx);
                    this.overtime = c.overtime_enabled;
                }
                this.data = r.into();
            },
        ));
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let period = ui::selected(&self.period, cx).unwrap_or_default();
        let day = ui::text(&self.pay_day, cx);
        let (period, pay_day_of_month) = match validate_config(&period, &day) {
            Ok(v) => v,
            Err(errs) => {
                self.errors = errs;
                cx.notify();
                return;
            }
        };
        self.errors = (None, None);
        self.saving = true;
        let cfg = PayrollConfig {
            period,
            pay_day_of_month,
            overtime_enabled: self.overtime,
        };
        self._task = Some(spawn_api_in(
            window,
            cx,
            move |c| api::save_config(c, &cfg),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(()) => {
                        this.notice = None;
                        config::invalidate();
                        notify::success(window, t("hrPayroll.config.saved"), cx);
                    }
                    Err(e) if e.status() == Some(422) => {
                        this.notice = Some(t("hrPayroll.config.notConfiguredNotice"))
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }
}

impl Render for PayrollSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = window;
        let header = widgets::page_header(
            t("hrPayroll.config.title"),
            Some(t("hrPayroll.config.subtitle").into()),
            vec![],
            cx,
        );
        let body = match &self.data {
            Loadable::Ready(_) => widgets::readable(640., cx)
                .child(
                    widgets::card(cx)
                        .gap_4()
                        .child(ui::select_field(
                            t("hrPayroll.config.period"),
                            &self.period,
                            self.errors.0.clone().map(Into::into),
                            cx,
                        ))
                        .child(widgets::field(
                            t("hrPayroll.config.payDayOfMonth"),
                            div().w(px(160.)).child(Input::new(&self.pay_day)),
                            self.errors.1.clone().map(Into::into),
                            cx,
                        ))
                        .child(
                            Checkbox::new("overtime")
                                .label(t("hrPayroll.config.enableOvertime"))
                                .checked(self.overtime)
                                .on_click(cx.listener(|this, v: &bool, _, cx| {
                                    this.overtime = *v;
                                    cx.notify();
                                })),
                        )
                        .when_some(self.notice.clone(), |d, n| {
                            d.child(widgets::inline_error(n, cx))
                        })
                        .child(
                            h_flex().flex_row_dir(cx).justify_end().child(
                                Button::new("save")
                                    .primary()
                                    .label(if self.saving {
                                        t("hrCommon.loading")
                                    } else {
                                        t("hrCommon.save")
                                    })
                                    .disabled(self.saving)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.save(window, cx)),
                                    ),
                            ),
                        ),
                )
                .into_any_element(),
            other => widgets::loadable(
                other,
                cx.listener(|this, _, window, cx| this.load(window, cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        widgets::page("hr-payroll-settings", header, body)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        deductions_exceed_gross, entries_csv, entry_gross, filter_runs, month_period, positive_id,
        run_totals, total_deductions, validate_config,
    };
    use crate::api::payroll::{Entry, Run};

    fn run(status: &str, gross: f64, net: f64) -> Run {
        Run {
            status: status.into(),
            total_gross: gross,
            total_net: net,
            ..Default::default()
        }
    }

    #[test]
    fn totals_and_filters() {
        let runs = vec![
            run("draft", 100.0, 80.0),
            run("in_review", 50.0, 40.0),
            run("in_review", 0.0, 0.0),
        ];
        let t = run_totals(&runs);
        assert_eq!((t.gross, t.net, t.pending), (150.0, 120.0, 2));
        assert_eq!(filter_runs(&runs, "all").len(), 3);
        assert_eq!(filter_runs(&runs, "in_review").len(), 2);
        assert!(filter_runs(&runs, "exported").is_empty());
    }

    #[test]
    fn entry_gross_and_overdrawn_deductions() {
        let e = Entry {
            base_pay: 100.0,
            overtime_pay: 20.0,
            bonuses: 5.0,
            deductions: 130.0,
            ..Default::default()
        };
        assert_eq!(entry_gross(&e), 125.0);
        assert!(deductions_exceed_gross(&e));
        let ok = Entry {
            deductions: 125.0,
            ..e.clone()
        };
        assert!(!deductions_exceed_gross(&ok));
        assert_eq!(total_deductions(&[e, ok]), 255.0);
    }

    #[test]
    fn trigger_period_is_the_calendar_month() {
        let d: jiff::civil::Date = "2024-02-14".parse().unwrap();
        assert_eq!(month_period(d), ("2024-02-01".into(), "2024-02-29".into()));
    }

    #[test]
    fn run_ids_must_be_positive_integers() {
        assert_eq!(positive_id(Some("12")), Some(12));
        for bad in ["-3", "12.5", "", "x", "0"] {
            assert_eq!(positive_id(Some(bad)), None);
        }
        assert_eq!(positive_id(None), None);
    }

    #[test]
    fn config_validation() {
        assert_eq!(validate_config("monthly", "28"), Ok(("monthly".into(), 28)));
        let err = validate_config("yearly", "29").unwrap_err();
        assert!(err.0.is_some() && err.1.is_some());
        assert!(validate_config("weekly", "0").is_err());
    }

    #[test]
    fn csv_has_the_web_columns() {
        let r = Run {
            entries: vec![Entry {
                net_pay: 9.5,
                ..Default::default()
            }],
            ..Default::default()
        };
        let csv = entries_csv(&r);
        assert!(csv.starts_with("Employee ID,Hours Worked"));
        assert_eq!(csv.lines().count(), 2);
    }
}
