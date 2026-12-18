//! `/team/invite`: invite one member (invitation or direct credentials) or
//! many by email, with member type, group and app access.

use super::{access_editor, fetch_all_roles, member_type_picker, AccessDraft};
use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState, Textarea, TextareaState},
    Icon,
};
use rtylr_api::contracts::hub::permission::v1::CustomRole;
use rtylr_api::contracts::hub::team::groups::v1::{Group, GroupsServiceClient};
use rtylr_api::contracts::hub::team::invitations::v1::{
    BulkInviteRequest, BulkInviteResult, InvitationsServiceClient, InviteUserRequest,
};
use rtylr_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Single,
    Bulk,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Auth {
    Invite,
    Manual,
}

#[derive(Default, Debug, PartialEq)]
struct FieldErrors {
    name: Option<&'static str>,
    email: Option<&'static str>,
    username: Option<&'static str>,
    password: Option<&'static str>,
}

impl FieldErrors {
    fn is_empty(&self) -> bool {
        *self == FieldErrors::default()
    }
}

fn valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !email.chars().any(char::is_whitespace)
        && !domain.contains('@')
        && domain
            .split_once('.')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
}

/// The web's `validateIdentity`, returning locale keys per field.
fn validate(name: &str, email: &str, manual: bool, username: &str, password: &str) -> FieldErrors {
    let mut e = FieldErrors::default();
    if name.trim().is_empty() {
        e.name = Some("team.inviteUser.nameRequired");
    }
    if email.trim().is_empty() {
        e.email = Some("team.inviteUser.emailRequired");
    } else if !valid_email(email.trim()) {
        e.email = Some("team.inviteUser.emailInvalid");
    }
    if manual {
        if username.trim().is_empty() {
            e.username = Some("team.inviteUser.usernameRequired");
        }
        if password.chars().count() < 8 {
            e.password = Some("team.inviteUser.passwordTooShort");
        }
    }
    e
}

/// One email per line; lines without `@` are ignored, as on the web.
fn parse_emails(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.contains('@'))
        .map(str::to_string)
        .collect()
}

pub struct InvitePage {
    tab: Tab,
    auth: Auth,
    name: Entity<InputState>,
    email: Entity<InputState>,
    username: Entity<InputState>,
    password: Entity<InputState>,
    emails: Entity<TextareaState>,
    draft: AccessDraft,
    group: Option<i64>,
    errors: FieldErrors,
    roles: Vec<CustomRole>,
    groups: Vec<Group>,
    results: Option<Vec<BulkInviteResult>>,
    saving: bool,
    _tasks: Vec<Task<()>>,
}

fn draft(this: &mut InvitePage) -> &mut AccessDraft {
    &mut this.draft
}

impl InvitePage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tasks = vec![
            spawn_api(cx, fetch_all_roles, |this: &mut Self, r, _| {
                this.roles = r.unwrap_or_default()
            }),
            spawn_api(
                cx,
                |c| GroupsServiceClient(c).list_groups(),
                |this: &mut Self, r, _| this.groups = r.map(|r| r.groups).unwrap_or_default(),
            ),
        ];
        Self {
            tab: Tab::Single,
            auth: Auth::Invite,
            name: ui::input(window, cx, t("team.inviteUser.fullNamePlaceholder"), ""),
            email: ui::input(window, cx, "jane@example.com", ""),
            username: ui::input(window, cx, t("team.inviteUser.usernamePlaceholder"), ""),
            password: ui::secret_input(window, cx, t("team.inviteUser.passwordPlaceholder")),
            emails: ui::textarea(window, cx, t("team.inviteUser.bulkEmailsHint"), ""),
            draft: AccessDraft::default(),
            group: None,
            errors: FieldErrors::default(),
            roles: vec![],
            groups: vec![],
            results: None,
            saving: false,
            _tasks: tasks,
        }
    }

    fn group_ids(&self) -> Vec<Int64> {
        self.group.map(|g| vec![Int64(g)]).unwrap_or_default()
    }

    fn submit_single(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (name, email) = (ui::value(&self.name, cx), ui::value(&self.email, cx));
        let username = ui::value(&self.username, cx);
        let password = self.password.read(cx).value().to_string();
        let manual = self.auth == Auth::Manual;
        self.errors = validate(&name, &email, manual, &username, &password);
        if !self.errors.is_empty() {
            cx.notify();
            return;
        }
        let body = InviteUserRequest {
            email,
            full_name: name,
            member_type: self.draft.member_type().into(),
            licensed_app_ids: self.draft.licensed_apps(),
            permission_profile_assignments: self.draft.assignments(&[]),
            group_ids: self.group_ids(),
            provisioning_mode: Some(
                if manual {
                    "direct_credentials"
                } else {
                    "invitation"
                }
                .into(),
            ),
            username: manual.then_some(username),
            temporary_password: manual.then_some(password),
            password: None,
        };
        self.saving = true;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| InvitationsServiceClient(c).invite_user(&body),
            |this: &mut Self, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("common.toasts.invitationSent"), cx);
                        navigate("/team", cx);
                    }
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{}: {}",
                            t("common.toasts.failedSendInvitation"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
            },
        ));
    }

    fn submit_bulk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let emails = parse_emails(&ui::area_value(&self.emails, cx));
        if emails.is_empty() {
            return;
        }
        let body = BulkInviteRequest {
            emails,
            member_type: self.draft.member_type().into(),
            licensed_app_ids: self.draft.licensed_apps(),
            permission_profile_assignments: self.draft.assignments(&[]),
            group_ids: self.group_ids(),
        };
        self.saving = true;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            move |c| InvitationsServiceClient(c).bulk_invite(&body),
            |this: &mut Self, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(res) => this.results = Some(res.results),
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{}: {}",
                            t("common.toasts.bulkInviteFailed"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
            },
        ));
    }

    fn render_identity(&self, cx: &mut Context<Self>) -> Div {
        let err = |k: Option<&'static str>| k.map(|k| SharedString::from(t(k)));
        let view = cx.entity().downgrade();
        let mut card = widgets::card(cx)
            .child(widgets::section_title(
                t("team.inviteUser.personalDetails"),
                cx,
            ))
            .child(widgets::field(
                t("team.inviteUser.fullNameLabel"),
                Input::new(&self.name),
                err(self.errors.name),
                cx,
            ))
            .child(widgets::field(
                t("team.inviteUser.emailLabel"),
                Input::new(&self.email),
                err(self.errors.email),
                cx,
            ))
            .child(widgets::section_title(
                t("team.inviteUser.authenticationTitle"),
                cx,
            ))
            .child(ui::choices(
                "auth",
                vec![
                    (Auth::Invite, t("team.inviteUser.sendInvitationEmail")),
                    (Auth::Manual, t("team.inviteUser.setPasswordManually")),
                ],
                &self.auth,
                move |a, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.auth = a;
                        cx.notify();
                    });
                },
                cx,
            ))
            .child(widgets::muted(
                t(if self.auth == Auth::Invite {
                    "team.inviteUser.sendInvitationEmailHint"
                } else {
                    "team.inviteUser.setPasswordManuallyHint"
                }),
                cx,
            ));
        if self.auth == Auth::Manual {
            card = card
                .child(widgets::field(
                    t("team.inviteUser.usernameLabel"),
                    Input::new(&self.username),
                    err(self.errors.username),
                    cx,
                ))
                .child(widgets::field(
                    t("team.inviteUser.temporaryPasswordLabel"),
                    Input::new(&self.password).mask_toggle(),
                    err(self.errors.password),
                    cx,
                ))
                .child(widgets::muted(t("team.inviteUser.temporaryPasswordHint"), cx).text_xs());
        }
        card
    }

    fn render_access(&self, cx: &mut Context<Self>) -> Div {
        let view = cx.entity().downgrade();
        let mut group_options = vec![(None, t("team.inviteUser.noGroup"))];
        group_options.extend(
            self.groups
                .iter()
                .map(|g| (Some(g.id.get()), g.name.clone())),
        );
        let mut card = widgets::card(cx)
            .child(widgets::section_title(t("team.inviteUser.roleTitle"), cx))
            .child(widgets::muted(t("team.inviteUser.roleHint"), cx))
            .child(member_type_picker("inv", &self.draft, false, draft, cx))
            .child(widgets::section_title(
                format!(
                    "{} {}",
                    t("team.inviteUser.groupTitle"),
                    t("team.inviteUser.groupOptional")
                ),
                cx,
            ))
            .child(widgets::muted(t("team.inviteUser.groupHint"), cx))
            .child(ui::choices(
                "inv-group",
                group_options,
                &self.group,
                move |g, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.group = g;
                        cx.notify();
                    });
                },
                cx,
            ));
        if self.draft.admin {
            card = card.child(widgets::muted(
                t("team.inviteUser.adminReceivesFullAccess"),
                cx,
            ));
        } else {
            card = card
                .child(widgets::section_title(
                    t("team.inviteUser.licensesTitle"),
                    cx,
                ))
                .child(widgets::muted(
                    t("team.inviteUser.permissionProfilesDescription"),
                    cx,
                ))
                .child(access_editor(
                    "inv",
                    &self.draft,
                    &self.roles,
                    false,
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
        card
    }

    fn render_results(&self, results: &[BulkInviteResult], cx: &App) -> Div {
        widgets::card(cx).children(results.iter().map(|r| {
            let tone = match r.status.as_str() {
                "invited" => Tone::Success,
                "existing" => Tone::Warning,
                _ => Tone::Danger,
            };
            h_flex()
                .flex_row_dir(cx)
                .w_full()
                .gap_3()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .truncate()
                        .text_start(cx)
                        .child(r.email.clone()),
                )
                .child(widgets::status_tag(r.status.clone(), tone))
                .child(div().flex_1().child(widgets::muted(r.message.clone(), cx)))
        }))
    }
}

impl Render for InvitePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let tabs = ui::choices(
            "invite-tab",
            vec![
                (Tab::Single, t("team.inviteUser.singleTab")),
                (Tab::Bulk, t("team.inviteUser.bulkTab")),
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
        let body = match self.tab {
            Tab::Single => {
                let submit_label = if self.auth == Auth::Invite {
                    t("team.inviteUser.sendInvitation")
                } else {
                    t("team.inviteUser.createMember")
                };
                ui::column(cx)
                    .child(self.render_identity(cx))
                    .child(self.render_access(cx))
                    .child(
                        h_flex().flex_row_dir(cx).child(
                            Button::new("invite-submit")
                                .primary()
                                .icon(Icon::new(IconName::Send))
                                .label(submit_label)
                                .loading(self.saving)
                                .disabled(self.saving)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.submit_single(window, cx)
                                })),
                        ),
                    )
            }
            Tab::Bulk => {
                let count = parse_emails(&ui::area_value(&self.emails, cx)).len();
                let mut col = ui::column(cx)
                    .child(
                        widgets::card(cx)
                            .child(widgets::section_title(
                                t("team.inviteUser.bulkEmailsTitle"),
                                cx,
                            ))
                            .child(Textarea::new(&self.emails))
                            .child(
                                widgets::muted(t("team.inviteUser.appliedToAllInvited"), cx)
                                    .text_xs(),
                            ),
                    )
                    .child(self.render_access(cx))
                    .child(
                        h_flex().flex_row_dir(cx).child(
                            Button::new("bulk-submit")
                                .primary()
                                .icon(Icon::new(IconName::Send))
                                .label(if self.saving {
                                    t("team.inviteUser.bulkSending")
                                } else {
                                    t_count("team.inviteUser.bulkSend", count as i64, &[])
                                })
                                .loading(self.saving)
                                .disabled(self.saving || count == 0)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.submit_bulk(window, cx)),
                                ),
                        ),
                    );
                if let Some(results) = &self.results {
                    col = col.child(self.render_results(results, cx));
                }
                col
            }
        };
        widgets::page(
            "team-invite",
            v_flex()
                .gap_2()
                .child(h_flex().flex_row_dir(cx).child(ui::back_button(
                    "invite-back",
                    t("team.memberDetail.backToTeam"),
                    "/team",
                )))
                .child(widgets::page_header(
                    t("common.nav.addMember"),
                    Some(t("team.inviteUser.subtitle").into()),
                    vec![],
                    cx,
                )),
            v_flex().gap_4().child(tabs).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_emails, valid_email, validate};

    #[test]
    fn identity_validation_matches_the_web() {
        let ok = validate("Jane", "jane@example.com", false, "", "");
        assert!(ok.is_empty());
        let e = validate(" ", "jane@", true, "", "short");
        assert_eq!(e.name, Some("team.inviteUser.nameRequired"));
        assert_eq!(e.email, Some("team.inviteUser.emailInvalid"));
        assert_eq!(e.username, Some("team.inviteUser.usernameRequired"));
        assert_eq!(e.password, Some("team.inviteUser.passwordTooShort"));
        assert_eq!(
            validate("J", "", false, "", "").email,
            Some("team.inviteUser.emailRequired")
        );
        assert!(!valid_email("a b@c.d"));
        assert!(valid_email("a@b.co"));
    }

    #[test]
    fn bulk_emails_skip_blank_and_invalid_lines() {
        assert_eq!(
            parse_emails(" a@x.io \n\nnot-an-email\nb@y.io\n"),
            vec!["a@x.io", "b@y.io"]
        );
    }
}
