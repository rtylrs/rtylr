//! `/roles`: permission profiles (custom roles) per app, with the searchable
//! permission checklist the web uses for create and edit.

use crate::team::{app_label, fetch_all_roles};
use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    Icon,
};
use rtylr_api::contracts::hub::permission::v1::{
    CreateRoleRequest, CustomRole, PermissionDefinition, PermissionServiceClient, UpdateRoleBody,
};
use rtylr_ui::prelude::*;
use std::collections::BTreeSet;

const ROLE_APPS: &[&str] = &[
    "dash", "pos", "flow", "finance", "erp", "hr", "crm", "insights", "menu", "recruit",
];

/// `resource / sub · action`, as the web labels catalog entries.
pub fn permission_label(p: &PermissionDefinition) -> String {
    format!("{} · {}", p.resource.replace(':', " / "), p.action)
}

pub fn filter_catalog<'a>(
    catalog: &'a [PermissionDefinition],
    app: &str,
    query: &str,
) -> Vec<&'a PermissionDefinition> {
    let needle = query.trim().to_lowercase();
    catalog
        .iter()
        .filter(|p| p.app_id == app)
        .filter(|p| {
            needle.is_empty()
                || format!("{} {}", permission_label(p), p.key)
                    .to_lowercase()
                    .contains(&needle)
        })
        .collect()
}

/// Permissions added and removed by an edit, each sorted.
pub fn permission_diff(before: &[String], after: &[String]) -> (Vec<String>, Vec<String>) {
    let b: BTreeSet<&String> = before.iter().collect();
    let a: BTreeSet<&String> = after.iter().collect();
    (
        a.difference(&b).map(|s| s.to_string()).collect(),
        b.difference(&a).map(|s| s.to_string()).collect(),
    )
}

#[derive(Clone)]
enum Editing {
    New,
    Role(Box<CustomRole>),
}

pub struct RolesPage {
    roles: Loadable<Vec<CustomRole>>,
    catalog: Vec<PermissionDefinition>,
    editing: Option<Editing>,
    app: String,
    name: Entity<InputState>,
    description: Entity<InputState>,
    search: Entity<InputState>,
    selected: Vec<String>,
    expanded: BTreeSet<i64>,
    saving: bool,
    _tasks: Vec<Task<()>>,
    _subs: Vec<Subscription>,
}

impl RolesPage {
    pub fn new(create: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = ui::input(
            window,
            cx,
            t("common.permissionProfiles.searchPermissions"),
            "",
        );
        let subs = vec![
            cx.subscribe(&search, |_: &mut Self, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            roles: Loadable::Loading,
            catalog: vec![],
            editing: None,
            app: "dash".into(),
            name: ui::input(
                window,
                cx,
                t("common.permissionProfiles.namePlaceholder"),
                "",
            ),
            description: ui::input(
                window,
                cx,
                t("common.permissionProfiles.optionalDescription"),
                "",
            ),
            search,
            selected: vec![],
            expanded: BTreeSet::new(),
            saving: false,
            _tasks: vec![],
            _subs: subs,
        };
        this._tasks.push(spawn_api(
            cx,
            |c| PermissionServiceClient(c).list_permission_catalog(),
            |this: &mut Self, r, _| {
                this.catalog = r.map(|r| r.permissions).unwrap_or_default();
            },
        ));
        this.load(cx);
        if create && can(cx, "hub:roles:create") {
            this.open(Editing::New, window, cx);
        }
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.roles = Loadable::Loading;
        self._tasks
            .push(spawn_api(cx, fetch_all_roles, |this: &mut Self, r, _| {
                this.roles = r.into()
            }));
    }

    fn open(&mut self, editing: Editing, window: &mut Window, cx: &mut Context<Self>) {
        let (app, name, desc, perms) = match &editing {
            Editing::New => ("dash".to_string(), String::new(), String::new(), vec![]),
            Editing::Role(r) => (
                r.app_id.clone(),
                r.name.clone(),
                r.description.clone(),
                r.permissions.clone(),
            ),
        };
        self.app = app;
        self.selected = perms;
        ui::set_value(&self.name, name, window, cx);
        ui::set_value(&self.description, desc, window, cx);
        ui::set_value(&self.search, "", window, cx);
        self.editing = Some(editing);
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.clone() else {
            return;
        };
        let name = ui::value(&self.name, cx);
        if name.is_empty() {
            return;
        }
        let description = ui::value(&self.description, cx);
        let permissions = self.selected.clone();
        self.saving = true;
        let task = match editing {
            Editing::New => {
                let body = CreateRoleRequest {
                    name,
                    description,
                    app_id: Some(self.app.clone()),
                    permissions,
                    ..Default::default()
                };
                spawn_api_in(
                    window,
                    cx,
                    move |c| PermissionServiceClient(c).create_role(&body).map(|_| ()),
                    |this: &mut Self, r, window, cx| {
                        this.finish(
                            r,
                            "common.toasts.roleCreated",
                            "common.toasts.failedCreateRole",
                            window,
                            cx,
                        )
                    },
                )
            }
            Editing::Role(role) => {
                let body = UpdateRoleBody {
                    name,
                    description,
                    permissions,
                    ..Default::default()
                };
                let id = role.id;
                spawn_api_in(
                    window,
                    cx,
                    move |c| {
                        PermissionServiceClient(c)
                            .update_role(id, &body)
                            .map(|_| ())
                    },
                    |this: &mut Self, r, window, cx| {
                        this.finish(
                            r,
                            "common.toasts.roleUpdated",
                            "common.toasts.failedUpdateRole",
                            window,
                            cx,
                        )
                    },
                )
            }
        };
        self._tasks.push(task);
    }

    fn finish(
        &mut self,
        r: Result<(), ApiError>,
        ok: &str,
        failed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = false;
        match r {
            Ok(()) => {
                notify::success(window, t(ok), cx);
                self.editing = None;
                self.load(cx);
            }
            Err(e) => notify::error(window, format!("{}: {}", t(failed), error_message(&e)), cx),
        }
    }

    fn archive(&mut self, role: CustomRole, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            format!("{} {}", t("common.archive"), role.name),
            role.description.clone(),
            true,
            move |window, cx| {
                let id = role.id;
                let _ = view.update(cx, |this, cx| {
                    this._tasks.push(spawn_api_in(
                        window,
                        cx,
                        move |c| PermissionServiceClient(c).delete_role(id).map(|_| ()),
                        |this: &mut Self, r, window, cx| {
                            this.finish(
                                r,
                                "common.toasts.roleArchived",
                                "common.toasts.failedArchiveRole",
                                window,
                                cx,
                            )
                        },
                    ));
                });
            },
        );
    }

    fn render_form(&self, editing: &Editing, cx: &mut Context<Self>) -> Div {
        let is_new = matches!(editing, Editing::New);
        let view = cx.entity().downgrade();
        let query = ui::value(&self.search, cx);
        let visible: Vec<PermissionDefinition> = filter_catalog(&self.catalog, &self.app, &query)
            .into_iter()
            .cloned()
            .collect();
        let list = if visible.is_empty() {
            widgets::muted(
                t_args(
                    "common.permissionProfiles.noPermissionMatches",
                    &[("query", &query)],
                ),
                cx,
            )
            .into_any_element()
        } else {
            v_flex()
                .id("perm-list")
                .max_h(px(360.))
                .overflow_y_scroll()
                .gap_1()
                .children(visible.into_iter().map(|p| {
                    let checked = self.selected.contains(&p.key);
                    let key = p.key.clone();
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .child(
                            Checkbox::new(SharedString::from(format!("perm-{}", p.key)))
                                .label(permission_label(&p))
                                .checked(checked)
                                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                    this.selected.retain(|k| k != &key);
                                    if *on {
                                        this.selected.push(key.clone());
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(widgets::muted(p.key.clone(), cx).text_xs())
                        .when(p.is_high_risk, |d| {
                            d.child(widgets::status_tag(
                                t("common.permissionProfiles.highImpact"),
                                Tone::Danger,
                            ))
                        })
                        .when(p.is_sensitive, |d| {
                            d.child(widgets::status_tag(
                                t("common.permissionProfiles.sensitive"),
                                Tone::Warning,
                            ))
                        })
                }))
                .into_any_element()
        };
        let mut card = widgets::card(cx).child(widgets::section_title(
            t(if is_new {
                "common.permissionProfiles.create"
            } else {
                "common.permissionProfiles.edit"
            }),
            cx,
        ));
        if is_new {
            card = card.child(widgets::field(
                t("common.roleManagement.application"),
                ui::choices(
                    "role-app",
                    ROLE_APPS
                        .iter()
                        .map(|a| (a.to_string(), a.to_uppercase()))
                        .collect(),
                    &self.app,
                    move |app, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.app = app;
                            this.selected.clear();
                            cx.notify();
                        });
                    },
                    cx,
                ),
                None,
                cx,
            ));
        }
        card = card
            .child(widgets::field(
                t("common.permissionProfiles.name"),
                Input::new(&self.name),
                None,
                cx,
            ))
            .child(widgets::field(
                t("common.description"),
                Input::new(&self.description),
                None,
                cx,
            ))
            .child(widgets::section_title(
                t("common.roleManagement.permissions"),
                cx,
            ))
            .child(Input::new(&self.search).cleanable(true))
            .child(list);
        if let Editing::Role(role) = editing {
            let (added, removed) = permission_diff(&role.permissions, &self.selected);
            if !added.is_empty() || !removed.is_empty() {
                card = card.child(widgets::muted(
                    t_args(
                        "desktopWorkspace.roles.diff",
                        &[
                            ("added", &added.len().to_string()),
                            ("removed", &removed.len().to_string()),
                        ],
                    ),
                    cx,
                ));
            }
        }
        card.child(
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .child(
                    Button::new("role-submit")
                        .primary()
                        .label(t(if is_new {
                            "common.permissionProfiles.create"
                        } else {
                            "common.save"
                        }))
                        .loading(self.saving)
                        .disabled(self.saving || ui::value(&self.name, cx).is_empty())
                        .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                )
                .child(
                    Button::new("role-cancel")
                        .outline()
                        .label(t("common.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editing = None;
                            cx.notify();
                        })),
                ),
        )
    }

    fn render_roles(&self, roles: &[CustomRole], cx: &mut Context<Self>) -> AnyElement {
        if roles.is_empty() {
            return widgets::empty_state(
                IconName::ShieldCheck,
                t("common.permissionProfiles.empty"),
                None,
                None,
                cx,
            )
            .into_any_element();
        }
        let (can_edit, can_archive) = (can(cx, "hub:roles:edit"), can(cx, "hub:roles:archive"));
        v_flex()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .children(roles.iter().map(|role| {
                let id = role.id.get();
                let open = self.expanded.contains(&id);
                let (edit_role, archive_role) = (role.clone(), role.clone());
                v_flex()
                    .px_4()
                    .py_3()
                    .gap_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .w_full()
                            .gap_3()
                            .items_center()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        h_flex()
                                            .flex_row_dir(cx)
                                            .gap_2()
                                            .child(
                                                div()
                                                    .font_medium()
                                                    .text_start(cx)
                                                    .child(role.name.clone()),
                                            )
                                            .when(role.is_archived, |d| {
                                                d.child(widgets::status_tag(
                                                    t("common.archive"),
                                                    Tone::Neutral,
                                                ))
                                            }),
                                    )
                                    .when(!role.description.is_empty(), |d| {
                                        d.child(widgets::muted(role.description.clone(), cx))
                                    }),
                            )
                            .child(
                                div().w(px(110.)).child(widgets::status_tag(
                                    app_label(&role.app_id),
                                    Tone::Neutral,
                                )),
                            )
                            .child(
                                Button::new(SharedString::from(format!("perms-{id}")))
                                    .ghost()
                                    .small()
                                    .label(t_count(
                                        "common.permissionProfiles.permissionCount",
                                        role.permissions.len() as i64,
                                        &[],
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.expanded.remove(&id) {
                                            this.expanded.insert(id);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .when(can_edit && !role.is_system, |d| {
                                d.child(
                                    Button::new(SharedString::from(format!("edit-role-{id}")))
                                        .ghost()
                                        .small()
                                        .icon(Icon::new(IconName::Pencil))
                                        .tooltip(t("common.edit"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open(
                                                Editing::Role(Box::new(edit_role.clone())),
                                                window,
                                                cx,
                                            )
                                        })),
                                )
                            })
                            .when(can_archive && !role.is_system && !role.is_archived, |d| {
                                d.child(
                                    Button::new(SharedString::from(format!("archive-role-{id}")))
                                        .ghost()
                                        .small()
                                        .icon(Icon::new(IconName::Archive))
                                        .tooltip(t("common.archive"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.archive(archive_role.clone(), window, cx)
                                        })),
                                )
                            }),
                    )
                    .when(open, |d| {
                        d.child(
                            ui::column(cx).gap_0p5().children(
                                role.permissions
                                    .iter()
                                    .map(|p| widgets::muted(p.clone(), cx).text_xs()),
                            ),
                        )
                    })
            }))
            .into_any_element()
    }
}

impl Render for RolesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = vec![];
        if can(cx, "hub:roles:create") {
            actions.push(
                Button::new("new-role")
                    .primary()
                    .icon(Icon::new(IconName::Plus))
                    .label(t("common.permissionProfiles.new"))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.open(Editing::New, window, cx)),
                    )
                    .into_any_element(),
            );
        }
        let list = match &self.roles {
            Loadable::Ready(roles) => {
                let roles = roles.clone();
                self.render_roles(&roles, cx)
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        let form = self
            .editing
            .clone()
            .map(|e| ui::column(cx).child(self.render_form(&e, cx)));
        widgets::page(
            "roles",
            widgets::page_header(
                t("common.permissionProfiles.title"),
                Some(t("common.permissionProfiles.description").into()),
                actions,
                cx,
            ),
            v_flex().gap_4().children(form).child(list),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{filter_catalog, permission_diff, permission_label};
    use rtylr_api::contracts::hub::permission::v1::PermissionDefinition;

    fn perm(app: &str, key: &str, resource: &str, action: &str) -> PermissionDefinition {
        PermissionDefinition {
            app_id: app.into(),
            key: key.into(),
            resource: resource.into(),
            action: action.into(),
            ..Default::default()
        }
    }

    #[test]
    fn catalog_is_scoped_to_the_app_and_searchable_by_label_or_key() {
        let catalog = vec![
            perm("erp", "erp:products:view", "products", "view"),
            perm("erp", "erp:stock:adjust", "inventory:stock", "adjust"),
            perm("hr", "hr:employees:view", "employees", "view"),
        ];
        assert_eq!(filter_catalog(&catalog, "erp", "").len(), 2);
        assert_eq!(
            filter_catalog(&catalog, "erp", "INVENTORY / stock").len(),
            1
        );
        assert_eq!(filter_catalog(&catalog, "erp", "products:view").len(), 1);
        assert!(filter_catalog(&catalog, "hr", "products").is_empty());
        assert_eq!(permission_label(&catalog[1]), "inventory / stock · adjust");
    }

    #[test]
    fn diff_reports_added_and_removed_permissions() {
        let before = vec!["a".to_string(), "b".to_string()];
        let after = vec!["b".to_string(), "c".to_string(), "c".to_string()];
        assert_eq!(
            permission_diff(&before, &after),
            (vec!["c".to_string()], vec!["a".to_string()])
        );
        assert_eq!(permission_diff(&before, &before), (vec![], vec![]));
    }
}
