//! `/team`: members with search, filters, bulk actions and access requests.

use super::{app_label, display_name, fetch_team, is_owner, licensed_apps, role_label, TeamWindow};
use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    Icon,
};
use rtylr_api::contracts::hub::team::access::v1::{AccessRequest, AccessServiceClient};
use rtylr_api::contracts::hub::team::groups::v1::{Group, GroupsServiceClient};
use rtylr_api::contracts::hub::team::members::v1::{MembersServiceClient, StaffUserPayload};
use rtylr_ui::prelude::*;
use std::collections::BTreeSet;

const PER_PAGE: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeFilter {
    All,
    Admin,
    Member,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusFilter {
    All,
    Active,
    Inactive,
}

pub struct TeamPage {
    team: Loadable<TeamWindow>,
    requests: Vec<AccessRequest>,
    groups: Vec<Group>,
    search: Entity<InputState>,
    type_filter: TypeFilter,
    status_filter: StatusFilter,
    page: usize,
    selected: BTreeSet<i64>,
    picking_group: bool,
    busy: bool,
    _tasks: Vec<Task<()>>,
    _subs: Vec<Subscription>,
}

fn matches(m: &StaffUserPayload, query: &str, tf: TypeFilter, sf: StatusFilter) -> bool {
    let q = query.to_lowercase();
    let text = q.is_empty()
        || m.full_name.to_lowercase().contains(&q)
        || m.email.to_lowercase().contains(&q);
    let kind = if is_owner(m) {
        "owner"
    } else {
        m.member_type.as_str()
    };
    let type_ok = match tf {
        TypeFilter::All => true,
        TypeFilter::Admin => kind == "admin",
        TypeFilter::Member => kind == "member",
    };
    let status_ok = match sf {
        StatusFilter::All => true,
        StatusFilter::Active => m.is_active,
        StatusFilter::Inactive => !m.is_active,
    };
    text && type_ok && status_ok
}

impl TeamPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = ui::input(window, cx, t("team.list.searchPlaceholder"), "");
        let subs = vec![
            cx.subscribe(&search, |this: &mut Self, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    this.page = 0;
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            team: Loadable::Loading,
            requests: vec![],
            groups: vec![],
            search,
            type_filter: TypeFilter::All,
            status_filter: StatusFilter::All,
            page: 0,
            selected: BTreeSet::new(),
            picking_group: false,
            busy: false,
            _tasks: vec![],
            _subs: subs,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.team = Loadable::Loading;
        self._tasks = vec![
            spawn_api(cx, fetch_team, |this: &mut Self, r, _| this.team = r.into()),
            // Requests and groups are secondary: a failure hides their extras
            // but never the member list.
            spawn_api(
                cx,
                |c| AccessServiceClient(c).list_access_requests(),
                |this: &mut Self, r, _| {
                    this.requests = r.map(|r| r.requests).unwrap_or_default();
                },
            ),
            spawn_api(
                cx,
                |c| GroupsServiceClient(c).list_groups(),
                |this: &mut Self, r, _| {
                    this.groups = r.map(|r| r.groups).unwrap_or_default();
                },
            ),
        ];
    }

    fn filtered(&self, cx: &App) -> Vec<StaffUserPayload> {
        let q = ui::value(&self.search, cx);
        self.team
            .ready()
            .map(|w| {
                w.members
                    .iter()
                    .filter(|m| matches(m, &q, self.type_filter, self.status_filter))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    fn approve(&mut self, req: AccessRequest, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        let body = serde_json::json!({ "app": req.app, "user_id": req.user_id.to_string() });
        let id = req.id;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| AccessServiceClient(c).approve_access_request(id, &body),
            |this: &mut Self, r, window, cx| {
                this.busy = false;
                match r {
                    Ok(res) => {
                        notify::success(window, res.message, cx);
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn deactivate(&mut self, ids: Vec<i64>, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| {
                for id in ids {
                    MembersServiceClient(c).remove_member(id)?;
                }
                Ok(())
            },
            |this: &mut Self, r, window, cx| {
                this.busy = false;
                match r {
                    Ok(()) => {
                        notify::success(window, t("common.toasts.memberDeactivated"), cx);
                        this.selected.clear();
                    }
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{}: {}",
                            t("common.toasts.failedDeactivateMember"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
                this.load(cx);
            },
        ));
    }

    fn confirm_deactivate(
        &mut self,
        members: Vec<StaffUserPayload>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids: Vec<i64> = members
            .iter()
            .filter(|m| !is_owner(m))
            .map(|m| m.id.get())
            .collect();
        if ids.is_empty() {
            notify::error(window, t("team.list.ownersCannotBeDeactivated"), cx);
            return;
        }
        let (title, body) = if members.len() == 1 {
            let name = display_name(&members[0]);
            (
                t_args("team.list.deactivateTitle", &[("name", &name)]),
                t("team.list.deactivateDescription"),
            )
        } else {
            (
                t_count("team.list.bulkDeactivateTitle", ids.len() as i64, &[]),
                t("team.list.bulkDeactivateDescription"),
            )
        };
        let view = cx.entity().downgrade();
        notify::confirm(window, cx, title, body, true, move |window, cx| {
            let ids = ids.clone();
            let _ = view.update(cx, |this, cx| this.deactivate(ids, window, cx));
        });
    }

    fn add_to_group(&mut self, group_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.selected.iter().map(|id| id.to_string()).collect();
        if ids.is_empty() {
            return;
        }
        self.busy = true;
        let body = serde_json::json!({ "user_ids": ids });
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| GroupsServiceClient(c).add_group_members(group_id, &body),
            |this: &mut Self, r, window, cx| {
                this.busy = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("common.toasts.membersAdded"), cx);
                        this.selected.clear();
                        this.picking_group = false;
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn render_requests(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.requests.is_empty() {
            return None;
        }
        let rows = self.requests.iter().map(|req| {
            let who = if req.requester_name.is_empty() {
                req.requester_email.clone()
            } else {
                req.requester_name.clone()
            };
            let r = req.clone();
            h_flex()
                .flex_row_dir(cx)
                .w_full()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .child(ui::avatar(&who, cx))
                        .child(div().text_sm().child(t_args(
                            "desktopWorkspace.team.wantsAccess",
                            &[("name", &who), ("app", &app_label(&req.app))],
                        ))),
                )
                .child(
                    Button::new(SharedString::from(format!("grant-{}", req.id)))
                        .small()
                        .primary()
                        .label(t("desktopWorkspace.team.grant"))
                        .disabled(self.busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.approve(r.clone(), window, cx)
                        })),
                )
                .into_any_element()
        });
        Some(
            widgets::card(cx)
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .child(Icon::new(IconName::Bell).size_4())
                        .child(widgets::section_title(
                            t_count(
                                "desktopWorkspace.team.pendingRequests",
                                self.requests.len() as i64,
                                &[],
                            ),
                            cx,
                        )),
                )
                .children(rows)
                .into_any_element(),
        )
    }

    fn render_row(&self, m: &StaffUserPayload, cx: &mut Context<Self>) -> AnyElement {
        let id = m.id.get();
        let name = display_name(m);
        let checked = self.selected.contains(&id);
        let owner = is_owner(m);
        let apps = licensed_apps(m);
        let email = m.email.clone();
        let member = m.clone();
        let menu_member = m.clone();
        h_flex()
            .id(SharedString::from(format!("member-{id}")))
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
            .on_click(move |_, _, cx| navigate(format!("/team/{id}"), cx))
            .child(
                div().w(px(28.)).child(
                    Checkbox::new(SharedString::from(format!("sel-{id}")))
                        .accessibility_label(t_args("team.list.selectMember", &[("name", &name)]))
                        .checked(checked)
                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                            if *on {
                                this.selected.insert(id);
                            } else {
                                this.selected.remove(&id);
                            }
                            cx.stop_propagation();
                            cx.notify();
                        })),
                ),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_1()
                    .min_w(px(220.))
                    .gap_2()
                    .items_center()
                    .child(ui::avatar(&name, cx))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .truncate()
                                    .text_start(cx)
                                    .child(name.clone()),
                            )
                            .child(widgets::muted(email.clone(), cx).text_xs().truncate()),
                    ),
            )
            .child(div().w(px(110.)).child(widgets::status_tag(
                role_label(if owner {
                    "owner"
                } else {
                    m.member_type.as_str()
                }),
                if owner { Tone::Info } else { Tone::Neutral },
            )))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .w(px(240.))
                    .flex_wrap()
                    .gap_1()
                    .when(apps.is_empty(), |d| {
                        d.child(widgets::muted(t("team.list.noLicenses"), cx).text_xs())
                    })
                    .children(
                        apps.iter()
                            .map(|a| widgets::status_tag(app_label(a), Tone::Neutral)),
                    ),
            )
            .child(div().w(px(90.)).child(if m.is_active {
                widgets::status_tag(t("team.list.activeStatus"), Tone::Success)
            } else {
                widgets::status_tag(t("team.list.inactiveStatus"), Tone::Danger)
            }))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_1()
                    .child(
                        Button::new(SharedString::from(format!("mail-{id}")))
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::Mail))
                            .tooltip(t("desktopWorkspace.team.sendEmail"))
                            .disabled(email.is_empty())
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                cx.open_url(&format!("mailto:{email}"));
                            }),
                    )
                    .when(!owner, |d| {
                        d.child(
                            Button::new(SharedString::from(format!("deact-{id}")))
                                .ghost()
                                .small()
                                .icon(Icon::new(IconName::UserX))
                                .tooltip(t("team.list.deactivateConfirm"))
                                .disabled(self.busy || !menu_member.is_active)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.confirm_deactivate(vec![member.clone()], window, cx)
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(window_data) = self.team.ready() else {
            return div().into_any_element();
        };
        let filtered = self.filtered(cx);
        if filtered.is_empty() {
            let query = ui::value(&self.search, cx);
            let (title, body) = if !query.is_empty() {
                (
                    "team.list.noMembersMatchTitle",
                    "team.list.noMembersMatchDescription",
                )
            } else if !window_data.members.is_empty() {
                (
                    "team.list.noMembersForFilters",
                    "team.list.noMembersForFiltersDescription",
                )
            } else {
                ("team.list.noMembersTitle", "team.list.noMembersDescription")
            };
            let action = if !window_data.members.is_empty() {
                Button::new("clear-filters")
                    .outline()
                    .label(t("team.list.clearFilters"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        ui::set_value(&this.search, "", window, cx);
                        this.type_filter = TypeFilter::All;
                        this.status_filter = StatusFilter::All;
                        this.page = 0;
                        cx.notify();
                    }))
            } else {
                Button::new("empty-invite")
                    .primary()
                    .label(t("common.nav.addMember"))
                    .on_click(|_, _, cx| navigate("/team/invite", cx))
            };
            return widgets::empty_state(
                IconName::Users,
                t(title),
                Some(t(body).into()),
                Some(action.into_any_element()),
                cx,
            )
            .into_any_element();
        }
        let pages = ui::page_count(filtered.len(), PER_PAGE);
        let page = self.page.min(pages - 1);
        let page_rows: Vec<StaffUserPayload> = filtered
            .iter()
            .skip(page * PER_PAGE)
            .take(PER_PAGE)
            .cloned()
            .collect();
        let page_ids: Vec<i64> = page_rows.iter().map(|m| m.id.get()).collect();
        let all_selected =
            !page_ids.is_empty() && page_ids.iter().all(|id| self.selected.contains(id));
        let summary = if window_data.has_more {
            t_args(
                "team.list.showingTruncated",
                &[("count", &filtered.len().to_string())],
            )
        } else {
            t_count("team.list.memberCount", filtered.len() as i64, &[])
        };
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
                div().w(px(28.)).child(
                    Checkbox::new("select-page")
                        .accessibility_label(t("team.list.selectAllOnPage"))
                        .checked(all_selected)
                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                            for id in &page_ids {
                                if *on {
                                    this.selected.insert(*id);
                                } else {
                                    this.selected.remove(id);
                                }
                            }
                            cx.notify();
                        })),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.))
                    .text_start(cx)
                    .child(t("team.list.colMember")),
            )
            .child(
                div()
                    .w(px(110.))
                    .text_start(cx)
                    .child(t("team.list.colRole")),
            )
            .child(
                div()
                    .w(px(240.))
                    .text_start(cx)
                    .child(t("team.list.colLicenses")),
            )
            .child(
                div()
                    .w(px(90.))
                    .text_start(cx)
                    .child(t("team.list.colStatus")),
            )
            .child(div().w(px(64.)));
        let rows: Vec<AnyElement> = page_rows.iter().map(|m| self.render_row(m, cx)).collect();
        let view = cx.entity().downgrade();
        v_flex()
            .gap_3()
            .child(
                v_flex()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_hidden()
                    .child(header)
                    .children(rows),
            )
            .child(ui::pager(
                "team-pager",
                summary,
                page,
                pages,
                move |p, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.page = p;
                        cx.notify();
                    });
                },
                cx,
            ))
            .into_any_element()
    }

    fn render_bulk_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.selected.is_empty() {
            return None;
        }
        let count = self.selected.len();
        let mut bar = widgets::card(cx).child(
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(div().text_sm().font_medium().child(t_count(
                    "desktopWorkspace.team.selected",
                    count as i64,
                    &[],
                )))
                .child(
                    Button::new("bulk-group")
                        .outline()
                        .small()
                        .icon(Icon::new(IconName::FolderOpen))
                        .label(t("team.memberDetail.addToGroup"))
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.picking_group = !this.picking_group;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("bulk-deactivate")
                        .danger()
                        .small()
                        .icon(Icon::new(IconName::UserX))
                        .label(t("team.list.deactivateConfirm"))
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, window, cx| {
                            let members: Vec<StaffUserPayload> = this
                                .team
                                .ready()
                                .map(|w| {
                                    w.members
                                        .iter()
                                        .filter(|m| this.selected.contains(&m.id.get()))
                                        .cloned()
                                        .collect()
                                })
                                .unwrap_or_default();
                            this.confirm_deactivate(members, window, cx);
                        })),
                )
                .child(
                    Button::new("bulk-clear")
                        .ghost()
                        .small()
                        .icon(Icon::new(IconName::X))
                        .tooltip(t("team.list.clearSelection"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.selected.clear();
                            this.picking_group = false;
                            cx.notify();
                        })),
                ),
        );
        if self.picking_group {
            bar = bar.child(widgets::section_title(
                t_count("team.list.addToGroupTitle", count as i64, &[]),
                cx,
            ));
            if self.groups.is_empty() {
                bar = bar.child(widgets::muted(t("team.groups.noGroupsTitle"), cx));
            }
            bar = bar.child(h_flex().flex_row_dir(cx).flex_wrap().gap_2().children(
                self.groups.iter().map(|g| {
                    let gid = g.id.get();
                    Button::new(SharedString::from(format!("pick-group-{gid}")))
                        .outline()
                        .small()
                        .label(g.name.clone())
                        .disabled(self.busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.add_to_group(gid, window, cx)
                        }))
                }),
            ));
        }
        Some(bar.into_any_element())
    }
}

impl Render for TeamPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subtitle = self.team.ready().map(|w| {
            SharedString::from(t_count(
                "team.list.memberCount",
                w.members.len() as i64,
                &[],
            ))
        });
        let invite = Button::new("invite")
            .primary()
            .icon(Icon::new(IconName::UserPlus))
            .label(t("common.nav.addMember"))
            .disabled(!can(cx, "hub:team:invite"))
            .on_click(|_, _, cx| navigate("/team/invite", cx))
            .into_any_element();
        let view = cx.entity().downgrade();
        let view2 = view.clone();
        let filters = widgets::toolbar(
            vec![
                div()
                    .w(px(320.))
                    .child(Input::new(&self.search).cleanable(true))
                    .into_any_element(),
                ui::choices(
                    "type-filter",
                    vec![
                        (TypeFilter::All, t("team.list.allTypes")),
                        (TypeFilter::Admin, t("common.roleLabels.admin")),
                        (TypeFilter::Member, t("common.roleLabels.member")),
                    ],
                    &self.type_filter,
                    move |v, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.type_filter = v;
                            this.page = 0;
                            cx.notify();
                        });
                    },
                    cx,
                )
                .into_any_element(),
                ui::choices(
                    "status-filter",
                    vec![
                        (StatusFilter::All, t("team.list.allStatuses")),
                        (StatusFilter::Active, t("team.list.activeStatus")),
                        (StatusFilter::Inactive, t("team.list.inactiveStatus")),
                    ],
                    &self.status_filter,
                    move |v, _, cx| {
                        let _ = view2.update(cx, |this, cx| {
                            this.status_filter = v;
                            this.page = 0;
                            cx.notify();
                        });
                    },
                    cx,
                )
                .into_any_element(),
            ],
            cx,
        );
        let list = match &self.team {
            Loadable::Ready(_) => self.render_list(cx),
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        widgets::page(
            "team",
            widgets::page_header(t("common.nav.team"), subtitle, vec![invite], cx),
            v_flex()
                .gap_4()
                .children(self.render_requests(cx))
                .child(filters)
                .children(self.render_bulk_bar(cx))
                .child(list),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{matches, StatusFilter, TypeFilter};
    use rtylr_api::contracts::hub::team::members::v1::StaffUserPayload;
    use rtylr_api::contracts::hub::user::v1::EffectiveAccess;

    #[test]
    fn filters_by_text_type_and_status() {
        let admin = StaffUserPayload {
            full_name: "Sara Haddad".into(),
            email: "sara@x.io".into(),
            member_type: "admin".into(),
            is_active: true,
            ..Default::default()
        };
        let owner = StaffUserPayload {
            member_type: "admin".into(),
            effective_access: Some(EffectiveAccess {
                is_owner: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        let gone = StaffUserPayload {
            email: "old@x.io".into(),
            member_type: "member".into(),
            is_active: false,
            ..Default::default()
        };
        assert!(matches(&admin, "SARA", TypeFilter::All, StatusFilter::All));
        assert!(matches(
            &admin,
            "x.io",
            TypeFilter::Admin,
            StatusFilter::Active
        ));
        assert!(
            !matches(&owner, "", TypeFilter::Admin, StatusFilter::All),
            "owners are not listed as admins"
        );
        assert!(matches(
            &gone,
            "",
            TypeFilter::Member,
            StatusFilter::Inactive
        ));
        assert!(!matches(&gone, "", TypeFilter::All, StatusFilter::Active));
    }
}
