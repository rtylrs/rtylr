//! `/team/groups/:id`: a group's details, app access and members.

use super::{
    access_editor, assigned_profile_ids_by_app, color_dot, color_picker, display_name,
    fetch_all_roles, fetch_team, AccessDraft, TeamWindow,
};
use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputState},
    Icon,
};
use rtylr_api::contracts::hub::permission::v1::CustomRole;
use rtylr_api::contracts::hub::team::groups::v1::{
    GroupDetail, GroupsServiceClient, UpdateGroupRequest,
};
use rtylr_ui::prelude::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Apps,
    Members,
}

pub struct GroupDetailPage {
    id: i64,
    group: Loadable<GroupDetail>,
    roles: Vec<CustomRole>,
    tab: Tab,
    name: Entity<InputState>,
    description: Entity<InputState>,
    color: String,
    draft: AccessDraft,
    adding: bool,
    candidates: Loadable<TeamWindow>,
    to_add: BTreeSet<i64>,
    saving: bool,
    _tasks: Vec<Task<()>>,
}

fn draft(this: &mut GroupDetailPage) -> &mut AccessDraft {
    &mut this.draft
}

fn set_color(this: &mut GroupDetailPage, c: String) {
    this.color = c;
}

impl GroupDetailPage {
    pub fn new(id: Option<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            id: id.unwrap_or_default(),
            group: Loadable::Loading,
            roles: vec![],
            tab: Tab::Apps,
            name: ui::input(window, cx, t("team.groupDetail.namePlaceholder"), ""),
            description: ui::input(window, cx, t("team.groupDetail.descriptionPlaceholder"), ""),
            color: super::GROUP_COLORS[0].into(),
            draft: AccessDraft::default(),
            adding: false,
            candidates: Loadable::Idle,
            to_add: BTreeSet::new(),
            saving: false,
            _tasks: vec![],
        };
        this._tasks
            .push(spawn_api(cx, fetch_all_roles, |this: &mut Self, r, _| {
                this.roles = r.unwrap_or_default()
            }));
        this.load(window, cx);
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.id <= 0 {
            self.group =
                Loadable::Failed(ApiError::NotFound(Some(t("team.groupDetail.loadFailed"))));
            return;
        }
        self.group = Loadable::Loading;
        let id = self.id;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| GroupsServiceClient(c).get_group_detail(id),
            |this: &mut Self, r, window, cx| {
                if let Ok(res) = &r {
                    let g = &res.group;
                    ui::set_value(&this.name, g.name.clone(), window, cx);
                    ui::set_value(&this.description, g.description.clone(), window, cx);
                    this.color = if g.color.is_empty() {
                        super::GROUP_COLORS[0].into()
                    } else {
                        g.color.clone()
                    };
                    this.draft = AccessDraft {
                        admin: false,
                        apps: g.licensed_app_ids.clone(),
                        profiles: assigned_profile_ids_by_app(
                            &g.permission_profile_assignments,
                            "group",
                        ),
                    };
                }
                this.group = r.map(|r| r.group).into();
            },
        ));
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.group.ready() else { return };
        let name = ui::value(&self.name, cx);
        if name.is_empty() {
            return;
        }
        let body = UpdateGroupRequest {
            id: g.id,
            name,
            description: ui::value(&self.description, cx),
            color: self.color.clone(),
            licensed_app_ids: self.draft.licensed_apps(),
            permission_profile_assignments: self
                .draft
                .group_assignments(&g.permission_profile_assignments),
        };
        let id = self.id;
        self.saving = true;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| {
                let value =
                    serde_json::to_value(&body).map_err(|e| ApiError::Encode(e.to_string()))?;
                GroupsServiceClient(c).update_group(id, &value)
            },
            |this: &mut Self, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("common.toasts.groupSaved"), cx);
                        this.load(window, cx);
                    }
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{}: {}",
                            t("common.toasts.failedSaveGroup"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
            },
        ));
    }

    fn open_add(&mut self, cx: &mut Context<Self>) {
        self.adding = true;
        self.to_add.clear();
        self.candidates = Loadable::Loading;
        self._tasks
            .push(spawn_api(cx, fetch_team, |this: &mut Self, r, _| {
                this.candidates = r.into()
            }));
        cx.notify();
    }

    fn add_members(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.to_add.iter().map(|i| i.to_string()).collect();
        if ids.is_empty() {
            return;
        }
        let id = self.id;
        let body = serde_json::json!({ "user_ids": ids });
        self.saving = true;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| GroupsServiceClient(c).add_group_members(id, &body),
            |this: &mut Self, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("common.toasts.membersAdded"), cx);
                        this.adding = false;
                        this.load(window, cx);
                    }
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{}: {}",
                            t("common.toasts.failedAddMembers"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
            },
        ));
    }

    fn remove_member(&mut self, user_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id;
        self.saving = true;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| GroupsServiceClient(c).remove_group_member(id, user_id),
            |this: &mut Self, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("common.toasts.memberRemoved"), cx);
                        this.load(window, cx);
                    }
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{}: {}",
                            t("common.toasts.failedRemoveMember"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
            },
        ));
    }

    fn render_members(&self, g: &GroupDetail, cx: &mut Context<Self>) -> Div {
        let mut card = widgets::card(cx).child(
            h_flex()
                .flex_row_dir(cx)
                .justify_between()
                .items_center()
                .child(widgets::section_title(
                    t_args(
                        if g.members.len() == 1 {
                            "team.groupDetail.membersCountSingular"
                        } else {
                            "team.groupDetail.membersCountPlural"
                        },
                        &[("count", &g.members.len().to_string())],
                    ),
                    cx,
                ))
                .child(
                    Button::new("group-add-members")
                        .outline()
                        .small()
                        .icon(Icon::new(IconName::UserPlus))
                        .label(t("team.groupDetail.addMembersButton"))
                        .on_click(cx.listener(|this, _, _, cx| this.open_add(cx))),
                ),
        );
        if (g.member_count as usize) > g.members.len() {
            card = card.child(widgets::muted(
                t_args(
                    "team.groupDetail.membersTruncated",
                    &[("count", &g.members.len().to_string())],
                ),
                cx,
            ));
        }
        if self.adding {
            card = card.child(self.render_add(g, cx));
        }
        if g.members.is_empty() {
            card = card.child(widgets::empty_state(
                IconName::Users,
                t("team.groupDetail.noMembersTitle"),
                Some(t("team.groupDetail.noMembersDescription").into()),
                None,
                cx,
            ));
        }
        for m in &g.members {
            let uid = m.user_id.get();
            let name = if m.full_name.is_empty() {
                m.email.clone()
            } else {
                m.full_name.clone()
            };
            card = card.child(
                h_flex()
                    .flex_row_dir(cx)
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(ui::avatar(&name, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .text_start(cx)
                                    .child(name.clone()),
                            )
                            .child(widgets::muted(m.email.clone(), cx).text_xs()),
                    )
                    .child(
                        Button::new(SharedString::from(format!("rm-member-{uid}")))
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::X))
                            .tooltip(t_args(
                                "team.groupDetail.removeMemberAriaLabel",
                                &[("name", &name)],
                            ))
                            .disabled(self.saving)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.remove_member(uid, window, cx)
                            })),
                    ),
            );
        }
        card
    }

    fn render_add(&self, g: &GroupDetail, cx: &mut Context<Self>) -> AnyElement {
        let body = match &self.candidates {
            Loadable::Ready(w) => {
                let candidates: Vec<_> = w
                    .members
                    .iter()
                    .filter(|m| m.is_active && !g.members.iter().any(|gm| gm.user_id == m.id))
                    .cloned()
                    .collect();
                if candidates.is_empty() {
                    widgets::muted(t("team.groupDetail.allMembersInGroup"), cx).into_any_element()
                } else {
                    v_flex()
                        .gap_1()
                        .children(candidates.into_iter().map(|m| {
                            let id = m.id.get();
                            Checkbox::new(SharedString::from(format!("cand-{id}")))
                                .label(format!("{} · {}", display_name(&m), m.email))
                                .checked(self.to_add.contains(&id))
                                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                    if *on {
                                        this.to_add.insert(id);
                                    } else {
                                        this.to_add.remove(&id);
                                    }
                                    cx.notify();
                                }))
                        }))
                        .into_any_element()
                }
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.open_add(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        let n = self.to_add.len();
        v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(widgets::section_title(
                t("team.groupDetail.addMembersTitle"),
                cx,
            ))
            .child(body)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .child(
                        Button::new("confirm-add")
                            .primary()
                            .small()
                            .label(t_count("team.groupDetail.addNButton", n as i64, &[]))
                            .disabled(n == 0 || self.saving)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.add_members(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("cancel-add")
                            .outline()
                            .small()
                            .label(t("team.groupDetail.cancelButton"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.adding = false;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
}

impl Render for GroupDetailPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.group {
            Loadable::Ready(g) => {
                let g = g.clone();
                let view = cx.entity().downgrade();
                let tabs = ui::choices(
                    "group-tab",
                    vec![
                        (
                            Tab::Apps,
                            t_args(
                                "team.groupDetail.tabApps",
                                &[("count", &self.draft.apps.len().to_string())],
                            ),
                        ),
                        (
                            Tab::Members,
                            t_args(
                                "team.groupDetail.tabMembers",
                                &[("count", &g.members.len().to_string())],
                            ),
                        ),
                    ],
                    &self.tab,
                    move |tab, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.tab = tab;
                            cx.notify();
                        });
                    },
                    cx,
                );
                let general = widgets::card(cx)
                    .child(widgets::section_title(
                        t("team.groupDetail.generalSection"),
                        cx,
                    ))
                    .child(widgets::field(
                        t("team.groupDetail.labelName"),
                        Input::new(&self.name),
                        None,
                        cx,
                    ))
                    .child(widgets::field(
                        t("team.groupDetail.labelDescription"),
                        Input::new(&self.description),
                        None,
                        cx,
                    ))
                    .child(widgets::field(
                        t("team.groupDetail.labelColor"),
                        color_picker(&self.color, set_color, cx),
                        None,
                        cx,
                    ));
                let tab_body = match self.tab {
                    Tab::Apps => widgets::card(cx)
                        .child(access_editor(
                            "group",
                            &self.draft,
                            &self.roles,
                            self.saving,
                            draft,
                            cx,
                        ))
                        .into_any_element(),
                    Tab::Members => self.render_members(&g, cx).into_any_element(),
                };
                ui::column(cx)
                    .child(general)
                    .child(tabs)
                    .child(tab_body)
                    .into_any_element()
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, window, cx| this.load(window, cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        let (title, color) = self
            .group
            .ready()
            .map(|g| (g.name.clone(), g.color.clone()))
            .unwrap_or_else(|| (t("team.groupDetail.pageTitle"), String::new()));
        let save = Button::new("group-save")
            .primary()
            .label(if self.saving {
                t("team.groupDetail.savingButton")
            } else {
                t("team.groupDetail.saveButton")
            })
            .loading(self.saving)
            .disabled(self.saving || self.group.ready().is_none())
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))
            .into_any_element();
        widgets::page(
            "team-group",
            v_flex()
                .gap_2()
                .child(h_flex().flex_row_dir(cx).child(ui::back_button(
                    "group-back",
                    t("team.groups.title"),
                    "/team/groups",
                )))
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .when(!color.is_empty(), |d| d.child(color_dot(&color)))
                        .child(div().flex_1().child(widgets::page_header(
                            title,
                            None,
                            vec![save],
                            cx,
                        ))),
                ),
            body,
        )
    }
}
