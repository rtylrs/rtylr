//! `/hr/staff` (directory), `/hr/staff/:id` (profile) and
//! `/hr/staff/reporting-lines` (web `features/staff`).

use crate::api::people::{self as api, ProfileExtras, StaffDirectory};
use crate::config::gated;
use crate::ui::{self, Choice, ChoiceState};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
};
use rtylr_api::contracts::hr::staff::v1::Staff;
use rtylr_ui::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Employment {
    FullTime,
    PartTime,
    Contractor,
}

impl Employment {
    pub const ALL: [Employment; 3] = [
        Employment::FullTime,
        Employment::PartTime,
        Employment::Contractor,
    ];

    /// The web maps unknown values to full-time; freelancers count as contractors.
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_lowercase().replace(['-', ' '], "_").as_str() {
            "part_time" => Employment::PartTime,
            "contractor" | "freelancer" => Employment::Contractor,
            _ => Employment::FullTime,
        }
    }

    pub fn label(self) -> String {
        t(match self {
            Employment::FullTime => "hrEmployees.contractTypes.full_time",
            Employment::PartTime => "hrEmployees.contractTypes.part_time",
            Employment::Contractor => "hrEmployees.contractTypes.contractor",
        })
    }
}

/// Active unless the record says inactive or terminated.
pub fn is_active(status: &str) -> bool {
    !matches!(
        status.trim().to_lowercase().as_str(),
        "inactive" | "terminated"
    )
}

pub fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().next())
        .flat_map(char::to_uppercase)
        .take(2)
        .collect()
}

/// Tab (`None` = all) and name/role search, as on the web.
pub fn filter_staff<'a>(
    staff: &'a [Staff],
    tab: Option<Employment>,
    query: &str,
) -> Vec<&'a Staff> {
    let q = query.trim().to_lowercase();
    staff
        .iter()
        .filter(|s| tab.is_none_or(|t| Employment::parse(&s.employment_type) == t))
        .filter(|s| {
            q.is_empty()
                || api::staff_name(s).to_lowercase().contains(&q)
                || s.role.to_lowercase().contains(&q)
        })
        .collect()
}

/// A 403 or the directory-disabled errors mean "restricted", not "broken".
fn directory_restricted(e: &ApiError) -> bool {
    match e {
        ApiError::Forbidden(_) => true,
        ApiError::Http {
            message: Some(m), ..
        } => {
            let m = m.to_lowercase();
            [
                "directory_disabled",
                "directory_permission_missing",
                "permission denied",
                "company directory is turned off",
            ]
            .iter()
            .any(|p| m.contains(p))
        }
        _ => false,
    }
}

fn active_tag(status: &str) -> AnyElement {
    if is_active(status) {
        widgets::status_tag(t("hrEmployees.statuses.active"), Tone::Success).into_any_element()
    } else {
        widgets::status_tag(t("hrEmployees.statuses.inactive"), Tone::Danger).into_any_element()
    }
}

fn avatar(name: &str, size: f32, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(cx.theme().accent)
        .text_color(cx.theme().accent_foreground)
        .font_semibold()
        .child(initials(name))
}

// ---- Directory -----------------------------------------------------------------------

pub fn staff(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| StaffPage::new(window, cx)).into()
    })
}

struct StaffPage {
    data: Loadable<StaffDirectory>,
    tab: usize,
    query: String,
    search: Entity<InputState>,
    _task: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl StaffPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = ui::input(window, cx, t("hrStaff.searchPlaceholder"));
        let subs = vec![ui::on_input(&search, window, cx, |this, q, _, cx| {
            this.query = q;
            cx.notify();
        })];
        let mut this = Self {
            data: Loadable::Idle,
            tab: 0,
            query: String::new(),
            search,
            _task: None,
            _subs: subs,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(cx, api::staff_directory, |this, r, _| {
            this.data = r.into()
        }));
    }

    fn tab_filter(&self) -> Option<Employment> {
        self.tab
            .checked_sub(1)
            .and_then(|i| Employment::ALL.get(i).copied())
    }

    fn card(s: &Staff, department: String, cx: &App) -> AnyElement {
        let name = api::staff_name(s);
        let id = s.id.get();
        widgets::card(cx)
            .id(SharedString::from(format!("staff-{id}")))
            .w(px(280.))
            .cursor_pointer()
            .hover(|d| d.border_color(cx.theme().ring))
            .on_click(move |_, _, cx| navigate(format!("/hr/staff/{id}"), cx))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_3()
                    .items_start()
                    .child(avatar(&name, 40., cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_semibold().truncate().text_start(cx).child(name))
                            .child(widgets::muted(ui::or_dash(&s.role), cx)),
                    )
                    .child(active_tag(&s.status)),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .child(
                        gpui_kit::component::Icon::new(IconName::Mail)
                            .size_3()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(widgets::muted(ui::or_dash(&s.email), cx).truncate()),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .justify_between()
                    .child(widgets::muted(
                        format!("{} {}", t("hrStaff.deptPrefix"), ui::or_dash(&department)),
                        cx,
                    ))
                    .child(widgets::status_tag(
                        Employment::parse(&s.employment_type).label(),
                        Tone::Neutral,
                    )),
            )
            .into_any_element()
    }
}

impl Render for StaffPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_manage = can(cx, "hr:employees:manage");
        let invite =
            ui::primary_button("invite-staff", t("hrStaff.inviteStaff"), IconName::UserPlus)
                .on_click(|_, _, cx| navigate("/hr/employees/new", cx));
        let subtitle = self
            .data
            .ready()
            .map(|d| t_count("hrStaff.memberCount", d.staff.len() as i64, &[]).into());
        let body = match &self.data {
            Loadable::Failed(e) if directory_restricted(e) => widgets::empty_state(
                IconName::Lock,
                t("hrStaff.restricted.title"),
                Some(t("hrStaff.restricted.description").into()),
                None,
                cx,
            )
            .into_any_element(),
            Loadable::Ready(d) => {
                let mut labels: Vec<SharedString> = vec![t("desktopHr.people.all").into()];
                labels.extend(
                    Employment::ALL
                        .iter()
                        .map(|e| SharedString::from(e.label())),
                );
                let tabs = ui::tabs("staff-tab", labels, self.tab, cx, |this, ix, _, cx| {
                    this.tab = ix;
                    cx.notify();
                });
                let rows = filter_staff(&d.staff, self.tab_filter(), &self.query);
                let filtered = self.tab != 0 || !self.query.is_empty();
                let list =
                    if rows.is_empty() {
                        let action = if filtered {
                            Some(
                                Button::new("clear")
                                    .outline()
                                    .small()
                                    .label(t("hrCommon.clearFilters"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.tab = 0;
                                        this.query.clear();
                                        ui::set_text(&this.search, "", window, cx);
                                        cx.notify();
                                    }))
                                    .into_any_element(),
                            )
                        } else if can_manage {
                            Some(
                                Button::new("empty-invite")
                                    .outline()
                                    .small()
                                    .label(t("hrStaff.inviteStaff"))
                                    .on_click(|_, _, cx| navigate("/hr/employees/new", cx))
                                    .into_any_element(),
                            )
                        } else {
                            None
                        };
                        widgets::empty_state(
                            IconName::Users,
                            t("hrStaff.emptyState.title"),
                            Some(t("hrStaff.emptyState.description").into()),
                            action,
                            cx,
                        )
                        .into_any_element()
                    } else {
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .gap_3()
                            .children(rows.iter().map(|s| {
                                Self::card(s, d.department_name(s.department_id.get()), cx)
                            }))
                            .into_any_element()
                    };
                v_flex()
                    .gap_4()
                    .child(widgets::toolbar(
                        vec![
                            tabs,
                            div()
                                .w(px(280.))
                                .child(Input::new(&self.search).cleanable(true))
                                .into_any_element(),
                        ],
                        cx,
                    ))
                    .child(list)
                    .into_any_element()
            }
            other => {
                let retry = cx.listener(|this, _, _, cx| this.load(cx));
                widgets::loadable(other, retry, |_| div().into_any_element(), cx)
            }
        };
        widgets::page(
            "hr-staff",
            widgets::page_header(
                t("hrStaff.directory"),
                subtitle,
                if can_manage {
                    vec![invite.into_any_element()]
                } else {
                    vec![]
                },
                cx,
            ),
            body,
        )
    }
}

// ---- Profile -------------------------------------------------------------------------

pub fn staff_profile(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |m, _, cx| {
        let id = m.id("id");
        cx.new(|cx| StaffProfile::new(id, cx)).into()
    })
}

struct StaffProfile {
    id: Option<i64>,
    data: Loadable<(Staff, String)>,
    extras: Option<ProfileExtras>,
    _task: Option<Task<()>>,
    _extras: Option<Task<()>>,
}

impl StaffProfile {
    fn new(id: Option<i64>, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            id,
            data: Loadable::Idle,
            extras: None,
            _task: None,
            _extras: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id else {
            self.data = Loadable::Failed(ApiError::NotFound(None));
            return;
        };
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(
            cx,
            move |c| {
                let staff = api::get_staff(c, id)?;
                let dept = api::list_departments(c)?
                    .into_iter()
                    .find(|d| d.id == staff.department_id)
                    .map(|d| d.name)
                    .unwrap_or_default();
                Ok((staff, dept))
            },
            |this, r, cx| {
                if let Ok((s, _)) = &r {
                    this.load_extras(s.id.get(), s.email.clone(), cx);
                }
                this.data = r.into();
            },
        ));
    }

    fn load_extras(&mut self, id: i64, email: String, cx: &mut Context<Self>) {
        let with_leave = can(cx, "hr:time_off:approve") && can(cx, "hr:employees:view");
        self._extras = Some(spawn_api(
            cx,
            move |c| Ok(api::profile_extras(c, id, &email, with_leave)),
            |this, r: Result<ProfileExtras, ApiError>, _| this.extras = r.ok(),
        ));
    }

    fn section<T>(
        &self,
        title: String,
        result: Option<&Result<Vec<T>, ApiError>>,
        empty: (IconName, &str, &str, &'static str),
        row: impl Fn(&T, &App) -> AnyElement,
        cx: &App,
    ) -> AnyElement {
        let body = match result {
            None => widgets::loading_state(cx).into_any_element(),
            Some(Err(e)) => widgets::inline_error(error_message(e), cx).into_any_element(),
            Some(Ok(items)) if items.is_empty() => {
                let (icon, title, action, path) = empty;
                widgets::empty_state(
                    icon,
                    t(title),
                    None,
                    Some(
                        Button::new(SharedString::from(format!("go-{path}")))
                            .outline()
                            .small()
                            .label(t(action))
                            .on_click(move |_, _, cx| navigate(path, cx))
                            .into_any_element(),
                    ),
                    cx,
                )
                .into_any_element()
            }
            Some(Ok(items)) => v_flex()
                .gap_2()
                .children(items.iter().map(|i| row(i, cx)))
                .into_any_element(),
        };
        widgets::card(cx)
            .child(widgets::section_title(title, cx))
            .child(body)
            .into_any_element()
    }
}

fn line(icon: IconName, text: String, cx: &App) -> AnyElement {
    h_flex()
        .flex_row_dir(cx)
        .gap_2()
        .items_center()
        .child(
            gpui_kit::component::Icon::new(icon)
                .size_4()
                .text_color(cx.theme().muted_foreground),
        )
        .child(div().text_sm().text_start(cx).child(text))
        .into_any_element()
}

impl Render for StaffProfile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let back = ui::back_button("/hr/staff");
        let Some((s, dept)) = self.data.ready().cloned() else {
            let body = match &self.data {
                Loadable::Failed(ApiError::NotFound(_)) => widgets::empty_state(
                    IconName::Briefcase,
                    t("hrStaff.profile.notFoundTitle"),
                    Some(t("hrStaff.profile.notFoundDescription").into()),
                    Some(
                        Button::new("back-staff")
                            .outline()
                            .small()
                            .label(t("hrStaff.profile.backToStaff"))
                            .on_click(|_, _, cx| navigate("/hr/staff", cx))
                            .into_any_element(),
                    ),
                    cx,
                )
                .into_any_element(),
                other => {
                    let retry = cx.listener(|this, _, _, cx| this.load(cx));
                    widgets::loadable(other, retry, |_| div().into_any_element(), cx)
                }
            };
            return widgets::page(
                "hr-staff-profile",
                v_flex()
                    .items_start()
                    .child(back)
                    .child(widgets::page_header(
                        t("hrCommon.pageTitles.employeeProfile"),
                        None,
                        vec![],
                        cx,
                    )),
                body,
            );
        };
        let name = api::staff_name(&s);
        let hero = widgets::card(cx).child(
            h_flex()
                .flex_row_dir(cx)
                .gap_4()
                .items_center()
                .child(avatar(&name, 72., cx).text_xl())
                .child(
                    v_flex()
                        .gap_1()
                        .child(div().text_xl().font_semibold().text_start(cx).child(name))
                        .child(widgets::muted(
                            format!("{} • {}", ui::or_dash(&s.role), ui::or_dash(&dept)),
                            cx,
                        ))
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_2()
                                .child(widgets::status_tag(
                                    Employment::parse(&s.employment_type).label(),
                                    Tone::Info,
                                ))
                                .child(active_tag(&s.status)),
                        ),
                ),
        );
        let contact = widgets::card(cx)
            .flex_1()
            .min_w(px(280.))
            .child(widgets::section_title(t("hrStaff.profile.contact"), cx))
            .child(line(IconName::Mail, ui::or_dash(&s.email), cx))
            .when(!s.phone.is_empty(), |d| {
                d.child(line(IconName::Phone, s.phone.clone(), cx))
            })
            .when(!s.address.is_empty(), |d| {
                d.child(line(IconName::MapPin, s.address.clone(), cx))
            });
        let employment = widgets::card(cx)
            .flex_1()
            .min_w(px(280.))
            .child(widgets::section_title(t("hrStaff.profile.employment"), cx))
            .when(
                !s.start_date.is_empty() && !s.start_date.starts_with("0001"),
                |d| {
                    d.child(line(
                        IconName::Calendar,
                        t_args(
                            "hrStaff.profile.hiredOn",
                            &[("date", &format::date(&s.start_date))],
                        ),
                        cx,
                    ))
                },
            );
        let emergency = widgets::card(cx)
            .flex_1()
            .min_w(px(280.))
            .child(widgets::section_title(
                t("hrStaff.profile.emergencyHeading"),
                cx,
            ))
            .child(
                if s.emergency_contact_name.is_empty() && s.emergency_contact_phone.is_empty() {
                    widgets::muted(t("hrStaff.profile.emergencyNotProvided"), cx).into_any_element()
                } else {
                    v_flex()
                        .when(!s.emergency_contact_name.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_start(cx)
                                    .child(s.emergency_contact_name.clone()),
                            )
                        })
                        .when(!s.emergency_contact_phone.is_empty(), |d| {
                            d.child(widgets::muted(s.emergency_contact_phone.clone(), cx))
                        })
                        .into_any_element()
                },
            );
        let about = widgets::card(cx)
            .flex_1()
            .min_w(px(280.))
            .child(widgets::section_title(
                t("hrStaff.profile.aboutHeading"),
                cx,
            ))
            .child(widgets::muted(
                if s.bio.is_empty() {
                    t("hrStaff.profile.noBio")
                } else {
                    s.bio.clone()
                },
                cx,
            ));
        let ex = self.extras.as_ref();
        let leave = ex.and_then(|e| e.leave.as_ref()).map(|r| {
            self.section(
                t("hrStaff.profile.leaveBalances"),
                Some(r),
                (
                    IconName::TreePalm,
                    "hrLeave.balances.emptyTitle",
                    "hrCommon.refresh",
                    "/hr/leave",
                ),
                |b, cx| {
                    let detail = format!(
                        "{} {} · {} {} · {} {}",
                        t("hrLeave.balances.entitled"),
                        format::number(b.entitled, 1),
                        t("hrLeave.balances.used"),
                        format::number(b.used, 1),
                        t("hrLeave.balances.pending"),
                        format::number(b.pending, 1),
                    );
                    widgets::key_value(
                        b.leave_type.clone(),
                        format!(
                            "{} {} ({detail})",
                            format::number(b.remaining, 1),
                            t("hrLeave.balances.daysLeft")
                        ),
                        cx,
                    )
                    .into_any_element()
                },
                cx,
            )
        });
        let docs = self.section(
            t("hrStaff.profile.documents"),
            ex.map(|e| &e.documents),
            (
                IconName::FileText,
                "hrStaff.profile.noDocuments",
                "hrStaff.profile.goToDocuments",
                "/hr/documents",
            ),
            |d, cx| {
                line(
                    IconName::FileText,
                    format!(
                        "{} • {}",
                        ui::or_dash(&d.name),
                        ui::status_label("hrDocuments.vault.types", &d.document_type)
                    ),
                    cx,
                )
            },
            cx,
        );
        let training = self.section(
            t("hrStaff.profile.training"),
            ex.map(|e| &e.training),
            (
                IconName::GraduationCap,
                "hrStaff.profile.noCourses",
                "hrStaff.profile.goToTraining",
                "/hr/training",
            ),
            |p, cx| {
                widgets::key_value(ui::or_dash(&p.name), format::percent(p.progress, 0), cx)
                    .into_any_element()
            },
            cx,
        );
        let benefits = self.section(
            t("hrStaff.profile.benefits"),
            ex.map(|e| &e.benefits),
            (
                IconName::Shield,
                "hrStaff.profile.noBenefits",
                "hrStaff.profile.goToBenefits",
                "/hr/benefits",
            ),
            |b, cx| line(IconName::Shield, ui::or_dash(&b.name), cx),
            cx,
        );
        widgets::page(
            "hr-staff-profile",
            v_flex().items_start().child(back),
            v_flex()
                .gap_4()
                .child(hero)
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .gap_4()
                        .child(contact)
                        .child(employment),
                )
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .gap_4()
                        .child(emergency)
                        .child(about),
                )
                .children(leave)
                .child(docs)
                .child(training)
                .child(benefits),
        )
    }
}

// ---- Reporting lines -------------------------------------------------------------------

pub fn reporting_lines(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| ReportingLines::new(window, cx)).into()
    })
}

/// Manager options for one person: nobody reports to themselves.
pub fn manager_choices(staff: &[Staff], person: i64) -> Vec<(i64, String)> {
    let mut out = vec![(0, t("hrStaff.reportingLines.none"))];
    out.extend(
        staff
            .iter()
            .filter(|s| s.id.get() != person)
            .map(|s| (s.id.get(), api::staff_name(s))),
    );
    out
}

struct Editing {
    id: i64,
    record: Loadable<Staff>,
    select: Entity<ChoiceState>,
    _sub: Subscription,
}

struct ReportingLines {
    data: Loadable<Vec<Staff>>,
    editing: Option<Editing>,
    saving: bool,
    _task: Option<Task<()>>,
    _edit_task: Option<Task<()>>,
}

impl ReportingLines {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            data: Loadable::Idle,
            editing: None,
            saving: false,
            _task: None,
            _edit_task: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(
            cx,
            |c| api::list_staff(c, None),
            |this, r, _| this.data = r.into(),
        ));
    }

    fn name_for(&self, id: i64) -> String {
        self.data
            .ready()
            .and_then(|s| s.iter().find(|s| s.id.get() == id))
            .map(api::staff_name)
            .unwrap_or_else(|| t("hrStaff.reportingLines.none"))
    }

    fn start_edit(&mut self, person: &Staff, window: &mut Window, cx: &mut Context<Self>) {
        let staff = self.data.ready().cloned().unwrap_or_default();
        let id = person.id.get();
        let choices = manager_choices(&staff, id)
            .into_iter()
            .map(|(v, l)| Choice::new(v.to_string(), l))
            .collect();
        let current = person.manager_staff_id.get().to_string();
        let select = ui::select(choices, Some(&current), window, cx);
        let sub = ui::on_select(&select, window, cx, |this, v, window, cx| {
            let manager = v.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            this.save(manager, window, cx);
        });
        self.editing = Some(Editing {
            id,
            record: Loadable::Loading,
            select,
            _sub: sub,
        });
        // The update replaces the whole record, so fetch it in full first.
        self._edit_task = Some(spawn_api(
            cx,
            move |c| api::get_staff(c, id),
            move |this, r, _| {
                if let Some(e) = this.editing.as_mut().filter(|e| e.id == id) {
                    e.record = r.into();
                }
            },
        ));
        cx.notify();
    }

    fn save(&mut self, manager: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(record) = self
            .editing
            .as_ref()
            .and_then(|e| e.record.ready().cloned())
        else {
            return;
        };
        if self.saving {
            return;
        }
        self.saving = true;
        self._edit_task = Some(spawn_api_in(
            window,
            cx,
            move |c| api::set_staff_manager(c, &record, manager),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(()) => {
                        notify::success(window, t("hrStaff.reportingLines.saved"), cx);
                        this.editing = None;
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }
}

impl Render for ReportingLines {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let retry = cx.listener(|this, _, _, cx| this.load(cx));
        let body = match &self.data {
            Loadable::Ready(staff) if staff.is_empty() => {
                widgets::muted(t("hrStaff.reportingLines.empty"), cx).into_any_element()
            }
            Loadable::Ready(staff) => v_flex()
                .gap_2()
                .children(staff.iter().map(|person| {
                    let id = person.id.get();
                    let name = api::staff_name(person);
                    let editing = self.editing.as_ref().filter(|e| e.id == id);
                    let control = match editing {
                        Some(e) => match &e.record {
                            Loadable::Failed(err) => {
                                widgets::inline_error(error_message(err), cx).into_any_element()
                            }
                            Loadable::Ready(_) => div()
                                .w(px(240.))
                                .child(
                                    ui::select_el(&e.select, t("hrStaff.reportingLines.none"))
                                        .accessibility_label(t_args(
                                            "hrStaff.reportingLines.selectLabel",
                                            &[("name", &name)],
                                        ))
                                        .disabled(self.saving),
                                )
                                .into_any_element(),
                            _ => widgets::muted(t("hrCommon.loading"), cx).into_any_element(),
                        },
                        None => {
                            let p = person.clone();
                            Button::new(SharedString::from(format!("change-{id}")))
                                .ghost()
                                .small()
                                .label(t("hrStaff.reportingLines.change"))
                                .accessibility_label(t_args(
                                    "hrStaff.reportingLines.changeLabel",
                                    &[("name", &name)],
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.start_edit(&p, window, cx)
                                }))
                                .into_any_element()
                        }
                    };
                    h_flex()
                        .flex_row_dir(cx)
                        .justify_between()
                        .items_center()
                        .gap_3()
                        .p_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            v_flex()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_medium()
                                        .text_start(cx)
                                        .child(name.clone()),
                                )
                                .child(widgets::muted(
                                    t_args(
                                        "hrStaff.reportingLines.reportsTo",
                                        &[("name", &self.name_for(person.manager_staff_id.get()))],
                                    ),
                                    cx,
                                )),
                        )
                        .child(control)
                }))
                .into_any_element(),
            other => widgets::loadable(other, retry, |_| div().into_any_element(), cx),
        };
        widgets::page(
            "hr-reporting-lines",
            widgets::page_header(
                t("hrStaff.reportingLines.title"),
                Some(t("hrStaff.reportingLines.flowNotice").into()),
                vec![],
                cx,
            ),
            widgets::readable(720., cx).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{filter_staff, initials, is_active, Employment};
    use rtylr_api::contracts::hr::staff::v1::Staff;

    fn s(id: i64, first: &str, role: &str, kind: &str) -> Staff {
        Staff {
            id: id.into(),
            first_name: first.into(),
            role: role.into(),
            employment_type: kind.into(),
            ..Default::default()
        }
    }

    #[test]
    fn employment_types_normalize_like_the_web() {
        assert_eq!(Employment::parse("part_time"), Employment::PartTime);
        assert_eq!(Employment::parse("Part-time"), Employment::PartTime);
        assert_eq!(Employment::parse("freelancer"), Employment::Contractor);
        assert_eq!(Employment::parse(""), Employment::FullTime);
        assert!(is_active("probation"));
        assert!(!is_active("Terminated"));
        assert_eq!(initials("lina haddad x"), "LH");
    }

    #[test]
    fn staff_filters_by_tab_and_name_or_role() {
        let staff = vec![
            s(1, "Lina", "Chef", "full_time"),
            s(2, "Omar", "Barista", "part_time"),
        ];
        assert_eq!(filter_staff(&staff, None, "").len(), 2);
        assert_eq!(
            filter_staff(&staff, Some(Employment::PartTime), "").len(),
            1
        );
        assert_eq!(filter_staff(&staff, None, "chef")[0].id.get(), 1);
        assert!(filter_staff(&staff, Some(Employment::Contractor), "").is_empty());
    }

    #[test]
    fn manager_choices_exclude_self() {
        let staff = vec![s(1, "Lina", "", ""), s(2, "Omar", "", "")];
        let choices = super::manager_choices(&staff, 1);
        assert_eq!(choices.iter().map(|c| c.0).collect::<Vec<_>>(), vec![0, 2]);
    }
}
