//! Employees, staff, departments, the org chart and reporting lines.
//! Ports `features/{employees,staff,departments}`.

use crate::api::people::{self as api, Employee, EmployeeFilter, EmployeePage};
use crate::config::gated;
use crate::ui::{self, Choice, ChoiceState, Page};
use gpui_kit::component::{
    input::{Input, InputState},
    table::TableState,
};
use rtylr_ui::prelude::*;

mod departments;
mod detail;
mod new_employee;
mod staff;

pub use departments::{departments, org_chart};
pub use detail::employee_detail;
pub use new_employee::new_employee;
pub use staff::{reporting_lines, staff, staff_profile};

const EMPLOYEE_STATUSES: [&str; 5] = ["active", "probation", "inactive", "terminated", "invited"];
const CONTRACT_TYPES: [&str; 5] = [
    "full_time",
    "part_time",
    "freelancer",
    "contractor",
    "intern",
];

pub fn contract_label(raw: &str) -> String {
    if CONTRACT_TYPES.contains(&raw) {
        t(&format!("hrEmployees.contractTypes.{raw}"))
    } else {
        "—".into()
    }
}

pub fn status_label(raw: &str) -> String {
    if EMPLOYEE_STATUSES.contains(&raw) {
        t(&format!("hrEmployees.statuses.{raw}"))
    } else {
        ui::or_dash(raw)
    }
}

/// Pay is shown only to roles that may see it, as the web's
/// `canViewCompensation`.
pub fn can_view_compensation(cx: &App) -> bool {
    can_any(cx, &["hr:employees:sensitive_view", "hr:payroll:view"])
}

/// `1200 USD/mo` or `15 USD/hr`, or a dash when no pay or currency is set.
pub fn pay_label(monthly: Option<f64>, hourly: Option<f64>, currency: &str) -> String {
    if currency.is_empty() {
        return "—".into();
    }
    match (monthly, hourly) {
        (Some(m), _) => t_args(
            "desktopHr.people.perMonth",
            &[("amount", &format::money(m, currency))],
        ),
        (None, Some(h)) => t_args(
            "desktopHr.people.perHour",
            &[("amount", &format::money(h, currency))],
        ),
        _ => "—".into(),
    }
}

/// Label/value row used by detail cards.
pub fn info_row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    cx: &App,
) -> AnyElement {
    widgets::key_value(label, value, cx).into_any_element()
}

/// Client-side search over the loaded page, as the web does.
pub fn filter_employees(rows: &[Employee], query: &str) -> Vec<Employee> {
    let q = query.trim().to_lowercase();
    rows.iter()
        .filter(|e| q.is_empty() || e.haystack().contains(&q))
        .cloned()
        .collect()
}

// ---- Employees list (`/hr/employees`) ----------------------------------------------

const PAGE_SIZE: i64 = 50;

pub fn employees(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| Employees::new(window, cx)).into()
    })
}

struct Employees {
    data: Loadable<EmployeePage>,
    page: Page,
    query: String,
    status: Option<String>,
    search: Entity<InputState>,
    status_select: Entity<ChoiceState>,
    table: Entity<TableState<RecordTable<Employee>>>,
    _task: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl Employees {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = ui::input(window, cx, t("hrEmployees.search"));
        let mut statuses = vec![Choice::new("", t("hrEmployees.filterByStatus"))];
        statuses.extend(
            EMPLOYEE_STATUSES[..4]
                .iter()
                .map(|s| Choice::new(*s, status_label(s))),
        );
        let status_select = ui::select(statuses, None, window, cx);
        let columns = vec![
            ColumnDef::new("name", t("hrCommon.name"), |e: &Employee| e.label().into())
                .width(260.)
                .sortable(|a, b| a.label().to_lowercase().cmp(&b.label().to_lowercase())),
            ColumnDef::new("contract", t("hrEmployees.contractType"), |e: &Employee| {
                contract_label(&e.contract_type).into()
            })
            .width(160.),
            ColumnDef::new("hire", t("hrEmployees.hireDate"), |e: &Employee| {
                if e.hire_date.is_empty() {
                    "—".into()
                } else {
                    format::date(&e.hire_date).into()
                }
            })
            .width(160.)
            .sortable(|a, b| a.hire_date.cmp(&b.hire_date)),
            ColumnDef::new("status", t("hrCommon.status"), |e: &Employee| {
                status_label(&e.status).into()
            })
            .width(140.)
            .view(|e, _, _| {
                widgets::status_tag(status_label(&e.status), ui::status_tone(&e.status))
                    .into_any_element()
            }),
        ];
        let table = record_table(columns, vec![], t("hrEmployees.noEmployees"), window, cx);
        let subs = vec![
            on_row_activate(&table, window, cx, |_, e: Employee, _, cx| {
                navigate(format!("/hr/employees/{}", e.id), cx)
            }),
            ui::on_input(&search, window, cx, |this, q, _, cx| {
                this.query = q;
                this.refresh_rows(cx);
            }),
            ui::on_select(&status_select, window, cx, |this, v, _, cx| {
                this.status = v;
                this.page = Page::new(PAGE_SIZE);
                this.load(cx);
            }),
        ];
        let mut this = Self {
            data: Loadable::Idle,
            page: Page::new(PAGE_SIZE),
            query: String::new(),
            status: None,
            search,
            status_select,
            table,
            _task: None,
            _subs: subs,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        let filter = EmployeeFilter {
            limit: self.page.limit,
            offset: self.page.offset,
            status: self.status.clone(),
            ..Default::default()
        };
        self._task = Some(spawn_api(
            cx,
            move |c| api::list_employees(c, &filter),
            |this, r, cx| {
                this.data = r.into();
                this.refresh_rows(cx);
            },
        ));
    }

    fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let rows = self
            .data
            .ready()
            .map(|d| filter_employees(&d.employees, &self.query))
            .unwrap_or_default();
        set_rows(&self.table, rows, cx);
        cx.notify();
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        ui::set_text(&self.search, "", window, cx);
        self.status_select
            .update(cx, |s, cx| s.set_selected_index(None, window, cx));
        self.query.clear();
        self.status = None;
        self.page = Page::new(PAGE_SIZE);
        self.load(cx);
    }
}

impl Render for Employees {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_manage = can(cx, "hr:employees:manage");
        let add = ui::primary_button("add-employee", t("hrEmployees.addNew"), IconName::Plus)
            .on_click(|_, _, cx| navigate("/hr/employees/new", cx));
        let filtered = !self.query.is_empty() || self.status.is_some();
        let filters = widgets::toolbar(
            vec![
                div()
                    .flex_1()
                    .min_w(px(200.))
                    .child(Input::new(&self.search).cleanable(true))
                    .into_any_element(),
                div()
                    .w(px(200.))
                    .child(ui::select_el(
                        &self.status_select,
                        t("hrEmployees.filterByStatus"),
                    ))
                    .into_any_element(),
            ],
            cx,
        );
        let retry = cx.listener(|this, _, _, cx| this.load(cx));
        let table = self.table.clone();
        let shown = self.table.read(cx).delegate().rows().len();
        let body = match &self.data {
            Loadable::Ready(d) if shown == 0 => {
                let action = if filtered {
                    gpui_kit::component::button::Button::new("clear-filters")
                        .outline()
                        .small()
                        .label(t("hrCommon.clearFilters"))
                        .on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx)))
                        .into_any_element()
                } else {
                    gpui_kit::component::button::Button::new("empty-add")
                        .outline()
                        .small()
                        .label(t("hrEmployees.addNew"))
                        .on_click(|_, _, cx| navigate("/hr/employees/new", cx))
                        .into_any_element()
                };
                let _ = d;
                widgets::empty_state(
                    IconName::Users,
                    t("hrEmployees.noEmployees"),
                    None,
                    Some(action),
                    cx,
                )
                .into_any_element()
            }
            Loadable::Ready(d) => {
                let total = d.total;
                v_flex()
                    .gap_3()
                    .child(
                        div()
                            .w_full()
                            .h(ui::table_height(shown))
                            .child(table_view(&table)),
                    )
                    .when(total > PAGE_SIZE, |this| {
                        this.child(ui::pager(
                            self.page,
                            d.employees.len(),
                            total,
                            cx,
                            |this, p, _, cx| {
                                this.page = p;
                                this.load(cx);
                            },
                        ))
                    })
                    .into_any_element()
            }
            other => widgets::loadable(other, retry, |_| div().into_any_element(), cx),
        };
        widgets::page(
            "hr-employees",
            widgets::page_header(
                t("hrEmployees.directory"),
                None,
                if can_manage {
                    vec![add.into_any_element()]
                } else {
                    vec![]
                },
                cx,
            ),
            v_flex().gap_4().child(filters).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::filter_employees;
    use crate::api::people::Employee;
    use serde_json::json;

    #[test]
    fn search_matches_any_text_field_case_insensitively() {
        let rows = vec![
            Employee::from_json(
                &json!({"id": 1, "first_name": "Lina", "email": "lina@x.io", "status": "active"}),
            ),
            Employee::from_json(&json!({"id": 2, "first_name": "Omar", "job_title": "Barista"})),
        ];
        assert_eq!(filter_employees(&rows, "").len(), 2);
        assert_eq!(filter_employees(&rows, "BARISTA")[0].id, 2);
        assert_eq!(filter_employees(&rows, "lina@")[0].id, 1);
        assert!(filter_employees(&rows, "zzz").is_empty());
    }
}
