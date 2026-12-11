//! Flow's shared view pieces: page root with key bindings, task rows,
//! priority/status marks, the cross-screen refresh bus and the filter bar.

use crate::model::{self, Priority, Task, TaskFilter};
use crate::{keys as act, routes};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    Icon,
};
use rtylr_ui::prelude::*;

/// Fired after any task write so open lists refresh, the desktop stand-in for
/// the web's query invalidation.
#[derive(Clone, Debug)]
pub struct TasksChanged;

pub struct FlowBus;
impl EventEmitter<TasksChanged> for FlowBus {}

struct GlobalBus(Entity<FlowBus>);
impl Global for GlobalBus {}

pub fn bus(cx: &mut App) -> Entity<FlowBus> {
    if let Some(b) = cx.try_global::<GlobalBus>() {
        return b.0.clone();
    }
    let b = cx.new(|_| FlowBus);
    cx.set_global(GlobalBus(b.clone()));
    b
}

pub fn tasks_changed(cx: &mut App) {
    bus(cx).update(cx, |_, cx| cx.emit(TasksChanged));
}

pub fn me(cx: &App) -> Option<i64> {
    user(cx).map(|u| u.id.0).filter(|id| *id != 0)
}

/// Root of every Flow page: the key context for Flow's shortcuts and the
/// handlers for its go-to chords and quick create.
pub fn page_root(focus: &FocusHandle, default_project: Option<i64>) -> Div {
    fn go(path: &str, cx: &mut App) {
        if routes::can_open(path, effective_access(cx)) {
            navigate(path, cx);
        }
    }
    v_flex()
        .size_full()
        .key_context(act::CONTEXT)
        .track_focus(focus)
        .on_action(|_: &act::GoInbox, _, cx| go("/flow/inbox", cx))
        .on_action(|_: &act::GoMyTasks, _, cx| go("/flow/my-issues", cx))
        .on_action(|_: &act::GoCalendar, _, cx| go("/flow/calendar", cx))
        .on_action(|_: &act::GoTimeline, _, cx| go("/flow/timeline", cx))
        .on_action(|_: &act::GoRoadmap, _, cx| go("/flow/roadmap", cx))
        .on_action(|_: &act::GoInsights, _, cx| go("/flow/insights", cx))
        .on_action(|_: &act::GoCycles, _, cx| go("/flow/cycles", cx))
        .on_action(|_: &act::GoTriage, _, cx| go("/flow/triage", cx))
        .on_action(|_: &act::GoToday, _, cx| go("/flow/today", cx))
        .on_action(move |_: &act::NewTask, window, cx| {
            if can(cx, "flow:tasks:create") {
                crate::pages::quick_create::open(default_project, window, cx);
            }
        })
}

pub fn priority_icon(p: Priority, cx: &App) -> Icon {
    let (name, color) = match p {
        Priority::Urgent => (IconName::TriangleAlert, cx.theme().danger),
        Priority::High => (IconName::SignalHigh, cx.theme().warning),
        Priority::Medium => (IconName::SignalMedium, cx.theme().info),
        Priority::Low => (IconName::SignalLow, cx.theme().muted_foreground),
        Priority::None => (IconName::Minus, cx.theme().muted_foreground),
    };
    Icon::new(name).size_4().text_color(color)
}

pub fn hex_color(raw: &str) -> Option<Hsla> {
    let s = raw.trim();
    if !s.starts_with('#') {
        return None;
    }
    Rgba::try_from(s).ok().map(Hsla::from)
}

pub fn dot(color: Option<Hsla>, cx: &App) -> Div {
    div()
        .size_2()
        .flex_none()
        .rounded_full()
        .bg(color.unwrap_or(cx.theme().muted_foreground))
}

pub fn status_tone(status: &str) -> Tone {
    match status {
        "done" => Tone::Success,
        "cancelled" => Tone::Neutral,
        "in_progress" => Tone::Info,
        "in_review" => Tone::Warning,
        _ => Tone::Neutral,
    }
}

/// The status name a task shows: its custom status when it has one.
pub fn status_name(task: &Task) -> String {
    if task.status_name.trim().is_empty() {
        t(model::status_label_key(&task.status))
    } else {
        task.status_name.clone()
    }
}

pub fn status_chip(task: &Task, cx: &App) -> AnyElement {
    if task.status_name.trim().is_empty() {
        widgets::status_tag(status_name(task), status_tone(&task.status)).into_any_element()
    } else {
        h_flex()
            .flex_row_dir(cx)
            .gap_1()
            .items_center()
            .text_xs()
            .child(dot(hex_color(&task.status_color), cx))
            .child(status_name(task))
            .into_any_element()
    }
}

pub fn avatar(name: &str, cx: &App) -> Div {
    div()
        .size_6()
        .flex_none()
        .rounded_full()
        .bg(cx.theme().secondary)
        .text_color(cx.theme().secondary_foreground)
        .text_xs()
        .flex()
        .items_center()
        .justify_center()
        .child(model::initials(name))
}

pub fn open_task(id: i64, cx: &mut App) {
    navigate(format!("/flow/task/{id}"), cx);
}

/// One task line: priority, identifier, title, project, due date, status and
/// assignee. Activates the task detail.
pub fn task_row(task: &Task, show_project: bool, cx: &App) -> Stateful<Div> {
    let id = task.id.0;
    let p = Priority::parse(&task.priority);
    let today = format::today();
    let due = model::day_of(task.due_date.as_deref()).map(str::to_string);
    let late =
        !model::is_closed(task) && model::parse_day(due.as_deref()).is_some_and(|d| d < today);
    h_flex()
        .id(SharedString::from(format!("task-{id}")))
        .flex_row_dir(cx)
        .w_full()
        .min_h(px(40.))
        .px_3()
        .gap_3()
        .items_center()
        .border_b_1()
        .border_color(cx.theme().border)
        .cursor_pointer()
        .hover(|s| s.bg(cx.theme().accent))
        .on_click(move |_, _, cx| open_task(id, cx))
        .child(priority_icon(p, cx))
        .child(
            div()
                .w(px(72.))
                .flex_none()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .truncate()
                .child(if task.identifier.is_empty() {
                    format!("T-{id}")
                } else {
                    task.identifier.clone()
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .text_start(cx)
                .when(model::is_closed(task), |d| {
                    d.line_through().text_color(cx.theme().muted_foreground)
                })
                .child(task.title.clone()),
        )
        .when(task.blocked, |d| {
            d.child(
                Icon::new(IconName::CircleSlash)
                    .size_4()
                    .text_color(cx.theme().danger),
            )
        })
        .when(show_project && !task.project_name.is_empty(), |d| {
            d.child(
                div()
                    .max_w(px(160.))
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(task.project_name.clone()),
            )
        })
        .when_some(due, |d, due| {
            d.child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(if late {
                        cx.theme().danger
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(format::date(&due)),
            )
        })
        .child(div().flex_none().child(status_chip(task, cx)))
        .child(if task.assignee_name.is_empty() {
            div().size_6().flex_none()
        } else {
            avatar(&task.assignee_name, cx)
        })
}

/// A collapsible section heading with a count.
pub fn section_header(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    count: usize,
    collapsed: bool,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let rtl = rtylr_core::i18n::language().is_rtl();
    let chevron = match (collapsed, rtl) {
        (false, _) => IconName::ChevronDown,
        (true, false) => IconName::ChevronRight,
        (true, true) => IconName::ChevronLeft,
    };
    h_flex()
        .id(ElementId::Name(id.into()))
        .flex_row_dir(cx)
        .gap_2()
        .py_2()
        .items_center()
        .cursor_pointer()
        .text_sm()
        .font_semibold()
        .on_click(on_toggle)
        .child(Icon::new(chevron).size_4())
        .child(label.into())
        .child(
            div()
                .px_1p5()
                .rounded_sm()
                .bg(cx.theme().muted)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(count.to_string()),
        )
}

pub fn list_card(cx: &App) -> Div {
    v_flex()
        .w_full()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .overflow_hidden()
}

/// Header strip used by Flow list screens: title, subtitle and actions.
pub fn header(
    title: impl Into<SharedString>,
    subtitle: Option<String>,
    actions: Vec<AnyElement>,
    cx: &App,
) -> Div {
    div()
        .px_6()
        .py_4()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(widgets::page_header(
            title,
            subtitle.map(Into::into),
            actions,
            cx,
        ))
}

pub fn new_task_button(cx: &App) -> Option<AnyElement> {
    can(cx, "flow:tasks:create").then(|| {
        Button::new("new-task")
            .primary()
            .small()
            .icon(Icon::new(IconName::Plus))
            .label(t("flow.shell.newTask"))
            .tooltip(t("flow.shell.newTask"))
            .on_click(|_, window, cx| window.dispatch_action(Box::new(act::NewTask), cx))
            .into_any_element()
    })
}

#[derive(Clone, Debug)]
pub struct FilterChanged;

/// Search, status and priority filters plus "show completed", for task lists.
pub struct FilterBar {
    pub filter: TaskFilter,
    search: Entity<InputState>,
    _sub: Subscription,
}

impl EventEmitter<FilterChanged> for FilterBar {}

impl FilterBar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("flow.shell.searchPlaceholder")));
        let sub = cx.subscribe(&search, |this, input, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                this.filter.query = input.read(cx).value().to_string();
                cx.emit(FilterChanged);
                cx.notify();
            }
        });
        Self {
            filter: TaskFilter::default(),
            search,
            _sub: sub,
        }
    }

    pub fn focus_search(bar: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let search = bar.read(cx).search.clone();
        search.update(cx, |s, cx| s.focus(window, cx));
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(FilterChanged);
        cx.notify();
    }
}

impl Render for FilterBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let statuses = self.filter.statuses.clone();
        let priorities = self.filter.priorities.clone();
        let status_label = if statuses.is_empty() {
            t("flow.taskDetail.status")
        } else {
            format!("{} · {}", t("flow.taskDetail.status"), statuses.len())
        };
        let priority_label = if priorities.is_empty() {
            t("flow.taskDetail.priority")
        } else {
            format!("{} · {}", t("flow.taskDetail.priority"), priorities.len())
        };
        let status_menu = {
            let this = this.clone();
            Button::new("filter-status")
                .outline()
                .small()
                .label(status_label)
                .dropdown_caret(true)
                .dropdown_menu(move |mut menu, _, _| {
                    for s in model::STATUSES {
                        let this = this.clone();
                        menu = menu.item(
                            PopupMenuItem::new(t(model::status_label_key(s)))
                                .checked(statuses.iter().any(|x| x == s))
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |bar, cx| {
                                        bar.filter.toggle_status(s);
                                        bar.changed(cx);
                                    })
                                }),
                        );
                    }
                    menu
                })
        };
        let priority_menu = {
            let this = this.clone();
            Button::new("filter-priority")
                .outline()
                .small()
                .label(priority_label)
                .dropdown_caret(true)
                .dropdown_menu(move |mut menu, _, _| {
                    for p in Priority::ALL {
                        let this = this.clone();
                        menu = menu.item(
                            PopupMenuItem::new(t(p.label_key()))
                                .checked(priorities.contains(&p))
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |bar, cx| {
                                        bar.filter.toggle_priority(p);
                                        bar.changed(cx);
                                    })
                                }),
                        );
                    }
                    menu
                })
        };
        let show_completed = self.filter.show_completed;
        widgets::toolbar(
            vec![
                div()
                    .w(px(240.))
                    .child(Input::new(&self.search).small().cleanable(true))
                    .into_any_element(),
                status_menu.into_any_element(),
                priority_menu.into_any_element(),
                Checkbox::new("show-completed")
                    .label(t("flow.filters.showCompleted"))
                    .checked(show_completed)
                    .on_click(cx.listener(|bar, checked: &bool, _, cx| {
                        bar.filter.show_completed = *checked;
                        bar.changed(cx);
                    }))
                    .into_any_element(),
            ],
            cx,
        )
        .px_6()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
    }
}
