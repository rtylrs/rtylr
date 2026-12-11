//! Team members, invitations, groups and the shared app-access editor.

pub mod group_detail;
pub mod groups;
pub mod invite;
pub mod list;
pub mod member;

use gpui_kit::component::checkbox::Checkbox;
use rtylr_api::contracts::hub::permission::v1::{
    CustomRole, ListRolesQuery, PermissionServiceClient,
};
use rtylr_api::contracts::hub::team::members::v1::{
    ListTeamQuery, MembersServiceClient, StaffUserPayload,
};
use rtylr_api::contracts::hub::user::v1::PermissionProfileAssignment;
use rtylr_api::Client;
use rtylr_ui::prelude::*;
use std::collections::BTreeMap;

/// Apps a member can be licensed for, in the web's order.
pub const APPS: &[&str] = &[
    "pos", "erp", "hr", "crm", "finance", "flow", "insights", "menu", "recruit",
];

/// The team list fetches one window; search and filters cover it.
pub const FETCH_WINDOW: i32 = 200;

pub fn app_label(app: &str) -> String {
    let key = format!("appNames.short.{app}");
    if rtylr_core::i18n::has_key(&key) {
        t(&key)
    } else {
        app.to_uppercase()
    }
}

pub fn role_label(member_type: &str) -> String {
    let key = format!("common.roleLabels.{member_type}");
    if rtylr_core::i18n::has_key(&key) {
        t(&key)
    } else {
        member_type.to_string()
    }
}

pub type ProfilesByApp = BTreeMap<String, Vec<String>>;

/// Port of `getAssignedProfileIdsByApp`: active profile ids per app for one
/// assignment source.
pub fn assigned_profile_ids_by_app(
    assignments: &[PermissionProfileAssignment],
    source: &str,
) -> ProfilesByApp {
    let mut by_app = ProfilesByApp::new();
    for a in assignments
        .iter()
        .filter(|a| a.assignment_source == source && a.status == "active")
    {
        let ids = by_app.entry(a.app_id.clone()).or_default();
        for id in &a.permission_profile_ids {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    by_app
}

/// Port of `buildPermissionProfileAssignments`: keeps existing assignments
/// (and their scopes) for profiles that stay selected and adds one new
/// unscoped assignment per app for newly selected profiles.
pub fn build_profile_assignments(
    app_ids: &[String],
    by_app: &ProfilesByApp,
    source: &str,
    existing: &[PermissionProfileAssignment],
) -> Vec<PermissionProfileAssignment> {
    let mut out = Vec::new();
    for app in app_ids {
        let mut wanted: Vec<String> = Vec::new();
        for id in by_app.get(app).into_iter().flatten() {
            if !wanted.contains(id) {
                wanted.push(id.clone());
            }
        }
        if wanted.is_empty() {
            continue;
        }
        let retained: Vec<PermissionProfileAssignment> = existing
            .iter()
            .filter(|a| &a.app_id == app && a.assignment_source == source && a.status == "active")
            .map(|a| PermissionProfileAssignment {
                permission_profile_ids: a
                    .permission_profile_ids
                    .iter()
                    .filter(|id| wanted.contains(id))
                    .cloned()
                    .collect(),
                ..a.clone()
            })
            .filter(|a| !a.permission_profile_ids.is_empty())
            .collect();
        let added: Vec<String> = wanted
            .iter()
            .filter(|id| {
                !retained
                    .iter()
                    .any(|a| a.permission_profile_ids.contains(id))
            })
            .cloned()
            .collect();
        out.extend(retained);
        if !added.is_empty() {
            out.push(PermissionProfileAssignment {
                app_id: app.clone(),
                permission_profile_ids: added,
                assignment_source: source.into(),
                status: "active".into(),
                scopes: vec![],
                group_id: None,
            });
        }
    }
    out
}

/// Member type, licences and permission profiles being edited.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessDraft {
    pub admin: bool,
    pub apps: Vec<String>,
    pub profiles: ProfilesByApp,
}

impl AccessDraft {
    pub fn toggle_app(&mut self, app: &str) {
        if let Some(ix) = self.apps.iter().position(|a| a == app) {
            self.apps.remove(ix);
        } else {
            self.apps.push(app.to_string());
        }
    }

    pub fn set_profile(&mut self, app: &str, profile: &str, on: bool) {
        let ids = self.profiles.entry(app.to_string()).or_default();
        ids.retain(|id| id != profile);
        if on {
            ids.push(profile.to_string());
        }
    }

    pub fn member_type(&self) -> &'static str {
        if self.admin {
            "admin"
        } else {
            "member"
        }
    }

    /// What the invite/update payload sends: admins carry no direct access.
    pub fn licensed_apps(&self) -> Vec<String> {
        if self.admin {
            vec![]
        } else {
            APPS.iter()
                .filter(|a| self.apps.iter().any(|s| s == *a))
                .map(|a| a.to_string())
                .collect()
        }
    }

    pub fn group_assignments(
        &self,
        existing: &[PermissionProfileAssignment],
    ) -> Vec<PermissionProfileAssignment> {
        build_profile_assignments(&self.licensed_apps(), &self.profiles, "group", existing)
    }

    pub fn assignments(
        &self,
        existing: &[PermissionProfileAssignment],
    ) -> Vec<PermissionProfileAssignment> {
        if self.admin {
            vec![]
        } else {
            build_profile_assignments(&self.licensed_apps(), &self.profiles, "explicit", existing)
        }
    }
}

pub const GROUP_COLORS: &[&str] = &[
    "#6366f1", "#4583C4", "#10b981", "#f59e0b", "#8b5cf6", "#ef4444", "#64C5B9", "#ec4899",
    "#f97316",
];

/// `#rrggbb` to a GPUI colour; anything else falls back to the default.
pub fn hex_color(hex: &str) -> Hsla {
    let v = hex.trim_start_matches('#');
    let n = (v.len() == 6)
        .then(|| u32::from_str_radix(v, 16).ok())
        .flatten()
        .unwrap_or(0x6366f1);
    rgb(n).into()
}

pub fn color_dot(hex: &str) -> Div {
    div().flex_none().size_3().rounded_full().bg(hex_color(hex))
}

/// Preset colour swatches for a group.
pub fn color_picker<V: 'static>(
    selected: &str,
    set: fn(&mut V, String),
    cx: &mut Context<V>,
) -> AnyElement {
    h_flex()
        .flex_row_dir(cx)
        .gap_2()
        .children(GROUP_COLORS.iter().map(|c| {
            let active = c.eq_ignore_ascii_case(selected);
            let value = c.to_string();
            div()
                .id(SharedString::from(format!("color-{c}")))
                .size_6()
                .rounded_full()
                .cursor_pointer()
                .bg(hex_color(c))
                .border_2()
                .border_color(if active {
                    cx.theme().foreground
                } else {
                    cx.theme().transparent
                })
                .on_click(cx.listener(move |v, _, _, cx| {
                    set(v, value.clone());
                    cx.notify();
                }))
        }))
        .into_any_element()
}

/// Every permission profile, following `next_page` like the web does.
pub fn fetch_all_roles(c: &Client) -> Result<Vec<CustomRole>, ApiError> {
    let mut roles = Vec::new();
    let mut page = 1;
    for _ in 0..100 {
        let res = PermissionServiceClient(c).list_roles(&ListRolesQuery {
            app_id: None,
            page: Some(page),
            page_size: Some(100),
        })?;
        roles.extend(res.roles);
        match res.next_page {
            Some(next) if next > page => page = next,
            _ => break,
        }
    }
    Ok(roles)
}

pub struct TeamWindow {
    pub members: Vec<StaffUserPayload>,
    pub has_more: bool,
}

pub fn fetch_team(c: &Client) -> Result<TeamWindow, ApiError> {
    let res = MembersServiceClient(c).list_team(&ListTeamQuery {
        page: Some(1),
        page_size: Some(FETCH_WINDOW),
    })?;
    let has_more = res.total as usize > res.users.len();
    Ok(TeamWindow {
        members: res.users,
        has_more,
    })
}

pub fn is_owner(m: &StaffUserPayload) -> bool {
    m.effective_access.as_ref().is_some_and(|a| a.is_owner)
}

pub fn display_name(m: &StaffUserPayload) -> String {
    if m.full_name.trim().is_empty() {
        m.email.clone()
    } else {
        m.full_name.clone()
    }
}

/// Licensed apps as the server resolved them, falling back to direct ones.
pub fn licensed_apps(m: &StaffUserPayload) -> Vec<String> {
    match &m.effective_access {
        Some(a) => a
            .apps
            .iter()
            .filter(|a| a.licensed)
            .map(|a| a.app_id.clone())
            .collect(),
        None => m.licensed_app_ids.clone(),
    }
}

/// The licence + permission-profile grid shared by invite, member and group
/// screens. `get` reaches the draft inside the view.
pub fn access_editor<V: 'static>(
    id: &'static str,
    draft: &AccessDraft,
    roles: &[CustomRole],
    disabled: bool,
    get: fn(&mut V) -> &mut AccessDraft,
    cx: &mut Context<V>,
) -> AnyElement {
    let mut rows = v_flex().gap_2();
    for (ix, app) in APPS.iter().enumerate() {
        let licensed = draft.apps.iter().any(|a| a == app);
        let app_s = app.to_string();
        let mut row = v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                Checkbox::new(SharedString::from(format!("{id}-app-{ix}")))
                    .label(app_label(app))
                    .accessibility_label(t_args(
                        "team.groupDetail.licenseAppAriaLabel",
                        &[("app", &app_label(app))],
                    ))
                    .checked(licensed)
                    .disabled(disabled)
                    .on_click(cx.listener(move |v, _: &bool, _, cx| {
                        get(v).toggle_app(&app_s);
                        cx.notify();
                    })),
            );
        if licensed {
            let options: Vec<&CustomRole> = roles
                .iter()
                .filter(|r| r.app_id == *app && !r.is_archived)
                .collect();
            let selected = draft.profiles.get(*app).cloned().unwrap_or_default();
            let picker = if options.is_empty() {
                widgets::muted(t("team.authorization.noProfilesAvailable"), cx).into_any_element()
            } else {
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_3()
                    .children(options.into_iter().map(|role| {
                        let role_id = role.id.to_string();
                        let on = selected.contains(&role_id);
                        let app_s = app.to_string();
                        Checkbox::new(SharedString::from(format!("{id}-{app}-p-{role_id}")))
                            .label(role.name.clone())
                            .checked(on)
                            .disabled(disabled)
                            .on_click(cx.listener(move |v, checked: &bool, _, cx| {
                                get(v).set_profile(&app_s, &role_id, *checked);
                                cx.notify();
                            }))
                    }))
                    .into_any_element()
            };
            row = row.child(
                rtylr_ui::widgets::indent(cx)
                    .child(widgets::muted(
                        t_args(
                            "team.groupDetail.permissionProfileForApp",
                            &[("app", &app_label(app))],
                        ),
                        cx,
                    ))
                    .child(picker),
            );
        }
        rows = rows.child(row);
    }
    rows.into_any_element()
}

/// Admin vs member choice with the web's descriptions.
pub fn member_type_picker<V: 'static>(
    id: &'static str,
    draft: &AccessDraft,
    disabled: bool,
    get: fn(&mut V) -> &mut AccessDraft,
    cx: &mut Context<V>,
) -> AnyElement {
    let option = |admin: bool, cx: &mut Context<V>| {
        let selected = draft.admin == admin;
        let (label, desc) = if admin {
            (
                t("common.roleLabels.admin"),
                t("team.inviteUser.adminAccessDescription"),
            )
        } else {
            (
                t("common.roleLabels.member"),
                t("team.inviteUser.memberAccessDescription"),
            )
        };
        v_flex()
            .id(SharedString::from(format!("{id}-type-{admin}")))
            .flex_1()
            .min_w(px(200.))
            .p_3()
            .gap_1()
            .rounded_md()
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .when(selected, |d| d.bg(cx.theme().secondary))
            .when(!disabled, |d| d.cursor_pointer())
            .child(div().font_semibold().text_start(cx).child(label))
            .child(widgets::muted(desc, cx))
            .when(!disabled, |d| {
                d.on_click(cx.listener(move |v, _, _, cx| {
                    get(v).admin = admin;
                    cx.notify();
                }))
            })
    };
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_2()
        .child(option(false, cx))
        .child(option(true, cx))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{
        assigned_profile_ids_by_app, build_profile_assignments, AccessDraft, ProfilesByApp,
    };
    use rtylr_api::contracts::hub::user::v1::{PermissionProfileAssignment, PermissionScope};

    fn assignment(
        app: &str,
        ids: &[&str],
        source: &str,
        status: &str,
    ) -> PermissionProfileAssignment {
        PermissionProfileAssignment {
            app_id: app.into(),
            permission_profile_ids: ids.iter().map(|s| s.to_string()).collect(),
            assignment_source: source.into(),
            status: status.into(),
            ..Default::default()
        }
    }

    #[test]
    fn reads_only_active_assignments_of_the_source() {
        let got = assigned_profile_ids_by_app(
            &[
                assignment("erp", &["1", "2"], "explicit", "active"),
                assignment("erp", &["2", "3"], "explicit", "active"),
                assignment("erp", &["9"], "group", "active"),
                assignment("hr", &["4"], "explicit", "revoked"),
            ],
            "explicit",
        );
        assert_eq!(
            got.get("erp").cloned(),
            Some(vec!["1".into(), "2".into(), "3".into()])
        );
        assert!(!got.contains_key("hr"));
    }

    #[test]
    fn keeps_scoped_assignments_and_adds_only_new_profiles() {
        let mut scoped = assignment("pos", &["1", "2"], "explicit", "active");
        scoped.scopes = vec![PermissionScope {
            scope_type: "location".into(),
            scope_id: "7".into(),
        }];
        let mut wanted = ProfilesByApp::new();
        wanted.insert("pos".into(), vec!["2".into(), "5".into()]);
        wanted.insert("erp".into(), vec![]);
        let out = build_profile_assignments(
            &["pos".into(), "erp".into()],
            &wanted,
            "explicit",
            &[scoped],
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].permission_profile_ids, vec!["2".to_string()]);
        assert_eq!(out[0].scopes.len(), 1, "existing scopes survive");
        assert_eq!(out[1].permission_profile_ids, vec!["5".to_string()]);
        assert!(out[1].scopes.is_empty());
    }

    #[test]
    fn admins_send_no_direct_access_and_apps_keep_canonical_order() {
        let mut d = AccessDraft::default();
        d.toggle_app("hr");
        d.toggle_app("erp");
        d.set_profile("erp", "3", true);
        assert_eq!(d.licensed_apps(), vec!["erp".to_string(), "hr".to_string()]);
        assert_eq!(d.assignments(&[]).len(), 1);
        d.toggle_app("hr");
        assert_eq!(d.licensed_apps(), vec!["erp".to_string()]);
        d.admin = true;
        assert!(d.licensed_apps().is_empty());
        assert!(d.assignments(&[]).is_empty());
        assert_eq!(d.member_type(), "admin");
    }
}
