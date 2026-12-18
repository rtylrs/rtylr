use crate::{data, ui};
use gpui_kit::component::{
    button::Button,
    menu::{DropdownMenu as _, PopupMenuItem},
};
use rtylr_api::contracts::insights::dashboard::v1::{
    DashboardProject, DashboardServiceClient, GetProjectDashboardResponse, OverdueTask,
};
use rtylr_ui::prelude::*;

/// One Work project's dashboard with a picker of the projects the viewer may
/// open; `/insights/projects` opens the first one.
pub struct ProjectsPage {
    project_id: Option<i64>,
    projects: Loadable<Vec<DashboardProject>>,
    dashboard: Loadable<GetProjectDashboardResponse>,
    currency: String,
    tasks: [Option<Task<()>>; 3],
}

impl ProjectsPage {
    pub fn new(m: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            project_id: m.id("projectId"),
            projects: Loadable::Loading,
            dashboard: Loadable::Idle,
            currency: "USD".into(),
            tasks: Default::default(),
        };
        this.tasks[2] = Some(ui::load_currency(cx, |v: &mut Self, c| v.currency = c));
        this.load_projects(cx);
        this.load_dashboard(cx);
        this
    }

    fn load_projects(&mut self, cx: &mut Context<Self>) {
        self.projects = Loadable::Loading;
        let bare = self.project_id.is_none();
        self.tasks[0] = Some(spawn_api(
            cx,
            |c| DashboardServiceClient(c).list_projects(),
            move |v, r, cx| {
                let r = r.map(|r| {
                    r.projects
                        .into_iter()
                        .filter(|p| p.project_id.0 != 0)
                        .collect::<Vec<_>>()
                });
                if bare {
                    if let Some(first) = r.as_ref().ok().and_then(|p| p.first()) {
                        router::replace(format!("/insights/projects/{}", first.project_id.0), cx);
                    }
                }
                v.projects = r.into();
            },
        ));
    }

    fn load_dashboard(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.project_id else { return };
        self.dashboard = Loadable::Loading;
        self.tasks[1] = Some(spawn_api(
            cx,
            move |c| DashboardServiceClient(c).get_project_dashboard(id),
            |v, r, _| v.dashboard = r.into(),
        ));
    }

    /// The listed projects, plus the open one when the server let the viewer
    /// open a private project the list leaves out.
    fn options(&self) -> Vec<DashboardProject> {
        let mut list = self.projects.ready().cloned().unwrap_or_default();
        if let (Some(id), Some(d)) = (self.project_id, self.dashboard.ready()) {
            if d.project.project_id.0 == id && !list.iter().any(|p| p.project_id.0 == id) {
                list.insert(0, d.project.clone());
            }
        }
        list
    }

    fn picker(&self, cx: &App) -> Option<AnyElement> {
        let options = self.options();
        if options.is_empty() {
            return None;
        }
        let label = |p: &DashboardProject| {
            if p.visibility == "private" {
                t_args(
                    "insights.projectDashboard.privateOption",
                    &[("name", &p.project_name)],
                )
            } else {
                p.project_name.clone()
            }
        };
        let current = options
            .iter()
            .find(|p| Some(p.project_id.0) == self.project_id)
            .map(label)
            .unwrap_or_else(|| t("insights.projectDashboard.pickerPlaceholder"));
        let selected = self.project_id;
        let items: Vec<(i64, String)> =
            options.iter().map(|p| (p.project_id.0, label(p))).collect();
        Some(
            v_flex()
                .gap_1()
                .w(px(280.))
                .child(widgets::muted(t("insights.projectDashboard.pickerLabel"), cx).text_xs())
                .child(
                    Button::new("project-picker")
                        .outline()
                        .w_full()
                        .label(current)
                        .dropdown_caret(true)
                        .dropdown_menu(move |mut menu, _, _| {
                            for (id, name) in &items {
                                let id = *id;
                                menu = menu.item(
                                    PopupMenuItem::new(name.clone())
                                        .checked(selected == Some(id))
                                        .on_click(move |_, _, cx| {
                                            navigate(format!("/insights/projects/{id}"), cx)
                                        }),
                                );
                            }
                            menu
                        }),
                )
                .into_any_element(),
        )
    }

    fn panel(&self, d: &GetProjectDashboardResponse, cx: &App) -> AnyElement {
        let cur = &self.currency;
        let pct = data::progress(d.progress.percent);
        let work = ui::grid(
            vec![
                ui::kpi(
                    t("insights.projectDashboard.progress"),
                    t_args(
                        "insights.projectDashboard.progressValue",
                        &[("percent", &pct.to_string())],
                    ),
                    IconName::CircleCheck,
                    Some(t_args(
                        "insights.projectDashboard.tasksDone",
                        &[
                            ("done", &data::count(d.progress.completed_tasks.0)),
                            ("total", &data::count(d.progress.total_tasks.0)),
                        ],
                    )),
                    None,
                    cx,
                )
                .child(ui::progress_bar(pct, cx)),
                ui::kpi(
                    t("insights.projectDashboard.overdueTasks"),
                    data::count(d.overdue_task_count.0),
                    IconName::TriangleAlert,
                    None,
                    None,
                    cx,
                ),
                ui::kpi(
                    t("insights.projectDashboard.hoursThisMonth"),
                    t_args(
                        "insights.projectDashboard.hoursValue",
                        &[("hours", &data::hours(d.hours.this_month.value.0))],
                    ),
                    IconName::Timer,
                    None,
                    Some(d.hours.this_month.delta_pct),
                    cx,
                ),
                ui::kpi(
                    t("insights.projectDashboard.hoursAllTime"),
                    t_args(
                        "insights.projectDashboard.hoursValue",
                        &[("hours", &data::hours(d.hours.all_time_minutes.0))],
                    ),
                    IconName::Hourglass,
                    None,
                    None,
                    cx,
                ),
            ],
            cx,
        );
        let n = |key: &str, v: i64| t_count(key, v, &[("formatted", &data::count(v))]);
        // The server leaves invoices out when the viewer may not see them.
        let invoices = d.invoices.as_ref().map(|i| {
            let body = if i.invoice_count.0 == 0 {
                widgets::muted(t("insights.projectDashboard.noInvoices"), cx).into_any_element()
            } else {
                ui::grid(
                    vec![
                        ui::kpi(
                            t("insights.projectDashboard.invoiced"),
                            data::money_minor(i.invoiced.0, cur),
                            IconName::FileText,
                            Some(n(
                                "insights.projectDashboard.invoiceCount",
                                i.invoice_count.0,
                            )),
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.projectDashboard.paid"),
                            data::money_minor(i.paid.0, cur),
                            IconName::Wallet,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.projectDashboard.outstanding"),
                            data::money_minor(i.outstanding.0, cur),
                            IconName::Clock,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.projectDashboard.overdueInvoices"),
                            data::money_minor(i.overdue.0, cur),
                            IconName::TriangleAlert,
                            Some(n(
                                "insights.projectDashboard.overdueInvoiceCount",
                                i.overdue_count.0,
                            )),
                            None,
                            cx,
                        ),
                    ],
                    cx,
                )
                .into_any_element()
            };
            v_flex()
                .gap_3()
                .child(widgets::section_title(
                    t("insights.projectDashboard.invoicesTitle"),
                    cx,
                ))
                .child(body)
        });
        let project_id = if d.project.project_id.0 != 0 {
            d.project.project_id.0
        } else {
            self.project_id.unwrap_or(0)
        };
        let more = (d.overdue_task_count.0 - d.overdue_tasks.len() as i64).max(0);
        let overdue = ui::section(
            t("insights.projectDashboard.overdueListTitle"),
            v_flex()
                .gap_1()
                .when(d.overdue_tasks.is_empty(), |this| {
                    this.child(widgets::muted(
                        t("insights.projectDashboard.nothingOverdue"),
                        cx,
                    ))
                })
                .children(
                    d.overdue_tasks
                        .iter()
                        .map(|task| overdue_row(project_id, task, cx)),
                )
                .when(more > 0, |this| {
                    this.child(
                        widgets::muted(n("insights.projectDashboard.moreOverdue", more), cx)
                            .text_xs(),
                    )
                }),
            cx,
        );
        v_flex()
            .gap_6()
            .child(work)
            .children(invoices)
            .child(overdue)
            .into_any_element()
    }
}

fn overdue_row(project_id: i64, task: &OverdueTask, cx: &App) -> impl IntoElement {
    // An assigned task whose name is unknown shows no assignee rather than
    // claiming it is unassigned.
    let assignee = match (&task.assignee_id, &task.assignee_name) {
        (None, _) => Some(t("insights.projectDashboard.unassigned")),
        (Some(id), _) if id.0 == 0 => Some(t("insights.projectDashboard.unassigned")),
        (_, Some(name)) if !name.is_empty() => Some(name.clone()),
        _ => None,
    };
    let mut meta = t_args(
        "insights.projectDashboard.dueOn",
        &[("date", &format::date(&task.due_date))],
    );
    if let Some(a) = assignee {
        meta.push_str(" · ");
        meta.push_str(&a);
    }
    let target = format!("/flow/p/{project_id}/list?openTask={}", task.task_id.0);
    h_flex()
        .id(SharedString::from(format!("overdue-{}", task.task_id.0)))
        .flex_row_dir(cx)
        .justify_between()
        .gap_3()
        .py_1()
        .text_sm()
        .cursor_pointer()
        .hover(|s| s.underline())
        .child(
            div()
                .flex_1()
                .truncate()
                .text_start(cx)
                .child(task.title.clone()),
        )
        .child(widgets::muted(meta, cx).text_xs())
        .on_click(move |_, _, cx| navigate(target.clone(), cx))
}

impl Render for ProjectsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = widgets::page_header(
            t("insights.projectDashboard.title"),
            Some(t("insights.projectDashboard.subtitle").into()),
            self.picker(cx).into_iter().collect(),
            cx,
        );
        let notice = |title: &str, desc: Option<&str>| {
            widgets::empty_state(
                IconName::FolderKanban,
                t(title),
                desc.map(|d| t(d).into()),
                None,
                cx,
            )
            .into_any_element()
        };
        let body = match (&self.projects, self.project_id) {
            (Loadable::Failed(e), _) if e.status() == Some(403) => {
                notice("insights.projectDashboard.noAccess", None)
            }
            (Loadable::Failed(e), _) => {
                widgets::error_state(e, cx.listener(|this, _, _, cx| this.load_projects(cx)), cx)
                    .into_any_element()
            }
            (Loadable::Ready(list), None) if list.is_empty() => notice(
                "insights.projectDashboard.noProjectsTitle",
                Some("insights.projectDashboard.noProjectsDescription"),
            ),
            (_, None) => widgets::loading_state(cx).into_any_element(),
            (_, Some(_)) => match &self.dashboard {
                Loadable::Failed(e) if e.status() == Some(404) => notice(
                    "insights.projectDashboard.notFoundTitle",
                    Some("insights.projectDashboard.notFoundDescription"),
                ),
                Loadable::Failed(e) if e.status() == Some(403) => {
                    notice("insights.projectDashboard.noAccess", None)
                }
                state => widgets::loadable(
                    state,
                    cx.listener(|this, _, _, cx| this.load_dashboard(cx)),
                    |d| self.panel(d, cx),
                    cx,
                ),
            },
        };
        widgets::page("insights-projects", header, body)
    }
}
