//! `/team/:id`: member details, app access, effective access and groups.

use super::{
    access_editor, app_label, assigned_profile_ids_by_app, fetch_all_roles, member_type_picker,
    role_label, AccessDraft,
};
use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    Icon,
};
use rtylr_api::contracts::hub::permission::v1::CustomRole;
use rtylr_api::contracts::hub::team::groups::v1::{Group, GroupsServiceClient};
use rtylr_api::contracts::hub::team::members::v1::{MembersServiceClient, StaffUserWithGroups};
use rtylr_api::contracts::hub::team::permissions::v1::{
    PermissionsServiceClient, UpdatePermissionsRequest,
};
use rtylr_ui::prelude::*;

pub struct MemberPage {
    id: i64,
    member: Loadable<StaffUserWithGroups>,
    roles: Vec<CustomRole>,
    all_groups: Vec<Group>,
    editing: bool,
    picking_group: bool,
    name: Entity<InputState>,
    draft: AccessDraft,
    saving: bool,
    _tasks: Vec<Task<()>>,
}

fn draft(this: &mut MemberPage) -> &mut AccessDraft {
    &mut this.draft
}

fn draft_from(m: &StaffUserWithGroups) -> AccessDraft {
    AccessDraft {
        admin: m.member_type == "admin",
        apps: m.licensed_app_ids.clone(),
        profiles: assigned_profile_ids_by_app(&m.permission_profile_assignments, "explicit"),
    }
}

fn is_owner(m: &StaffUserWithGroups) -> bool {
    m.effective_access.as_ref().is_some_and(|a| a.is_owner)
}

impl MemberPage {
    pub fn new(id: Option<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            id: id.unwrap_or_default(),
            member: Loadable::Loading,
            roles: vec![],
            all_groups: vec![],
            editing: false,
            picking_group: false,
            name: ui::input(window, cx, t("team.memberDetail.nameLabel"), ""),
            draft: AccessDraft::default(),
            saving: false,
            _tasks: vec![],
        };
        this._tasks
            .push(spawn_api(cx, fetch_all_roles, |this: &mut Self, r, _| {
                this.roles = r.unwrap_or_default()
            }));
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if self.id <= 0 {
            self.member = Loadable::Failed(ApiError::NotFound(Some(t(
                "team.memberDetail.notFoundTitle",
            ))));
            return;
        }
        self.member = Loadable::Loading;
        let id = self.id;
        self._tasks.push(spawn_api(
            cx,
            move |c| MembersServiceClient(c).get_member(id),
            |this: &mut Self, r, _| {
                this.member = r.map(|r| r.user).into();
            },
        ));
        if can(cx, "hub:groups:manage") {
            self._tasks.push(spawn_api(
                cx,
                |c| GroupsServiceClient(c).list_groups(),
                |this: &mut Self, r, _| {
                    this.all_groups = r.map(|r| r.groups).unwrap_or_default();
                },
            ));
        }
    }

    fn start_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.member.ready() else { return };
        self.draft = draft_from(m);
        let name = m.full_name.clone();
        ui::set_value(&self.name, name, window, cx);
        self.editing = true;
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.member.ready() else { return };
        let name = ui::value(&self.name, cx);
        if name.is_empty() {
            notify::error(window, t("team.memberDetail.nameRequired"), cx);
            return;
        }
        let body = UpdatePermissionsRequest {
            user_id: m.id,
            full_name: Some(name),
            member_type: self.draft.member_type().into(),
            licensed_app_ids: self.draft.licensed_apps(),
            permission_profile_assignments: self
                .draft
                .assignments(&m.permission_profile_assignments),
            group_ids: m.groups.iter().map(|g| g.id).collect(),
            replace_group_ids: true,
            replace_licensed_app_ids: true,
            replace_permission_profile_assignments: true,
        };
        let id = self.id;
        self.saving = true;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| {
                let value =
                    serde_json::to_value(&body).map_err(|e| ApiError::Encode(e.to_string()))?;
                PermissionsServiceClient(c).update_permissions(id, &value)
            },
            |this: &mut Self, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("common.toasts.memberUpdated"), cx);
                        this.editing = false;
                        // Effective access is resolved server-side; refetch.
                        this.load(cx);
                    }
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{}: {}",
                            t("common.toasts.failedUpdateMember"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
            },
        ));
    }

    fn group_action(
        &mut self,
        group_id: i64,
        add: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.id;
        self.saving = true;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| {
                if add {
                    GroupsServiceClient(c).add_group_members(
                        group_id,
                        &serde_json::json!({ "user_ids": [id.to_string()] }),
                    )?;
                } else {
                    GroupsServiceClient(c).remove_group_member(group_id, id)?;
                }
                Ok(())
            },
            move |this: &mut Self, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(()) => {
                        let key = if add {
                            "common.toasts.membersAdded"
                        } else {
                            "team.memberDetail.removedFromGroup"
                        };
                        notify::success(window, t(key), cx);
                        this.picking_group = false;
                        this.load(cx);
                    }
                    Err(e) if add => notify::api_error(window, &e, cx),
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{}: {}",
                            t("team.memberDetail.removeFromGroupFailed"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
            },
        ));
    }

    fn deactivate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.member.ready() else { return };
        let name = m.full_name.clone();
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            t_args(
                "team.memberDetail.confirmDeactivateTitle",
                &[("name", &name)],
            ),
            t("team.memberDetail.confirmDeactivateDescription"),
            true,
            move |window, cx| {
                let _ = view.update(cx, |this, cx| {
                    let id = this.id;
                    this._tasks.push(spawn_api_in(
                        window,
                        cx,
                        move |c| MembersServiceClient(c).remove_member(id),
                        |this: &mut Self, r, window, cx| match r {
                            Ok(_) => {
                                notify::success(window, t("common.toasts.memberDeactivated"), cx);
                                this.load(cx);
                            }
                            Err(e) => notify::api_error(window, &e, cx),
                        },
                    ));
                });
            },
        );
    }

    fn render_details(
        &self,
        m: &StaffUserWithGroups,
        can_edit: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let owner = is_owner(m);
        let mut card = widgets::card(cx)
            .child(widgets::section_title(
                t("team.memberDetail.detailsTitle"),
                cx,
            ))
            .child(widgets::muted(
                t("team.memberDetail.detailsDescription"),
                cx,
            ));
        if self.editing {
            card = card
                .child(widgets::field(
                    t("team.memberDetail.nameLabel"),
                    Input::new(&self.name),
                    None,
                    cx,
                ))
                .when(!owner, |c| {
                    c.child(widgets::field(
                        t("team.memberDetail.memberTypeLabel"),
                        member_type_picker("member", &self.draft, self.saving, draft, cx),
                        None,
                        cx,
                    ))
                });
            if self.draft.admin {
                card = card.child(widgets::muted(t("team.memberDetail.adminFullAccess"), cx));
            } else if !owner {
                card = card
                    .child(widgets::section_title(
                        t("team.memberDetail.permissionProfiles"),
                        cx,
                    ))
                    .child(access_editor(
                        "member",
                        &self.draft,
                        &self.roles,
                        self.saving,
                        draft,
                        cx,
                    ));
                if self.draft.apps.iter().any(|a| a == "pos") {
                    card = card.child(widgets::muted(
                        t("desktopWorkspace.team.posLocationsOnWeb"),
                        cx,
                    ));
                }
            }
            card = card.child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .child(
                        Button::new("member-save")
                            .primary()
                            .label(t("common.save"))
                            .loading(self.saving)
                            .disabled(self.saving)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    )
                    .child(
                        Button::new("member-cancel")
                            .outline()
                            .label(t("common.cancel"))
                            .disabled(self.saving)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.editing = false;
                                cx.notify();
                            })),
                    ),
            );
        } else {
            card = card
                .child(widgets::key_value(
                    t("team.memberDetail.nameLabel"),
                    m.full_name.clone(),
                    cx,
                ))
                .child(widgets::key_value(
                    t("desktop.account.email"),
                    m.email.clone(),
                    cx,
                ))
                .child(widgets::key_value(
                    t("team.memberDetail.memberTypeLabel"),
                    role_label(if owner {
                        "owner"
                    } else {
                        m.member_type.as_str()
                    }),
                    cx,
                ))
                .child(widgets::key_value(
                    t("team.list.colStatus"),
                    t(if m.is_active {
                        "team.list.activeStatus"
                    } else {
                        "team.list.inactiveStatus"
                    }),
                    cx,
                ))
                .when(can_edit, |c| {
                    c.child(
                        h_flex().flex_row_dir(cx).child(
                            Button::new("member-edit")
                                .outline()
                                .icon(Icon::new(IconName::Pencil))
                                .label(t("common.edit"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.start_edit(window, cx)),
                                ),
                        ),
                    )
                });
        }
        card
    }

    fn render_apps(&self, m: &StaffUserWithGroups, cx: &App) -> Div {
        let mut card = widgets::card(cx)
            .child(widgets::section_title(
                t("team.memberDetail.appAccessTitle"),
                cx,
            ))
            .child(widgets::muted(
                t("team.memberDetail.appAccessDescription"),
                cx,
            ));
        if m.licensed_app_ids.is_empty() {
            card = card.child(widgets::muted(
                t("team.memberDetail.noAppsAssignedTitle"),
                cx,
            ));
        }
        let by_app = assigned_profile_ids_by_app(&m.permission_profile_assignments, "explicit");
        for app in &m.licensed_app_ids {
            let names: Vec<String> = by_app
                .get(app)
                .into_iter()
                .flatten()
                .map(|id| {
                    self.roles
                        .iter()
                        .find(|r| r.id.to_string() == *id)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| id.clone())
                })
                .collect();
            let value = if names.is_empty() {
                t("team.memberDetail.noPermissionProfile")
            } else {
                names.join(", ")
            };
            card = card.child(widgets::key_value(app_label(app), value, cx));
        }
        card
    }

    fn render_effective(&self, m: &StaffUserWithGroups, cx: &App) -> Div {
        let apps: Vec<_> = m
            .effective_access
            .iter()
            .flat_map(|a| a.apps.iter())
            .filter(|a| a.licensed && a.has_access)
            .collect();
        let mut card = widgets::card(cx)
            .child(widgets::section_title(
                t("team.memberDetail.effectiveAccessTitle"),
                cx,
            ))
            .child(widgets::muted(
                t("team.memberDetail.effectiveAccessDescription"),
                cx,
            ))
            .child(widgets::muted(t("team.memberDetail.ownershipNote"), cx).text_xs());
        if apps.is_empty() {
            return card
                .child(
                    div()
                        .font_medium()
                        .text_start(cx)
                        .child(t("team.memberDetail.noEffectiveAccessTitle")),
                )
                .child(widgets::muted(
                    t("team.memberDetail.noEffectiveAccessDescription"),
                    cx,
                ));
        }
        for a in apps {
            let scopes: usize = a.permission_scopes.iter().map(|g| g.scopes.len()).sum();
            let sources = if a.sources.is_empty() {
                t("team.memberDetail.directSource")
            } else {
                a.sources.join(", ")
            };
            card = card.child(
                v_flex()
                    .gap_0p5()
                    .py_1()
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .justify_between()
                            .child(div().font_medium().child(app_label(&a.app_id)))
                            .child(widgets::muted(sources, cx)),
                    )
                    .child(widgets::muted(
                        format!(
                            "{} • {}",
                            t_count(
                                "team.memberDetail.permissionCount",
                                a.permissions.len() as i64,
                                &[]
                            ),
                            t_count("team.memberDetail.scopeCount", scopes as i64, &[])
                        ),
                        cx,
                    )),
            );
        }
        card
    }

    fn render_groups(&self, m: &StaffUserWithGroups, cx: &mut Context<Self>) -> Div {
        let manage = can(cx, "hub:groups:manage");
        let mut card = widgets::card(cx)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .items_center()
                    .child(widgets::section_title(
                        t("team.memberDetail.groupsTitle"),
                        cx,
                    ))
                    .when(manage, |d| {
                        d.child(
                            Button::new("member-add-group")
                                .outline()
                                .small()
                                .icon(Icon::new(IconName::Plus))
                                .label(t("team.memberDetail.addToGroup"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.picking_group = !this.picking_group;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(widgets::muted(t("team.memberDetail.groupsDescription"), cx));
        if m.groups.is_empty() {
            card = card.child(widgets::muted(t("team.memberDetail.notInGroupTitle"), cx));
        }
        for g in &m.groups {
            let gid = g.id.get();
            card = card.child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .items_center()
                    .child(
                        Button::new(SharedString::from(format!("open-group-{gid}")))
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::Folder))
                            .label(g.name.clone())
                            .on_click(move |_, _, cx| navigate(format!("/team/groups/{gid}"), cx)),
                    )
                    .when(manage, |d| {
                        d.child(
                            Button::new(SharedString::from(format!("rm-group-{gid}")))
                                .ghost()
                                .small()
                                .icon(Icon::new(IconName::X))
                                .tooltip(t_args(
                                    "team.groupDetail.removeMemberAriaLabel",
                                    &[("name", &m.full_name)],
                                ))
                                .disabled(self.saving)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.group_action(gid, false, window, cx)
                                })),
                        )
                    }),
            );
        }
        if self.picking_group {
            let candidates: Vec<&Group> = self
                .all_groups
                .iter()
                .filter(|g| !m.groups.iter().any(|mg| mg.id == g.id))
                .collect();
            card = card.child(h_flex().flex_row_dir(cx).flex_wrap().gap_2().children(
                candidates.into_iter().map(|g| {
                    let gid = g.id.get();
                    Button::new(SharedString::from(format!("add-group-{gid}")))
                        .outline()
                        .small()
                        .label(g.name.clone())
                        .disabled(self.saving)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.group_action(gid, true, window, cx)
                        }))
                }),
            ));
        }
        card
    }
}

impl Render for MemberPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_edit = can(cx, "hub:team:edit");
        let body = match &self.member {
            Loadable::Ready(m) => {
                let m = m.clone();
                let owner = is_owner(&m);
                ui::column(cx)
                    .child(self.render_details(&m, can_edit, cx))
                    .child(self.render_apps(&m, cx))
                    .child(self.render_effective(&m, cx))
                    .child(self.render_groups(&m, cx))
                    .when(can_edit && !owner && m.is_active, |c| {
                        c.child(
                            widgets::card(cx)
                                .border_color(cx.theme().danger)
                                .child(widgets::section_title(
                                    t("team.memberDetail.deactivateLabel"),
                                    cx,
                                ))
                                .child(widgets::muted(
                                    t("team.memberDetail.deactivateDescription"),
                                    cx,
                                ))
                                .child(
                                    h_flex().flex_row_dir(cx).child(
                                        Button::new("member-deactivate")
                                            .danger()
                                            .label(t("team.memberDetail.deactivateButton"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.deactivate(window, cx)
                                            })),
                                    ),
                                ),
                        )
                    })
                    .into_any_element()
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        let title = self
            .member
            .ready()
            .map(|m| m.full_name.clone())
            .unwrap_or_else(|| t("team.memberDetail.pageTitle"));
        let subtitle = self
            .member
            .ready()
            .map(|m| SharedString::from(m.email.clone()));
        widgets::page(
            "team-member",
            v_flex()
                .gap_2()
                .child(h_flex().flex_row_dir(cx).child(ui::back_button(
                    "member-back",
                    t("team.memberDetail.backToTeam"),
                    "/team",
                )))
                .child(widgets::page_header(title, subtitle, vec![], cx)),
            body,
        )
    }
}
