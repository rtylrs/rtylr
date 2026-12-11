//! `/hr`: headline stats, the role-aware widget grid, quick actions, today at
//! a glance, HR metrics, anniversaries, recent hires and alerts.

use crate::api::overview::{self as api, num, Dashboard as Data, LeaveLine, StaffLite, Widget};
use crate::config;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    progress::Progress,
    Icon,
};
use jiff::civil::Date;
use rtylr_ui::prelude::*;
use serde_json::Value;

const DEFAULT_WIDGETS: [(&str, i64, i64, i64); 8] = [
    ("headcount", 0, 0, 4),
    ("team_attendance", 4, 0, 4),
    ("hours_this_week", 8, 0, 4),
    ("pending_approvals", 0, 1, 4),
    ("leave_balance", 4, 1, 4),
    ("upcoming_shifts", 8, 1, 4),
    ("payroll_cost", 0, 2, 6),
    ("setup_completion", 6, 2, 6),
];

/// The stored layout, or the default one; payroll cost never reaches a role
/// that cannot see compensation, whatever the layout says.
pub(crate) fn visible_widgets(stored: &[Widget], show_compensation: bool) -> Vec<Widget> {
    let mut w: Vec<Widget> = if stored.is_empty() {
        DEFAULT_WIDGETS
            .iter()
            .enumerate()
            .map(|(i, (kind, x, y, width))| Widget {
                id: i as i64 + 1,
                widget_type: kind.to_string(),
                position_x: *x,
                position_y: *y,
                width: *width,
            })
            .collect()
    } else {
        stored.to_vec()
    };
    w.retain(|w| show_compensation || w.widget_type != "payroll_cost");
    w.sort_by_key(|w| (w.position_y, w.position_x));
    w
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Headcount {
    pub total: i64,
    pub full_time: i64,
    pub part_time: i64,
    pub contractors: i64,
    pub trend: i64,
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase().replace(['-', ' '], "_")
}

/// Server data first; otherwise counted from active staff, as on the web.
pub(crate) fn headcount(
    server: Option<&Value>,
    staff: &[StaffLite],
    total_staff: i64,
) -> Option<Headcount> {
    if let Some(v) = server {
        return Some(Headcount {
            total: num(v, "total", "total") as i64,
            full_time: num(v, "full_time", "fullTime") as i64,
            part_time: num(v, "part_time", "partTime") as i64,
            contractors: num(v, "contractors", "contractors") as i64,
            trend: num(v, "trend", "trend") as i64,
        });
    }
    let active: Vec<&StaffLite> = staff
        .iter()
        .filter(|s| norm(&s.status) == "active")
        .collect();
    let total = if active.is_empty() {
        total_staff
    } else {
        active.len() as i64
    };
    if total == 0 {
        return None;
    }
    let count = |kind: &str| {
        active
            .iter()
            .filter(|s| norm(&s.employment_type) == kind)
            .count() as i64
    };
    Some(Headcount {
        total,
        full_time: count("full_time"),
        part_time: count("part_time"),
        contractors: count("contractor"),
        trend: 0,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Anniversary {
    pub id: i64,
    pub name: String,
    pub years: i32,
    pub days_away: i64,
}

/// Work anniversaries in the next `window` days for staff still employed.
pub(crate) fn anniversaries(staff: &[StaffLite], today: Date, window: i64) -> Vec<Anniversary> {
    let mut out = Vec::new();
    for s in staff {
        if ["terminated", "inactive", "resigned", "offboarded"]
            .contains(&s.status.to_lowercase().as_str())
        {
            continue;
        }
        let Some(start) = crate::logic::parse_date(&s.start_date) else {
            continue;
        };
        let on = |year: i16| Date::new(year, start.month(), start.day()).ok();
        let Some(mut next) = on(today.year()) else {
            continue;
        };
        if next < today {
            match on(today.year() + 1) {
                Some(d) => next = d,
                None => continue,
            }
        }
        let years = (next.year() - start.year()) as i32;
        if years < 1 {
            continue;
        }
        let days_away = (next - today).get_days() as i64;
        if days_away > window {
            continue;
        }
        out.push(Anniversary {
            id: s.id,
            name: s.name.clone(),
            years,
            days_away,
        });
    }
    out
}

pub(crate) fn percent_of(part: f64, whole: f64) -> f64 {
    if whole > 0.0 && part.is_finite() {
        (part / whole * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    }
}

pub struct Dashboard {
    data: Loadable<Data>,
    staff: Loadable<Vec<StaffLite>>,
    leave: Loadable<Vec<LeaveLine>>,
    expiring: Loadable<usize>,
    overtime: Loadable<usize>,
    _tasks: Vec<Task<()>>,
}

impl Dashboard {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            data: Loadable::Idle,
            staff: Loadable::Idle,
            leave: Loadable::Idle,
            expiring: Loadable::Idle,
            overtime: Loadable::Idle,
            _tasks: vec![],
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self.staff = Loadable::Loading;
        self.leave = Loadable::Loading;
        let year = format::today().year() as i32;
        let mut tasks = vec![
            spawn_api(cx, api::dashboard, |this, r, _| this.data = r.into()),
            spawn_api(cx, api::staff, |this, r, _| this.staff = r.into()),
            spawn_api(
                cx,
                move |c| api::my_leave_balances(c, year),
                |this, r, _| this.leave = r.into(),
            ),
        ];
        if can(cx, "hr:employees:view") {
            self.expiring = Loadable::Loading;
            tasks.push(spawn_api(
                cx,
                |c| api::expiring_documents(c, 30),
                |this, r, _| this.expiring = r.into(),
            ));
        }
        if can(cx, "hr:schedules:manage") {
            self.overtime = Loadable::Loading;
            tasks.push(spawn_api(cx, api::overtime_alerts, |this, r, _| {
                this.overtime = r.into()
            }));
        }
        self._tasks = tasks;
        cx.notify();
    }

    fn widget_card(title: String, icon: IconName, cx: &App) -> Div {
        widgets::card(cx).h_full().child(
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .child(
                    Icon::new(icon)
                        .size_4()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(div().text_sm().font_semibold().text_start(cx).child(title)),
        )
    }

    fn empty_line(text: String, cx: &App) -> AnyElement {
        widgets::muted(text, cx).py_2().into_any_element()
    }

    fn stat_row(label: String, value: String, cx: &App) -> AnyElement {
        widgets::key_value(label, value, cx).into_any_element()
    }

    fn render_widget(&self, w: &Widget, d: &Data, cx: &mut Context<Self>) -> Option<AnyElement> {
        let data = d.data.get(&w.widget_type);
        let none = || t("hrDashboard.widgets.noData");
        let el = match w.widget_type.as_str() {
            "headcount" => {
                let staff = self.staff.ready().map(Vec::as_slice).unwrap_or(&[]);
                let card =
                    Self::widget_card(t("hrDashboard.widgets.headcount"), IconName::Users, cx);
                match headcount(data, staff, d.stats.total_staff) {
                    None => card.child(Self::empty_line(none(), cx)),
                    Some(h) => card
                        .child(
                            div()
                                .text_2xl()
                                .font_semibold()
                                .text_start(cx)
                                .child(h.total.to_string()),
                        )
                        .when(h.trend != 0, |c| {
                            let sign = if h.trend > 0 { "+" } else { "" };
                            c.child(widgets::muted(
                                format!("{sign}{} {}", h.trend, t("hrDashboard.widgets.thisMonth")),
                                cx,
                            ))
                        })
                        .child(Self::stat_row(
                            t("hrDashboard.widgets.fullTime"),
                            h.full_time.to_string(),
                            cx,
                        ))
                        .child(Self::stat_row(
                            t("hrDashboard.widgets.partTime"),
                            h.part_time.to_string(),
                            cx,
                        ))
                        .child(Self::stat_row(
                            t("hrDashboard.widgets.contractors"),
                            h.contractors.to_string(),
                            cx,
                        )),
                }
            }
            "team_attendance" => {
                let card = Self::widget_card(
                    t("hrDashboard.widgets.teamAttendance"),
                    IconName::CalendarCheck,
                    cx,
                );
                match data {
                    None => card.child(Self::empty_line(none(), cx)),
                    Some(v) => {
                        let (present, absent, late) = (
                            num(v, "present", "present"),
                            num(v, "absent", "absent"),
                            num(v, "late", "late"),
                        );
                        let total = num(v, "total", "total").max(present + absent + late);
                        card.child(Self::stat_row(
                            t("hrDashboard.widgets.present"),
                            (present as i64).to_string(),
                            cx,
                        ))
                        .child(Self::stat_row(
                            t("hrDashboard.widgets.late"),
                            (late as i64).to_string(),
                            cx,
                        ))
                        .child(Self::stat_row(
                            t("hrDashboard.widgets.absent"),
                            (absent as i64).to_string(),
                            cx,
                        ))
                        .child(
                            Progress::new("attendance-progress")
                                .value(percent_of(present, total) as f32),
                        )
                    }
                }
            }
            "hours_this_week" => {
                let card =
                    Self::widget_card(t("hrDashboard.widgets.hoursThisWeek"), IconName::Timer, cx);
                match data {
                    None => card.child(Self::empty_line(none(), cx)),
                    Some(v) => {
                        let (logged, target) = (
                            num(v, "hours_logged", "hoursLogged"),
                            num(v, "target", "target"),
                        );
                        card.child(
                            div()
                                .text_2xl()
                                .font_semibold()
                                .text_start(cx)
                                .child(format::number(logged, 1)),
                        )
                        .child(widgets::muted(
                            format!(
                                "/ {} {}",
                                format::number(target, 1),
                                t("hrDashboard.widgets.hours")
                            ),
                            cx,
                        ))
                        .child(
                            Progress::new("hours-progress")
                                .value(percent_of(logged, target) as f32),
                        )
                    }
                }
            }
            "pending_approvals" => {
                let card = Self::widget_card(
                    t("hrDashboard.widgets.pendingApprovals"),
                    IconName::SquareCheck,
                    cx,
                );
                let mut items: Vec<(String, i64, String)> = data
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|i| {
                                (
                                    crate::json::str(i, "type"),
                                    num(i, "count", "count") as i64,
                                    crate::json::str(i, "path"),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if items.is_empty()
                    && can(cx, "hr:time_off:approve")
                    && d.stats.pending_time_off > 0
                {
                    items.push((
                        t("hrNav.leave"),
                        d.stats.pending_time_off,
                        "/hr/leave".into(),
                    ));
                }
                if items.is_empty() {
                    card.child(Self::empty_line(t("hrDashboard.widgets.noApprovals"), cx))
                } else {
                    card.children(
                        items
                            .into_iter()
                            .enumerate()
                            .map(|(i, (kind, count, path))| {
                                Button::new(SharedString::from(format!("approval-{i}")))
                                    .ghost()
                                    .small()
                                    .w_full()
                                    .label(format!("{kind} · {count}"))
                                    .on_click(move |_, _, cx| {
                                        if path.starts_with('/') {
                                            navigate(path.clone(), cx)
                                        }
                                    })
                            }),
                    )
                }
            }
            "leave_balance" => {
                let card = Self::widget_card(
                    t("hrDashboard.widgets.leaveBalance"),
                    IconName::TreePalm,
                    cx,
                );
                let server: Vec<LeaveLine> = data
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|i| {
                                let used = num(i, "used", "used");
                                let entitled = num(i, "entitled", "entitled");
                                LeaveLine {
                                    kind: crate::json::str(i, "type"),
                                    used,
                                    entitled,
                                    remaining: crate::json::opt_f64(i, "remaining")
                                        .unwrap_or(entitled - used),
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let lines = if server.is_empty() {
                    self.leave.ready().cloned().unwrap_or_default()
                } else {
                    server
                };
                if server_or_mine_failed(&lines, &self.leave) {
                    card.child(widgets::inline_error(
                        self.leave.error().map(error_message).unwrap_or_default(),
                        cx,
                    ))
                } else if lines.is_empty() {
                    card.child(Self::empty_line(t("hrDashboard.widgets.noLeaveTypes"), cx))
                        .child(
                            Button::new("leave-refresh")
                                .outline()
                                .small()
                                .label(t("hrCommon.refresh"))
                                .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
                        )
                } else {
                    card.children(lines.into_iter().map(|l| {
                        Self::stat_row(
                            l.kind,
                            format!(
                                "{} {}",
                                format::number(l.remaining, 1),
                                t("hrDashboard.widgets.daysLeft")
                            ),
                            cx,
                        )
                    }))
                }
            }
            "upcoming_shifts" => {
                let card = Self::widget_card(
                    t("hrDashboard.widgets.upcomingShifts"),
                    IconName::CalendarDays,
                    cx,
                );
                let shifts: Vec<&Value> = data
                    .and_then(Value::as_array)
                    .map(|a| a.iter().collect())
                    .unwrap_or_default();
                if shifts.is_empty() {
                    card.child(Self::empty_line(t("hrDashboard.widgets.noShifts"), cx))
                } else {
                    card.children(shifts.into_iter().take(5).map(|s| {
                        let j = crate::json::str;
                        Self::stat_row(
                            format!("{} · {}", j(s, "name"), j(s, "role")),
                            format!("{} – {}", j(s, "start"), j(s, "end")),
                            cx,
                        )
                    }))
                }
            }
            "payroll_cost" => {
                let card = Self::widget_card(
                    t("hrDashboard.widgets.payrollCost"),
                    IconName::DollarSign,
                    cx,
                );
                let configured = config::cached().is_some_and(|c| !c.payroll_period.is_empty());
                match (configured, data) {
                    (false, _) => card.child(Self::empty_line(
                        t("hrDashboard.widgets.payrollNotConfigured"),
                        cx,
                    )),
                    (true, None) => card.child(Self::empty_line(none(), cx)),
                    (true, Some(v)) => {
                        let current = num(v, "current_month", "currentMonth");
                        let previous = num(v, "previous_month", "previousMonth");
                        let currency = Some(crate::json::str(v, "currency"))
                            .filter(|c| !c.is_empty())
                            .unwrap_or_else(config::currency);
                        card.child(
                            div()
                                .text_2xl()
                                .font_semibold()
                                .text_start(cx)
                                .child(format::money(current, &currency)),
                        )
                        .when(previous > 0.0, |c| {
                            let change = (current - previous) / previous * 100.0;
                            c.child(widgets::muted(
                                format!(
                                    "{}% {}",
                                    format::number(change, 1),
                                    t("hrDashboard.widgets.vsLastMonth")
                                ),
                                cx,
                            ))
                        })
                    }
                }
            }
            "setup_completion" => {
                let card = Self::widget_card(
                    t("hrDashboard.widgets.setupCompletion"),
                    IconName::ListChecks,
                    cx,
                );
                let steps: Vec<(String, bool)> = data
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|s| {
                                (
                                    crate::json::str(s, "label"),
                                    crate::json::bool(s, "completed"),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if steps.is_empty() {
                    card.child(Self::empty_line(none(), cx))
                } else {
                    let done = steps.iter().filter(|s| s.1).count();
                    let total = steps.len();
                    card.child(widgets::muted(
                        format!("{done}/{total} {}", t("hrDashboard.widgets.stepsCompleted")),
                        cx,
                    ))
                    .child(
                        Progress::new("setup-progress")
                            .value(percent_of(done as f64, total as f64) as f32),
                    )
                    .children(
                        steps
                            .into_iter()
                            .filter(|s| !s.1)
                            .take(4)
                            .map(|s| widgets::muted(s.0, cx)),
                    )
                    .when(
                        done < total && can(cx, "hr:employees:manage"),
                        |c| {
                            c.child(
                                Button::new("open-setup")
                                    .outline()
                                    .small()
                                    .label(t("hrSetup.title"))
                                    .on_click(|_, _, cx| navigate("/hr/setup", cx)),
                            )
                        },
                    )
                }
            }
            _ => return None,
        };
        Some(el.into_any_element())
    }

    fn stats(&self, d: &Data, cx: &App) -> AnyElement {
        let s = &d.stats;
        let ratio = if s.total_staff > 0 {
            format!(
                "{}%",
                format::number(percent_of(s.on_shift_today as f64, s.total_staff as f64), 1)
            )
        } else {
            "-".into()
        };
        let mut tiles = vec![
            widgets::stat_tile(
                t("hrDashboard.stats.totalStaff"),
                s.total_staff.to_string(),
                Some(t("hrDashboard.stats.thisMonth").into()),
                cx,
            ),
            widgets::stat_tile(
                t("hrDashboard.stats.onShift"),
                s.on_shift_today.to_string(),
                Some(ratio.into()),
                cx,
            ),
            // The API has no open-positions figure; the web shows zero too.
            widgets::stat_tile(t("hrDashboard.stats.openPositions"), "0", None, cx),
        ];
        if can_view_compensation(cx) {
            tiles.push(widgets::stat_tile(
                t("hrDashboard.stats.monthlyPayroll"),
                format::money(0.0, &config::currency()),
                None,
                cx,
            ));
        }
        widgets::tile_row(tiles, cx).into_any_element()
    }

    fn actions_and_glance(&self, d: &Data, cx: &App) -> AnyElement {
        let actions: Vec<(&str, IconName, &'static str)> = [
            (
                "hrDashboard.quickActions.addStaff",
                IconName::UserPlus,
                "/hr/employees/new",
                "hr:employees:manage",
            ),
            (
                "hrDashboard.quickActions.scheduleShift",
                IconName::CalendarPlus,
                "/hr/shifts/roster",
                "hr:schedules:manage",
            ),
            (
                "hrDashboard.quickActions.runPayroll",
                IconName::Play,
                "/hr/payroll",
                "hr:payroll:view",
            ),
        ]
        .into_iter()
        .filter(|(_, _, _, perm)| {
            can(cx, perm) || (*perm == "hr:payroll:view" && can(cx, "hr:payroll:manage"))
        })
        .map(|(k, i, p, _)| (k, i, p))
        .collect();
        let activity = widgets::card(cx)
            .flex_1()
            .min_w(px(280.))
            .child(widgets::section_title(t("hrDashboard.recentActivity"), cx))
            // The legacy feed is never populated by the API, as on the web.
            .child(widgets::empty_state(
                IconName::Activity,
                t("hrDashboard.noActivity"),
                None,
                None,
                cx,
            ));
        let glance = [
            ("hrDashboard.glance.shiftsScheduled", d.stats.on_shift_today),
            ("hrDashboard.glance.newApplications", 0),
            (
                "hrDashboard.glance.pendingApprovals",
                d.stats.pending_time_off,
            ),
        ];
        let side = widgets::card(cx)
            .w(px(320.))
            .when(!actions.is_empty(), |c| {
                c.child(widgets::section_title(
                    t("hrDashboard.quickActionsTitle"),
                    cx,
                ))
                .children(actions.into_iter().map(|(key, icon, path)| {
                    Button::new(SharedString::from(format!("qa-{path}")))
                        .outline()
                        .w_full()
                        .icon(icon)
                        .label(t(key))
                        .on_click(move |_, _, cx| navigate(path, cx))
                }))
            })
            .child(widgets::section_title(t("hrDashboard.todayAtGlance"), cx))
            .children(
                glance
                    .into_iter()
                    .map(|(k, v)| Self::stat_row(t(k), v.to_string(), cx)),
            );
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .items_start()
            .gap_4()
            .child(activity)
            .child(side)
            .into_any_element()
    }

    fn people_row(&self, d: &Data, cx: &App) -> AnyElement {
        let staff_count = self
            .staff
            .ready()
            .map(|s| s.len() as i64)
            .filter(|n| *n > 0)
            .unwrap_or(d.stats.total_staff);
        let metrics = widgets::tile_row(
            vec![
                widgets::stat_tile(
                    t("hrDashboard.metrics.headcount"),
                    staff_count.to_string(),
                    Some(t("hrDashboard.metrics.totalActive").into()),
                    cx,
                ),
                // Tenure needs start dates the list endpoint does not carry.
                widgets::stat_tile(
                    t("hrDashboard.metrics.avgTenure"),
                    "-",
                    Some(t("hrDashboard.metrics.allStaff").into()),
                    cx,
                ),
                widgets::stat_tile(
                    t("hrDashboard.metrics.openPositions"),
                    "0",
                    Some(t("hrDashboard.metrics.beingFilled").into()),
                    cx,
                ),
            ],
            cx,
        );
        let staff_body = |f: &dyn Fn(&[StaffLite]) -> AnyElement| -> AnyElement {
            match &self.staff {
                Loadable::Ready(s) => f(s),
                Loadable::Failed(e) => {
                    widgets::inline_error(error_message(e), cx).into_any_element()
                }
                _ => widgets::muted(t("hrCommon.loading"), cx).into_any_element(),
            }
        };
        let birthdays = widgets::card(cx)
            .flex_1()
            .min_w(px(220.))
            .child(widgets::section_title(
                t("hrDashboard.upcomingBirthdays"),
                cx,
            ))
            // Birthdays have no data source yet; the web shows the same empty state.
            .child(widgets::muted(t("hrDashboard.noBirthdays"), cx));
        let today = format::today();
        let anniversaries_card = widgets::card(cx)
            .flex_1()
            .min_w(px(220.))
            .child(widgets::section_title(
                t("hrDashboard.workAnniversaries"),
                cx,
            ))
            .child(staff_body(&|s| {
                let list = anniversaries(s, today, 60);
                if list.is_empty() {
                    return widgets::muted(t("hrDashboard.nothingUpcoming"), cx).into_any_element();
                }
                v_flex()
                    .children(list.into_iter().map(|a| {
                        Self::stat_row(
                            format!(
                                "{} · {}",
                                a.name,
                                t_count("desktopHr.overview.yearsMilestone", a.years as i64, &[])
                            ),
                            if a.days_away == 0 {
                                t("desktopHr.overview.today")
                            } else {
                                t_count("desktopHr.overview.inDays", a.days_away, &[])
                            },
                            cx,
                        )
                    }))
                    .into_any_element()
            }));
        let can_manage = can(cx, "hr:employees:manage");
        let hires = widgets::card(cx)
            .flex_1()
            .min_w(px(220.))
            .child(widgets::section_title(t("hrDashboard.recentHires"), cx))
            .child(staff_body(&|s| {
                let recent: Vec<StaffLite> = s.iter().rev().take(3).rev().cloned().collect();
                if recent.is_empty() {
                    return v_flex()
                        .gap_2()
                        .child(widgets::muted(t("hrDashboard.noRecentHires"), cx))
                        .when(can_manage, |c| {
                            c.child(
                                Button::new("invite-staff")
                                    .outline()
                                    .small()
                                    .label(t("hrStaff.inviteStaff"))
                                    .on_click(|_, _, cx| navigate("/hr/employees/new", cx)),
                            )
                        })
                        .into_any_element();
                }
                v_flex()
                    .children(recent.into_iter().map(|h| {
                        let path = format!("/hr/staff/{}", h.id);
                        Button::new(SharedString::from(format!("hire-{}", h.id)))
                            .ghost()
                            .small()
                            .w_full()
                            .label(format!("{} · {}", h.name, ui_or_dash(&h.role)))
                            .on_click(move |_, _, cx| navigate(path.clone(), cx))
                    }))
                    .into_any_element()
            }));
        v_flex()
            .gap_4()
            .child(metrics)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_4()
                    .child(birthdays)
                    .child(anniversaries_card)
                    .child(hires),
            )
            .into_any_element()
    }

    fn alerts(&self, cx: &App) -> Option<AnyElement> {
        let mut cards: Vec<AnyElement> = vec![];
        let mut add =
            |state: &Loadable<usize>, title: &str, count_key: &str, tone: Tone| match state {
                Loadable::Ready(n) if *n > 0 => cards.push(
                    widgets::card(cx)
                        .flex_1()
                        .min_w(px(240.))
                        .border_color(if tone == Tone::Danger {
                            cx.theme().danger
                        } else {
                            cx.theme().warning
                        })
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_2()
                                .items_center()
                                .child(Icon::new(IconName::TriangleAlert).size_4())
                                .child(widgets::section_title(t(title), cx)),
                        )
                        .child(widgets::muted(t_count(count_key, *n as i64, &[]), cx))
                        .into_any_element(),
                ),
                Loadable::Failed(e) => cards.push(
                    widgets::inline_error(format!("{}: {}", t(title), error_message(e)), cx)
                        .into_any_element(),
                ),
                _ => {}
            };
        add(
            &self.expiring,
            "hrDashboard.alerts.expiringDocuments",
            "hrDashboard.alerts.expiringCount",
            Tone::Warning,
        );
        add(
            &self.overtime,
            "hrDashboard.alerts.overtimeAlerts",
            "hrDashboard.alerts.overtimeCount",
            Tone::Danger,
        );
        (!cards.is_empty()).then(|| {
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .gap_4()
                .children(cards)
                .into_any_element()
        })
    }
}

fn ui_or_dash(s: &str) -> String {
    crate::ui::or_dash(s)
}

/// The fallback balances only count as failed when no server data replaced them.
fn server_or_mine_failed(lines: &[LeaveLine], mine: &Loadable<Vec<LeaveLine>>) -> bool {
    lines.is_empty() && mine.error().is_some()
}

fn can_view_compensation(cx: &App) -> bool {
    can_any(cx, &["hr:employees:sensitive_view", "hr:payroll:view"])
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let refresh = Button::new("dashboard-refresh")
            .ghost()
            .small()
            .icon(IconName::RefreshCw)
            .tooltip(t("hrCommon.refresh"))
            .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
            .into_any_element();
        let header = widgets::page_header(
            t("hrDashboard.welcome"),
            Some(t("hrDashboard.subtitle").into()),
            vec![refresh],
            cx,
        );
        let body = match &self.data {
            Loadable::Ready(d) => {
                let d = d.clone();
                let grid: Vec<AnyElement> = visible_widgets(&d.widgets, can_view_compensation(cx))
                    .iter()
                    .filter_map(|w| {
                        let el = self.render_widget(w, &d, cx)?;
                        let width = w.width.clamp(3, 12) as f32;
                        Some(
                            div()
                                .flex_1()
                                .min_w(px(240. * width / 4.))
                                .child(el)
                                .into_any_element(),
                        )
                    })
                    .collect();
                v_flex()
                    .gap_5()
                    .child(self.stats(&d, cx))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .items_stretch()
                            .gap_4()
                            .children(grid),
                    )
                    .child(self.actions_and_glance(&d, cx))
                    .child(self.people_row(&d, cx))
                    .children(self.alerts(cx))
                    .into_any_element()
            }
            other => {
                let retry = cx.listener(|this, _, _, cx| this.load(cx));
                widgets::loadable(other, retry, |_| div().into_any_element(), cx)
            }
        };
        widgets::page("hr-dashboard", header, body)
    }
}

#[cfg(test)]
mod tests {
    use super::{anniversaries, headcount, percent_of, visible_widgets};
    use crate::api::overview::{StaffLite, Widget};
    use serde_json::json;

    fn staff(id: i64, status: &str, kind: &str, start: &str) -> StaffLite {
        StaffLite {
            id,
            name: format!("S{id}"),
            status: status.into(),
            employment_type: kind.into(),
            start_date: start.into(),
            ..Default::default()
        }
    }

    #[test]
    fn payroll_widget_is_hidden_without_compensation_access() {
        let all = visible_widgets(&[], true);
        assert_eq!(all.len(), 8);
        assert_eq!(all[0].widget_type, "headcount");
        assert!(!visible_widgets(&[], false)
            .iter()
            .any(|w| w.widget_type == "payroll_cost"));
        let stored = vec![
            Widget {
                id: 1,
                widget_type: "b".into(),
                position_x: 4,
                position_y: 0,
                width: 4,
            },
            Widget {
                id: 2,
                widget_type: "a".into(),
                position_x: 0,
                position_y: 0,
                width: 4,
            },
        ];
        assert_eq!(visible_widgets(&stored, false)[0].id, 2);
    }

    #[test]
    fn headcount_prefers_server_then_counts_active_staff() {
        assert_eq!(
            headcount(Some(&json!({"total": 9, "fullTime": 4})), &[], 0)
                .map(|h| (h.total, h.full_time)),
            Some((9, 4))
        );
        let s = vec![
            staff(1, "active", "full_time", ""),
            staff(2, "Active", "Part-time", ""),
            staff(3, "terminated", "full_time", ""),
        ];
        let h = headcount(None, &s, 0).unwrap();
        assert_eq!(
            (h.total, h.full_time, h.part_time, h.contractors),
            (2, 1, 1, 0)
        );
        assert_eq!(headcount(None, &[], 0), None);
        assert_eq!(headcount(None, &[], 5).map(|h| h.total), Some(5));
    }

    #[test]
    fn anniversaries_need_a_full_year_and_skip_leavers() {
        let today: jiff::civil::Date = "2026-12-10".parse().unwrap();
        let s = vec![
            staff(1, "active", "", "2020-12-20"),
            staff(2, "active", "", "2026-01-05"),
            staff(3, "terminated", "", "2019-12-11"),
            staff(4, "active", "", "2021-12-10"),
            staff(5, "active", "", "2018-06-01"),
        ];
        let got = anniversaries(&s, today, 60);
        assert_eq!(
            got.iter()
                .map(|a| (a.id, a.years, a.days_away))
                .collect::<Vec<_>>(),
            vec![(1, 6, 10), (2, 1, 26), (4, 5, 0)]
        );
        assert_eq!(percent_of(1.0, 0.0), 0.0);
        assert_eq!(percent_of(3.0, 2.0), 100.0);
    }
}
