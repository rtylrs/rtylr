//! The cross-project task lists: My tasks, Team tasks, Today and Triage.
//! They load the same task shapes and differ in source and grouping.

use crate::model::{self, Bucket};
use crate::ui::{self, FilterBar, FilterChanged, TasksChanged};
use crate::{api, keys};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    Icon,
};
use rtylr_ui::prelude::*;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mine,
    Team,
    Today,
    Triage,
}

pub struct TaskListPage {
    kind: Kind,
    focus: FocusHandle,
    tasks: Loadable<Vec<model::Task>>,
    filter: Option<Entity<FilterBar>>,
    collapsed: HashSet<String>,
    _load: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl TaskListPage {
    pub fn new(kind: Kind, _: &RouteMatch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        keys::ensure(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let bus = ui::bus(cx);
        let mut subs = vec![
            cx.subscribe(&bus, |this, _, _: &TasksChanged, cx| this.load(cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.load(cx);
                }
            }),
        ];
        let filter = matches!(kind, Kind::Mine | Kind::Team).then(|| {
            let bar = cx.new(|cx| FilterBar::new(window, cx));
            subs.push(cx.subscribe(&bar, |_, _, _: &FilterChanged, cx| cx.notify()));
            bar
        });
        let collapsed = Bucket::ORDER
            .iter()
            .filter(|b| b.collapsed_by_default())
            .map(|b| b.label_key().to_string())
            .collect();
        let mut page = Self {
            kind,
            focus,
            tasks: Loadable::Loading,
            filter,
            collapsed,
            _load: None,
            _subs: subs,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if self.tasks.ready().is_none() {
            self.tasks = Loadable::Loading;
        }
        let kind = self.kind;
        self._load = Some(spawn_api(
            cx,
            move |c| match kind {
                Kind::Mine | Kind::Today => api::my_tasks(c),
                Kind::Team | Kind::Triage => api::tasks(c, None),
            },
            |this, r, _| {
                this.tasks = r
                    .map(|mut v| {
                        v.retain(|t| !t.archived);
                        v
                    })
                    .into()
            },
        ));
        cx.notify();
    }

    fn toggle(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.collapsed.remove(&key) {
            self.collapsed.insert(key);
        }
        cx.notify();
    }

    fn title_key(&self) -> &'static str {
        match self.kind {
            Kind::Mine => "flow.shell.myTasks",
            Kind::Team => "flow.shell.teamTasks",
            Kind::Today => "flowNav.focusToday",
            Kind::Triage => "flow.shell.triage",
        }
    }

    fn subtitle(&self, cx: &App) -> Option<String> {
        let tasks = self.tasks.ready()?;
        Some(match self.kind {
            Kind::Mine => t_count("flow.myIssues.taskCount", tasks.len() as i64, &[]),
            Kind::Team => {
                let open: Vec<&model::Task> =
                    tasks.iter().filter(|t| !model::is_closed(t)).collect();
                let people = model::sections_by_person(&open, ui::me(cx)).len();
                t_args(
                    "flow.teamTasks.summary",
                    &[
                        ("tasks", &open.len().to_string()),
                        ("people", &people.to_string()),
                    ],
                )
            }
            Kind::Today => t("flowCommon.focusToday.subtitle"),
            Kind::Triage => t_count(
                "flow.triage.subtitle",
                tasks.iter().filter(|t| model::needs_triage(t)).count() as i64,
                &[],
            ),
        })
    }

    fn section(
        &self,
        key: String,
        label: String,
        tasks: Vec<&model::Task>,
        show_project: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let collapsed = self.collapsed.contains(&key);
        let toggle_key = key.clone();
        v_flex()
            .w_full()
            .child(ui::section_header(
                SharedString::from(format!("sec-{key}")),
                label,
                tasks.len(),
                collapsed,
                cx.listener(move |this, _, _, cx| this.toggle(toggle_key.clone(), cx)),
                cx,
            ))
            .when(!collapsed, |d| {
                d.child(
                    ui::list_card(cx)
                        .children(tasks.into_iter().map(|t| ui::task_row(t, show_project, cx))),
                )
            })
            .into_any_element()
    }

    fn empty(
        &self,
        icon: IconName,
        title: &str,
        body: &str,
        cta: Option<(&str, &'static str)>,
        cx: &App,
    ) -> AnyElement {
        widgets::empty_state(
            icon,
            t(title),
            Some(t(body).into()),
            cta.map(|(label, path)| {
                Button::new("empty-cta")
                    .outline()
                    .small()
                    .label(t(label))
                    .on_click(move |_, _, cx| navigate(path, cx))
                    .into_any_element()
            }),
            cx,
        )
        .into_any_element()
    }

    fn body(&self, tasks: &[model::Task], cx: &mut Context<Self>) -> AnyElement {
        let filter = self
            .filter
            .as_ref()
            .map(|f| f.read(cx).filter.clone())
            .unwrap_or_default();
        let shown: Vec<&model::Task> = tasks.iter().filter(|t| filter.matches(t)).collect();
        let mut sections: Vec<AnyElement> = Vec::new();
        match self.kind {
            Kind::Mine => {
                if tasks.is_empty() {
                    return self.empty(
                        IconName::ListTodo,
                        "flow.myIssues.emptyTitle",
                        "flow.myIssues.emptyDescription",
                        None,
                        cx,
                    );
                }
                let (open, closed) = model::group_my_tasks(&shown, format::today());
                for (bucket, list) in open {
                    sections.push(self.section(
                        bucket.label_key().into(),
                        t(bucket.label_key()),
                        list,
                        true,
                        cx,
                    ));
                }
                if !closed.is_empty() {
                    sections.push(self.section(
                        "completed".into(),
                        t("flow.filters.completed"),
                        closed,
                        true,
                        cx,
                    ));
                }
            }
            Kind::Team => {
                if tasks.is_empty() {
                    return self.empty(
                        IconName::UsersRound,
                        "flow.teamTasks.emptyTitle",
                        "flow.teamTasks.emptyDescription",
                        None,
                        cx,
                    );
                }
                let me = ui::me(cx);
                for (id, name, list) in model::sections_by_person(&shown, me) {
                    let label = if id == 0 {
                        t("flow.filters.unassigned")
                    } else if Some(id) == me {
                        t_args("flow.filters.you", &[("name", &name)])
                    } else {
                        name
                    };
                    sections.push(self.section(format!("person-{id}"), label, list, true, cx));
                }
            }
            Kind::Today => {
                let (pinned, due) = model::focus_today(tasks, ui::me(cx), format::today());
                let backlog = model::backlog_count(tasks, ui::me(cx));
                if backlog > 0 {
                    sections.push(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .gap_1()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(t_count(
                                "flowCommon.focusToday.backlogHint",
                                backlog as i64,
                                &[],
                            ))
                            .child(
                                Button::new("to-triage")
                                    .link()
                                    .small()
                                    .label(t("flow.shell.triage"))
                                    .on_click(|_, _, cx| navigate("/flow/triage", cx)),
                            )
                            .child(t("flowCommon.focusToday.backlogHintSuffix"))
                            .into_any_element(),
                    );
                }
                if pinned.is_empty() && due.is_empty() {
                    sections.push(self.empty(
                        IconName::Sun,
                        "flowCommon.focusToday.emptyTitle",
                        "flowCommon.focusToday.emptyHint",
                        Some(("flow.shell.myTasks", "/flow/my-issues")),
                        cx,
                    ));
                } else {
                    if !pinned.is_empty() {
                        sections.push(self.section(
                            "pinned".into(),
                            t("flowCommon.focusToday.pinnedHeading"),
                            pinned,
                            true,
                            cx,
                        ));
                    }
                    if !due.is_empty() {
                        sections.push(self.section(
                            "due".into(),
                            t("flowCommon.focusToday.dueTodayHeading"),
                            due,
                            true,
                            cx,
                        ));
                    }
                }
            }
            Kind::Triage => {
                let list: Vec<&model::Task> =
                    tasks.iter().filter(|t| model::needs_triage(t)).collect();
                if list.is_empty() {
                    return self.empty(
                        IconName::Eye,
                        "flow.triage.emptyTitle",
                        "flow.triage.emptyDescription",
                        Some(("flow.triage.emptyCta", "/flow/my-issues")),
                        cx,
                    );
                }
                sections.push(
                    ui::list_card(cx)
                        .children(list.into_iter().map(|t| ui::task_row(t, true, cx)))
                        .into_any_element(),
                );
            }
        }
        if sections.is_empty() && filter.is_active() {
            return widgets::muted(t("flow.filters.noMatches"), cx)
                .py_6()
                .text_center()
                .into_any_element();
        }
        v_flex()
            .w_full()
            .gap_3()
            .children(sections)
            .into_any_element()
    }
}

impl Render for TaskListPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions: Vec<AnyElement> = Vec::new();
        if matches!(self.kind, Kind::Mine) {
            actions.extend(ui::new_task_button(cx));
        }
        actions.push(
            Button::new("refresh")
                .ghost()
                .small()
                .icon(Icon::new(IconName::RefreshCw))
                .tooltip(t("desktop.actions.refresh"))
                .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                .into_any_element(),
        );
        let subtitle = if self.kind == Kind::Triage {
            self.subtitle(cx)
                .map(|s| format!("{s} · {}", t("flow.triage.explanation")))
        } else {
            self.subtitle(cx)
        };
        let filter = self.filter.clone();
        let show_filter = filter.is_some() && self.tasks.ready().is_some_and(|t| !t.is_empty());
        let body = match &self.tasks {
            Loadable::Ready(tasks) => self.body(tasks, cx),
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        let search_target = filter.clone();
        ui::page_root(&self.focus, None)
            .on_action(move |_: &keys::FocusSearch, window, cx| {
                if let Some(f) = &search_target {
                    FilterBar::focus_search(f, window, cx);
                }
            })
            .child(ui::header(t(self.title_key()), subtitle, actions, cx))
            .when(show_filter, |d| d.children(filter))
            .child(
                div()
                    .id("task-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .child(body),
            )
    }
}
