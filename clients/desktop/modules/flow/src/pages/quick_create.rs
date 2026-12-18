//! Quick create (the web's `QuickCreate` dialog): title, project, priority
//! and description. Without a project the server files the task in the
//! caller's Inbox project.

use crate::model::Priority;
use crate::{api, ui};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    menu::{DropdownMenu as _, PopupMenuItem},
    WindowExt as _,
};
use rtylr_api::contracts::flow::project::v2::Project;
use rtylr_ui::prelude::*;

pub struct QuickCreateForm {
    title: Entity<InputState>,
    description: Entity<TextareaState>,
    projects: Loadable<Vec<Project>>,
    project: Option<i64>,
    priority: Priority,
    saving: bool,
    error: Option<String>,
    _tasks: Vec<Task<()>>,
    _sub: Subscription,
}

impl QuickCreateForm {
    fn new(project: Option<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let title = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t("flow.quickCreate.titlePlaceholder"))
        });
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 8)
                .placeholder(t("flow.quickCreate.descriptionPlaceholder"))
        });
        let sub = cx.subscribe_in(&title, window, |this, _, e: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = e {
                this.submit(window, cx);
            }
        });
        let load = spawn_api(cx, api::projects, |this, r, _| this.projects = r.into());
        Self {
            title,
            description,
            projects: Loadable::Loading,
            project,
            priority: Priority::Medium,
            saving: false,
            error: None,
            _tasks: vec![load],
            _sub: sub,
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.title.read(cx).value().trim().to_string();
        if title.is_empty() {
            self.error = Some(t("flowToasts.task.titleRequired"));
            cx.notify();
            return;
        }
        if self.saving {
            return;
        }
        self.saving = true;
        self.error = None;
        let mut body = api::new_task(self.project.unwrap_or(0), &title);
        body.priority = self.priority.wire().to_string();
        body.description = self.description.read(cx).value().trim().to_string();
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| api::create_task(c, body),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(task) => {
                        let id = if task.identifier.is_empty() {
                            format!("T-{}", task.id.0)
                        } else {
                            task.identifier
                        };
                        notify::success(
                            window,
                            t_args("flowToasts.task.createdWithId", &[("id", &id)]),
                            cx,
                        );
                        ui::tasks_changed(cx);
                        window.close_dialog(cx);
                    }
                    Err(e) => this.error = Some(error_message(&e)),
                }
            },
        ));
        cx.notify();
    }
}

impl Render for QuickCreateForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let projects: Vec<(i64, String)> = self
            .projects
            .ready()
            .map(|ps| {
                ps.iter()
                    .filter(|p| p.archived_at.is_none())
                    .map(|p| (p.id.0, p.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let project_label = self
            .project
            .and_then(|id| {
                projects
                    .iter()
                    .find(|(p, _)| *p == id)
                    .map(|(_, n)| n.clone())
            })
            .unwrap_or_else(|| t("flowNav.inbox"));
        let current = self.project;
        let project_menu = {
            let this = this.clone();
            Button::new("qc-project")
                .outline()
                .small()
                .label(project_label)
                .dropdown_caret(true)
                .dropdown_menu(move |mut menu, _, _| {
                    let set = |id: Option<i64>| {
                        let this = this.clone();
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            this.update(cx, |f, cx| {
                                f.project = id;
                                cx.notify();
                            })
                        }
                    };
                    menu = menu.item(
                        PopupMenuItem::new(t("flowNav.inbox"))
                            .checked(current.is_none())
                            .on_click(set(None)),
                    );
                    for (id, name) in &projects {
                        menu = menu.item(
                            PopupMenuItem::new(name.clone())
                                .checked(current == Some(*id))
                                .on_click(set(Some(*id))),
                        );
                    }
                    menu.max_h(px(360.)).scrollable(true)
                })
        };
        let priority = self.priority;
        let priority_menu = {
            let this = this.clone();
            Button::new("qc-priority")
                .outline()
                .small()
                .icon(ui::priority_icon(priority, cx))
                .label(t(priority.label_key()))
                .dropdown_caret(true)
                .dropdown_menu(move |mut menu, _, _| {
                    for p in Priority::ALL {
                        let this = this.clone();
                        menu = menu.item(
                            PopupMenuItem::new(t(p.label_key()))
                                .checked(p == priority)
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |f, cx| {
                                        f.priority = p;
                                        cx.notify();
                                    })
                                }),
                        );
                    }
                    menu
                })
        };
        v_flex()
            .gap_3()
            .child(Input::new(&self.title))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .child(project_menu)
                    .child(priority_menu),
            )
            .child(Textarea::new(&self.description))
            .when_some(self.error.clone(), |d, e| {
                d.child(widgets::inline_error(e, cx))
            })
            .child(
                h_flex().flex_row_dir(cx).justify_end().gap_2().child(
                    Button::new("qc-create")
                        .primary()
                        .label(if self.saving {
                            t("flow.quickCreate.creating")
                        } else {
                            t("flow.quickCreate.createTask")
                        })
                        .loading(self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                ),
            )
    }
}

pub fn open(project: Option<i64>, window: &mut Window, cx: &mut App) {
    let form = cx.new(|cx| QuickCreateForm::new(project, window, cx));
    let title = form.read(cx).title.clone();
    title.update(cx, |s, cx| s.focus(window, cx));
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(t("flow.quickCreate.title"))
            .w(px(520.))
            .child(form.clone())
    });
}
