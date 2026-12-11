//! `/team/groups`: groups that bundle members with shared app access.

use super::{access_editor, color_dot, color_picker, fetch_all_roles, AccessDraft, GROUP_COLORS};
use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    Icon,
};
use rtylr_api::contracts::hub::permission::v1::CustomRole;
use rtylr_api::contracts::hub::team::groups::v1::{CreateGroupRequest, Group, GroupsServiceClient};
use rtylr_ui::prelude::*;

pub struct GroupsPage {
    groups: Loadable<Vec<Group>>,
    roles: Vec<CustomRole>,
    search: Entity<InputState>,
    creating: bool,
    name: Entity<InputState>,
    description: Entity<InputState>,
    color: String,
    draft: AccessDraft,
    saving: bool,
    _tasks: Vec<Task<()>>,
    _subs: Vec<Subscription>,
}

fn draft(this: &mut GroupsPage) -> &mut AccessDraft {
    &mut this.draft
}

fn set_color(this: &mut GroupsPage, c: String) {
    this.color = c;
}

pub fn group_matches(g: &Group, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || g.name.to_lowercase().contains(&q) || g.description.to_lowercase().contains(&q)
}

impl GroupsPage {
    pub fn new(create: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = ui::input(window, cx, t("team.groups.searchPlaceholder"), "");
        let subs = vec![
            cx.subscribe(&search, |_: &mut Self, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            groups: Loadable::Loading,
            roles: vec![],
            search,
            creating: create,
            name: ui::input(window, cx, t("team.groupDetail.namePlaceholder"), ""),
            description: ui::input(window, cx, t("team.groupDetail.descriptionPlaceholder"), ""),
            color: GROUP_COLORS[0].into(),
            draft: AccessDraft::default(),
            saving: false,
            _tasks: vec![],
            _subs: subs,
        };
        this._tasks
            .push(spawn_api(cx, fetch_all_roles, |this: &mut Self, r, _| {
                this.roles = r.unwrap_or_default()
            }));
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.groups = Loadable::Loading;
        self._tasks.push(spawn_api(
            cx,
            |c| GroupsServiceClient(c).list_groups(),
            |this: &mut Self, r, _| {
                this.groups = r.map(|r| r.groups).into();
            },
        ));
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = ui::value(&self.name, cx);
        if name.is_empty() {
            return;
        }
        let body = CreateGroupRequest {
            name,
            description: ui::value(&self.description, cx),
            color: self.color.clone(),
            licensed_app_ids: self.draft.licensed_apps(),
            permission_profile_assignments: self.draft.group_assignments(&[]),
        };
        self.saving = true;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| GroupsServiceClient(c).create_group(&body),
            |this: &mut Self, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(res) => {
                        notify::success(window, t("common.toasts.groupCreated"), cx);
                        navigate(format!("/team/groups/{}", res.group.id), cx);
                    }
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{}: {}",
                            t("common.toasts.failedCreateGroup"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
            },
        ));
    }

    fn delete(&mut self, g: Group, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let id = g.id.get();
        notify::confirm(
            window,
            cx,
            t_args("team.groups.deleteTitle", &[("name", &g.name)]),
            t("team.groups.deleteDescription"),
            true,
            move |window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this._tasks.push(spawn_api_in(
                        window,
                        cx,
                        move |c| GroupsServiceClient(c).delete_group(id),
                        |this: &mut Self, r, window, cx| match r {
                            Ok(_) => {
                                notify::success(window, t("common.toasts.groupDeleted"), cx);
                                this.load(cx);
                            }
                            Err(e) => notify::error(
                                window,
                                format!(
                                    "{}: {}",
                                    t("common.toasts.failedDeleteGroup"),
                                    error_message(&e)
                                ),
                                cx,
                            ),
                        },
                    ));
                });
            },
        );
    }

    fn render_create(&self, cx: &mut Context<Self>) -> Div {
        widgets::card(cx)
            .child(widgets::section_title(
                t("team.groupDetail.newGroupTitle"),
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
            ))
            .child(widgets::section_title(
                t("team.groupDetail.columnPermissionProfile"),
                cx,
            ))
            .child(access_editor(
                "new-group",
                &self.draft,
                &self.roles,
                self.saving,
                draft,
                cx,
            ))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .child(
                        Button::new("group-create")
                            .primary()
                            .label(t("team.groups.newGroup"))
                            .loading(self.saving)
                            .disabled(self.saving || ui::value(&self.name, cx).is_empty())
                            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                    )
                    .child(
                        Button::new("group-create-cancel")
                            .outline()
                            .label(t("common.cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.creating = false;
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_list(&self, groups: &[Group], cx: &mut Context<Self>) -> AnyElement {
        let q = ui::value(&self.search, cx);
        let visible: Vec<Group> = groups
            .iter()
            .filter(|g| group_matches(g, &q))
            .cloned()
            .collect();
        if visible.is_empty() {
            return widgets::empty_state(
                IconName::Folder,
                t(if q.is_empty() {
                    "team.groups.noGroupsTitle"
                } else {
                    "team.groups.noGroupsMatch"
                }),
                Some(t("team.groups.noGroupsDescription").into()),
                None,
                cx,
            )
            .into_any_element();
        }
        let header = h_flex()
            .flex_row_dir(cx)
            .w_full()
            .gap_3()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .flex_1()
                    .text_start(cx)
                    .child(t("team.groups.columnName")),
            )
            .child(
                div()
                    .w(px(160.))
                    .text_start(cx)
                    .child(t("team.groups.columnProfiles")),
            )
            .child(
                div()
                    .w(px(120.))
                    .text_start(cx)
                    .child(t("team.groups.columnMembers")),
            )
            .child(div().w(px(40.)));
        let rows: Vec<AnyElement> = visible
            .into_iter()
            .map(|g| {
                let id = g.id.get();
                let profiles: usize = g
                    .permission_profile_assignments
                    .iter()
                    .map(|a| a.permission_profile_ids.len())
                    .sum();
                let users = if g.member_count == 1 {
                    t("team.groups.userSingular")
                } else {
                    t("team.groups.userPlural")
                };
                let del = g.clone();
                h_flex()
                    .id(SharedString::from(format!("group-{id}")))
                    .flex_row_dir(cx)
                    .w_full()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .items_center()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary))
                    .on_click(move |_, _, cx| navigate(format!("/team/groups/{id}"), cx))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .items_center()
                            .child(color_dot(&g.color))
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_medium()
                                            .truncate()
                                            .text_start(cx)
                                            .child(g.name.clone()),
                                    )
                                    .when(!g.description.is_empty(), |d| {
                                        d.child(
                                            widgets::muted(g.description.clone(), cx)
                                                .text_xs()
                                                .truncate(),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .w(px(160.))
                            .text_sm()
                            .text_start(cx)
                            .child(if profiles == 0 {
                                t("team.groups.noneLabel")
                            } else {
                                t_count("team.groups.profilesCount", profiles as i64, &[])
                            }),
                    )
                    .child(
                        div()
                            .w(px(120.))
                            .text_sm()
                            .text_start(cx)
                            .child(format!("{} {}", g.member_count, users)),
                    )
                    .child(
                        div().w(px(40.)).child(
                            Button::new(SharedString::from(format!("del-group-{id}")))
                                .ghost()
                                .small()
                                .icon(Icon::new(IconName::Trash))
                                .tooltip(t("team.groups.deleteConfirm"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.delete(del.clone(), window, cx)
                                })),
                        ),
                    )
                    .into_any_element()
            })
            .collect();
        v_flex()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .overflow_hidden()
            .child(header)
            .children(rows)
            .into_any_element()
    }
}

impl Render for GroupsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let new = Button::new("new-group")
            .primary()
            .icon(Icon::new(IconName::Plus))
            .label(t("team.groups.newGroup"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.creating = true;
                cx.notify();
            }))
            .into_any_element();
        let list = match &self.groups {
            Loadable::Ready(groups) => {
                let groups = groups.clone();
                self.render_list(&groups, cx)
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        widgets::page(
            "team-groups",
            widgets::page_header(
                t("team.groups.title"),
                Some(t("team.groups.subtitle").into()),
                vec![new],
                cx,
            ),
            v_flex()
                .gap_4()
                .when(self.creating, |d| {
                    d.child(ui::column(cx).child(self.render_create(cx)))
                })
                .child(
                    div()
                        .w(px(320.))
                        .child(Input::new(&self.search).cleanable(true)),
                )
                .child(list),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::group_matches;
    use rtylr_api::contracts::hub::team::groups::v1::Group;

    #[test]
    fn search_covers_name_and_description() {
        let g = Group {
            name: "Store Managers".into(),
            description: "Downtown".into(),
            ..Default::default()
        };
        assert!(group_matches(&g, " store "));
        assert!(group_matches(&g, "downtown"));
        assert!(!group_matches(&g, "kitchen"));
    }
}
