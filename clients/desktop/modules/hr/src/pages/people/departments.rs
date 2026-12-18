//! `/hr/departments` (cards + create form) and `/hr/org-chart`
//! (web `features/departments`).

use super::can_view_compensation;
use crate::api::people::{self as api, DepartmentSummary};
use crate::config::gated;
use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{InputState, TextareaState},
    progress::Progress,
};
use rtylr_api::contracts::hr::staff::v1::Staff;
use rtylr_ui::prelude::*;

/// Staff count, head and average salary (positive salaries only) for one
/// department card, as the web's `useDepartments` computes them.
#[derive(Debug, Clone, PartialEq)]
pub struct DepartmentStats {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub staff_count: usize,
    pub head: String,
    pub avg_salary: Option<f64>,
}

pub fn department_stats(d: &DepartmentSummary, all: &[Staff], with_pay: bool) -> DepartmentStats {
    let head = all
        .iter()
        .find(|s| s.id == d.department.manager_staff_id && s.id.get() != 0)
        .map(api::staff_name)
        .unwrap_or_default();
    let salaries: Vec<f64> = d
        .members
        .iter()
        .map(|s| s.salary)
        .filter(|s| *s > 0.0)
        .collect();
    let avg = if salaries.is_empty() {
        0.0
    } else {
        salaries.iter().sum::<f64>() / salaries.len() as f64
    };
    DepartmentStats {
        id: d.department.id.get(),
        name: d.department.name.clone(),
        description: d.department.description.clone(),
        staff_count: d.members.len(),
        head,
        avg_salary: with_pay.then_some(avg),
    }
}

/// Whole-percent share of the workforce; 0 when nobody is assigned.
pub fn workforce_share(count: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        (count as f64 / total as f64 * 100.0).round()
    }
}

// ---- Departments -----------------------------------------------------------------------

pub fn departments(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| Departments::new(window, cx)).into()
    })
}

struct Departments {
    data: Loadable<Vec<DepartmentStats>>,
    form_open: bool,
    name: Entity<InputState>,
    description: Entity<TextareaState>,
    name_error: Option<String>,
    saving: bool,
    _task: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl Departments {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = ui::input(window, cx, t("hrDepartments.form.namePlaceholder"));
        let description = ui::textarea(window, cx, "");
        let mut this = Self {
            data: Loadable::Idle,
            form_open: false,
            name,
            description,
            name_error: None,
            saving: false,
            _task: None,
            _save: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        let with_pay = can_view_compensation(cx);
        self._task = Some(spawn_api(
            cx,
            move |c| {
                let (deps, all) = api::department_summaries(c)?;
                Ok(deps
                    .iter()
                    .map(|d| department_stats(d, &all, with_pay))
                    .collect())
            },
            |this, r, _| this.data = r.into(),
        ));
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = ui::text(&self.name, cx);
        let description = ui::area_text(&self.description, cx);
        if name.is_empty() {
            self.name_error = Some(t("hrCommon.required"));
            cx.notify();
            return;
        }
        self.name_error = None;
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| api::create_department(c, &name, &description),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("hrDepartments.created"), cx);
                        ui::set_text(&this.name, "", window, cx);
                        this.description
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        this.form_open = false;
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn form(&self, cx: &mut Context<Self>) -> AnyElement {
        widgets::card(cx)
            .child(widgets::section_title(t("hrDepartments.form.title"), cx))
            .child(ui::text_field(
                t("hrDepartments.form.name"),
                &self.name,
                self.name_error.clone().map(Into::into),
                cx,
            ))
            .child(ui::area_field(
                t("hrDepartments.form.description"),
                &self.description,
                cx,
            ))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("dept-cancel")
                            .ghost()
                            .small()
                            .label(t("hrCommon.cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.form_open = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("dept-save")
                            .primary()
                            .small()
                            .loading(self.saving)
                            .disabled(self.saving)
                            .label(t("hrDepartments.form.submit"))
                            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                    ),
            )
            .into_any_element()
    }
}

fn department_card(d: &DepartmentStats, total: usize, currency: &str, cx: &App) -> AnyElement {
    let share = workforce_share(d.staff_count, total);
    widgets::card(cx)
        .w(px(300.))
        .child(
            h_flex()
                .flex_row_dir(cx)
                .justify_between()
                .items_start()
                .gap_2()
                .child(
                    v_flex()
                        .min_w_0()
                        .child(div().font_semibold().text_start(cx).child(d.name.clone()))
                        .when(!d.description.is_empty(), |v| {
                            v.child(widgets::muted(d.description.clone(), cx))
                        }),
                )
                .child(widgets::status_tag(
                    t_args(
                        "desktopHr.people.staffCount",
                        &[("count", &d.staff_count.to_string())],
                    ),
                    Tone::Info,
                )),
        )
        .child(widgets::key_value(
            t("hrDepartments.page.head"),
            ui::or_dash(&d.head),
            cx,
        ))
        .child(widgets::key_value(
            t("hrDepartments.page.teamSize"),
            d.staff_count.to_string(),
            cx,
        ))
        .when_some(d.avg_salary, |c, avg| {
            c.child(widgets::key_value(
                t("hrDepartments.page.avgSalary"),
                format::money(avg, currency),
                cx,
            ))
        })
        .child(widgets::key_value(
            t("hrDepartments.page.shareOfWorkforce"),
            format::percent(share, 0),
            cx,
        ))
        .child(
            Progress::new(SharedString::from(format!("dept-share-{}", d.id))).value(share as f32),
        )
        .into_any_element()
}

impl Render for Departments {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let add = ui::primary_button("add-dept", t("hrDepartments.addNew"), IconName::Plus)
            .on_click(cx.listener(|this, _, _, cx| {
                this.form_open = true;
                cx.notify();
            }));
        let subtitle = self.data.ready().map(|d| {
            let total: usize = d.iter().map(|d| d.staff_count).sum();
            SharedString::from(t_args(
                "desktopHr.people.departmentSummary",
                &[
                    ("departments", &d.len().to_string()),
                    ("staff", &total.to_string()),
                ],
            ))
        });
        let currency = crate::config::currency();
        let retry = cx.listener(|this, _, _, cx| this.load(cx));
        let list = match &self.data {
            Loadable::Ready(d) if d.is_empty() => widgets::empty_state(
                IconName::Building2,
                t("hrDepartments.page.title"),
                None,
                Some(
                    Button::new("empty-add")
                        .outline()
                        .small()
                        .label(t("hrDepartments.addNew"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.form_open = true;
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element(),
            Loadable::Ready(d) => {
                let total: usize = d.iter().map(|d| d.staff_count).sum();
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_4()
                    .children(d.iter().map(|d| department_card(d, total, &currency, cx)))
                    .into_any_element()
            }
            other => widgets::loadable(other, retry, |_| div().into_any_element(), cx),
        };
        let form = self.form_open.then(|| self.form(cx));
        widgets::page(
            "hr-departments",
            widgets::page_header(
                t("hrDepartments.page.title"),
                subtitle,
                vec![add.into_any_element()],
                cx,
            ),
            v_flex().gap_4().children(form).child(list),
        )
    }
}

// ---- Org chart ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct OrgNode {
    pub id: i64,
    pub name: String,
    pub role: String,
    pub children: Vec<OrgNode>,
}

/// The web's heuristic: the lowest id is the root, the next two are its
/// managers and everyone else is dealt round-robin under them. It does not
/// use reporting lines; kept identical so both apps draw the same chart.
pub fn org_tree(staff: &[Staff]) -> Option<OrgNode> {
    let mut sorted: Vec<&Staff> = staff.iter().collect();
    sorted.sort_by_key(|s| s.id.get());
    let (root, rest) = sorted.split_first()?;
    let n_managers = rest.len().min(2);
    let (managers, reports) = rest.split_at(n_managers);
    let leaf = |s: &Staff| OrgNode {
        id: s.id.get(),
        name: api::staff_name(s),
        role: s.role.clone(),
        children: vec![],
    };
    let children = managers
        .iter()
        .enumerate()
        .map(|(i, m)| OrgNode {
            children: reports
                .iter()
                .enumerate()
                .filter(|(ix, _)| ix % n_managers.max(1) == i)
                .map(|(_, r)| leaf(r))
                .collect(),
            ..leaf(m)
        })
        .collect();
    Some(OrgNode {
        children,
        ..leaf(root)
    })
}

pub fn org_chart(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, _, cx| cx.new(OrgChart::new).into())
}

struct OrgChart {
    data: Loadable<Option<OrgNode>>,
    _task: Option<Task<()>>,
}

impl OrgChart {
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
            |c| Ok(org_tree(&api::list_staff(c, None)?)),
            |this, r, _| this.data = r.into(),
        ));
    }
}

fn node_box(n: &OrgNode, cx: &App) -> Div {
    let id = n.id;
    v_flex()
        .id(SharedString::from(format!("org-{id}")))
        .items_center()
        .min_w(px(160.))
        .px_3()
        .py_2()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .cursor_pointer()
        .hover(|d| d.border_color(cx.theme().ring))
        .on_click(move |_, _, cx| navigate(format!("/hr/staff/{id}"), cx))
        .child(div().text_sm().font_semibold().child(n.name.clone()))
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(ui::or_dash(&n.role)),
        )
        .into_any_element()
        .into_div()
}

trait IntoDiv {
    fn into_div(self) -> Div;
}

impl IntoDiv for AnyElement {
    fn into_div(self) -> Div {
        div().child(self)
    }
}

fn render_node(n: &OrgNode, cx: &App) -> AnyElement {
    v_flex()
        .items_center()
        .gap_3()
        .child(node_box(n, cx))
        .when(!n.children.is_empty(), |d| {
            d.child(div().w(px(1.)).h(px(16.)).bg(cx.theme().border))
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .items_start()
                        .gap_6()
                        .children(n.children.iter().map(|c| render_node(c, cx))),
                )
        })
        .into_any_element()
}

impl Render for OrgChart {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let retry = cx.listener(|this, _, _, cx| this.load(cx));
        let body = match &self.data {
            Loadable::Ready(None) => widgets::empty_state(
                IconName::Network,
                t("hrDepartments.orgChart.emptyTitle"),
                Some(t("hrDepartments.orgChart.emptyDescription").into()),
                Some(
                    Button::new("org-invite")
                        .outline()
                        .small()
                        .label(t("hrStaff.inviteStaff"))
                        .on_click(|_, _, cx| navigate("/hr/employees/new", cx))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element(),
            Loadable::Ready(Some(root)) => widgets::card(cx)
                .id("org-scroll")
                .overflow_x_scroll()
                .p_8()
                .child(h_flex().justify_center().child(render_node(root, cx)))
                .into_any_element(),
            other => widgets::loadable(other, retry, |_| div().into_any_element(), cx),
        };
        widgets::page(
            "hr-org-chart",
            widgets::page_header(
                t("hrDepartments.orgChart.title"),
                Some(t("hrDepartments.orgChart.subtitle").into()),
                vec![],
                cx,
            ),
            body,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{department_stats, org_tree, workforce_share};
    use crate::api::people::DepartmentSummary;
    use rtylr_api::contracts::hr::department::v1::DepartmentPayload;
    use rtylr_api::contracts::hr::staff::v1::Staff;

    fn s(id: i64, salary: f64) -> Staff {
        Staff {
            id: id.into(),
            first_name: format!("S{id}"),
            salary,
            ..Default::default()
        }
    }

    #[test]
    fn stats_average_positive_salaries_and_hide_pay_without_permission() {
        let d = DepartmentSummary {
            department: DepartmentPayload {
                id: 1.into(),
                name: "Kitchen".into(),
                manager_staff_id: 2.into(),
                ..Default::default()
            },
            members: vec![s(1, 1000.0), s(2, 3000.0), s(3, 0.0)],
        };
        let all = d.members.clone();
        let stats = department_stats(&d, &all, true);
        assert_eq!(stats.staff_count, 3);
        assert_eq!(stats.head, "S2");
        assert_eq!(stats.avg_salary, Some(2000.0));
        assert_eq!(department_stats(&d, &all, false).avg_salary, None);
        assert_eq!(workforce_share(1, 3), 33.0);
        assert_eq!(workforce_share(0, 0), 0.0);
    }

    #[test]
    fn org_tree_matches_the_web_heuristic() {
        assert!(org_tree(&[]).is_none());
        let staff: Vec<Staff> = [5, 1, 4, 2, 3, 6].iter().map(|i| s(*i, 0.0)).collect();
        let root = org_tree(&staff).expect("root");
        assert_eq!(root.id, 1);
        assert_eq!(
            root.children.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec![2, 3]
        );
        assert_eq!(
            root.children[0]
                .children
                .iter()
                .map(|c| c.id)
                .collect::<Vec<_>>(),
            vec![4, 6]
        );
        assert_eq!(
            root.children[1]
                .children
                .iter()
                .map(|c| c.id)
                .collect::<Vec<_>>(),
            vec![5]
        );
        let single = org_tree(&[s(9, 0.0)]).expect("root");
        assert!(single.children.is_empty());
    }
}
