//! Shifts (today's board), the weekly schedule grid, the roster builder and
//! the caller's own schedule. Ports `features/shifts/*`.

use crate::api::shifts::{self as api, DayShift, MyShift, Roster, StaffRef};
use crate::config::gated;
use crate::logic::{add_days, iso, parse_hhmm, span_minutes, week_start};
use crate::ui::{self, Choice, ChoiceState};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::InputState,
    notification::Notification,
    Icon, WindowExt as _,
};
use jiff::civil::Date;
use rtylr_ui::prelude::*;

const DAY_KEYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

// ---- Pure helpers ---------------------------------------------------------

/// The seven ISO dates of the week starting `start`.
pub fn week_dates(start: Date) -> Vec<String> {
    (0..7).map(|i| iso(add_days(start, i))).collect()
}

/// Days to fetch for the shifts board: the week plus today when today falls
/// outside it, so the "today" tiles stay correct while browsing.
pub fn days_to_fetch(start: Date, today: Date) -> Vec<String> {
    let mut days = week_dates(start);
    let t = iso(today);
    if !days.contains(&t) {
        days.push(t);
    }
    days
}

pub fn day_label(ix: usize) -> String {
    t(&format!("hrTimesheets.days.{}", DAY_KEYS[ix % 7]))
}

pub fn week_label(start: Date) -> String {
    let s = iso(start);
    let e = iso(add_days(start, 6));
    t_args(
        "hrShifts.weekOf",
        &[("start", &format::date(&s)), ("end", &format::date(&e))],
    )
}

pub fn shift_status_key(status: &str) -> &'static str {
    match status {
        "in_progress" => "hrShifts.statuses.inProgress",
        "completed" => "hrShifts.statuses.completed",
        "absent" => "hrAttendance.statuses.absent",
        "cancelled" => "hrLeave.statuses.cancelled",
        _ => "hrShifts.statuses.scheduled",
    }
}

/// `09:00 – 17:00 · 8h`; overnight spans wrap past midnight.
pub fn time_range(start: &str, end: &str) -> String {
    match span_minutes(start, end) {
        Some(m) => format!("{start} – {end} · {}", crate::logic::hours_label(m)),
        None => format!("{} – {}", ui::or_dash(start), ui::or_dash(end)),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewShift {
    pub staff_id: i64,
    pub day: String,
    pub start: String,
    pub end: String,
}

/// The schedule form's rules: every field is required and the times must be
/// `HH:MM`. An end before the start is a night shift, not an error.
pub fn validate_shift(
    staff_id: Option<i64>,
    day: &str,
    start: &str,
    end: &str,
) -> Result<NewShift, &'static str> {
    let staff_id = staff_id
        .filter(|id| *id > 0)
        .ok_or("hrShifts.schedule.fillAllFields")?;
    if day.is_empty() || start.is_empty() || end.is_empty() {
        return Err("hrShifts.schedule.fillAllFields");
    }
    if crate::logic::parse_date(day).is_none()
        || parse_hhmm(start).is_none()
        || parse_hhmm(end).is_none()
    {
        return Err("desktopHr.shifts.invalidTime");
    }
    Ok(NewShift {
        staff_id,
        day: day.into(),
        start: start.into(),
        end: end.into(),
    })
}

/// Counts of today's shifts by status: (scheduled, in progress, completed).
pub fn today_counts(shifts: &[DayShift], today: &str) -> (usize, usize, usize) {
    let today: Vec<&DayShift> = shifts.iter().filter(|s| s.date == today).collect();
    let n = |st: &str| today.iter().filter(|s| s.status == st).count();
    (n("scheduled"), n("in_progress"), n("completed"))
}

// ---- Shared bits -------------------------------------------------------------

trait WeekNav: Sized + 'static {
    fn set_week(&mut self, start: Date, cx: &mut Context<Self>);
    fn week(&self) -> Date;
}

fn week_buttons<V: WeekNav>(cx: &mut Context<V>, with_today: bool) -> Vec<AnyElement> {
    let rtl = rtylr_core::i18n::language().is_rtl();
    let (prev, next) = if rtl {
        (IconName::ChevronRight, IconName::ChevronLeft)
    } else {
        (IconName::ChevronLeft, IconName::ChevronRight)
    };
    let mut out = vec![Button::new("week-prev")
        .outline()
        .small()
        .icon(prev)
        .tooltip(t("hrShifts.prevWeek"))
        .accessibility_label(t("hrShifts.prevWeek"))
        .on_click(cx.listener(|v, _, _, cx| {
            let w = add_days(v.week(), -7);
            v.set_week(w, cx)
        }))
        .into_any_element()];
    if with_today {
        out.push(
            Button::new("week-today")
                .outline()
                .small()
                .label(t("desktopHr.shifts.thisWeek"))
                .on_click(cx.listener(|v, _, _, cx| v.set_week(week_start(format::today()), cx)))
                .into_any_element(),
        );
    }
    out.push(
        Button::new("week-next")
            .outline()
            .small()
            .icon(next)
            .tooltip(t("hrShifts.nextWeek"))
            .accessibility_label(t("hrShifts.nextWeek"))
            .on_click(cx.listener(|v, _, _, cx| {
                let w = add_days(v.week(), 7);
                v.set_week(w, cx)
            }))
            .into_any_element(),
    );
    out
}

fn staff_name(staff: &[StaffRef], id: i64) -> (String, String) {
    staff
        .iter()
        .find(|s| s.id == id)
        .map(|s| (s.name.clone(), s.role.clone()))
        .unwrap_or_else(|| {
            (
                t_args(
                    "hrTimesheets.approvals.employeeId",
                    &[("id", &id.to_string())],
                ),
                String::new(),
            )
        })
}

// ---- Shifts board (`/hr/shifts`) -------------------------------------------------

pub fn shifts(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, _, cx| cx.new(ShiftsBoard::new).into())
}

struct ShiftsBoard {
    week: Date,
    selected: usize,
    data: Loadable<Vec<DayShift>>,
    staff: Vec<StaffRef>,
    _task: Option<Task<()>>,
}

impl WeekNav for ShiftsBoard {
    fn set_week(&mut self, start: Date, cx: &mut Context<Self>) {
        self.week = start;
        self.load(cx);
    }
    fn week(&self) -> Date {
        self.week
    }
}

impl ShiftsBoard {
    fn new(cx: &mut Context<Self>) -> Self {
        let today = format::today();
        let selected = today.weekday().to_monday_zero_offset() as usize;
        let mut this = Self {
            week: week_start(today),
            selected,
            data: Loadable::Idle,
            staff: vec![],
            _task: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        let days = days_to_fetch(self.week, format::today());
        self._task = Some(spawn_api(
            cx,
            move |c| {
                let shifts = api::list_shifts_for_days(c, &days)?;
                // Names are a nicety; a restricted staff list still shows ids.
                Ok((shifts, api::list_staff(c).unwrap_or_default()))
            },
            |this, r: Result<(Vec<DayShift>, Vec<StaffRef>), ApiError>, _| match r {
                Ok((shifts, staff)) => {
                    this.staff = staff;
                    this.data = Loadable::Ready(shifts);
                }
                Err(e) => this.data = Loadable::Failed(e),
            },
        ));
        cx.notify();
    }

    fn body(&self, shifts: &[DayShift], cx: &mut Context<Self>) -> AnyElement {
        let today = iso(format::today());
        let dates = week_dates(self.week);
        let (scheduled, in_progress, completed) = today_counts(shifts, &today);
        let suffix = t("hrShifts.today");
        let tiles = widgets::tile_row(
            vec![
                widgets::stat_tile(
                    format!("{} {suffix}", t("hrShifts.statuses.scheduled")),
                    scheduled.to_string(),
                    None,
                    cx,
                ),
                widgets::stat_tile(
                    format!("{} {suffix}", t("hrShifts.statuses.inProgress")),
                    in_progress.to_string(),
                    None,
                    cx,
                ),
                widgets::stat_tile(
                    format!("{} {suffix}", t("hrShifts.statuses.completed")),
                    completed.to_string(),
                    None,
                    cx,
                ),
            ],
            cx,
        );
        let selected = self.selected;
        let days =
            h_flex()
                .flex_row_dir(cx)
                .w_full()
                .gap_2()
                .children(dates.iter().enumerate().map(|(i, d)| {
                    let count = shifts.iter().filter(|s| &s.date == d).count();
                    let num = crate::logic::parse_date(d)
                        .map(|d| d.day().to_string())
                        .unwrap_or_default();
                    let is_today = *d == today;
                    let active = i == selected;
                    v_flex()
                        .id(SharedString::from(format!("day-{i}")))
                        .flex_1()
                        .min_w(px(64.))
                        .py_2()
                        .items_center()
                        .gap_1()
                        .rounded_lg()
                        .border_1()
                        .cursor_pointer()
                        .border_color(if active {
                            cx.theme().primary
                        } else {
                            cx.theme().border
                        })
                        .when(active, |s| s.bg(cx.theme().accent))
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(if is_today {
                                    cx.theme().primary
                                } else {
                                    cx.theme().muted_foreground
                                })
                                .child(day_label(i)),
                        )
                        .child(div().text_sm().font_bold().child(num))
                        .child(
                            div()
                                .size(px(6.))
                                .rounded_full()
                                .when(count > 0, |s| s.bg(cx.theme().muted_foreground)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected = i;
                            cx.notify();
                        }))
                }));
        let day = dates.get(selected).cloned().unwrap_or_default();
        let day_shifts: Vec<&DayShift> = shifts.iter().filter(|s| s.date == day).collect();
        let heading = format!(
            "{}: {} {}",
            day_label(selected),
            day_shifts.len(),
            t_count("hrShifts.shiftsCount", day_shifts.len() as i64, &[])
        );
        let list = if day_shifts.is_empty() {
            widgets::empty_state(
                IconName::Calendar,
                t("hrShifts.emptyDay"),
                Some(t("hrShifts.emptyDayDescription").into()),
                Some(
                    Button::new("refresh-day")
                        .outline()
                        .small()
                        .label(t("hrCommon.refresh"))
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element()
        } else {
            v_flex()
                .children(day_shifts.into_iter().map(|s| {
                    let (name, role) = staff_name(&self.staff, s.staff_id);
                    h_flex()
                        .flex_row_dir(cx)
                        .w_full()
                        .gap_3()
                        .py_2()
                        .items_center()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_start(cx)
                                        .truncate()
                                        .child(name),
                                )
                                .when(!role.is_empty(), |d| d.child(widgets::muted(role, cx))),
                        )
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_1()
                                .items_center()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(Icon::new(IconName::Clock).size_3())
                                .child(time_range(&s.start_time, &s.end_time)),
                        )
                        .child(widgets::status_tag(
                            t(shift_status_key(&s.status)),
                            ui::status_tone(&s.status),
                        ))
                }))
                .into_any_element()
        };
        v_flex()
            .gap_4()
            .child(tiles)
            .child(days)
            .child(
                widgets::card(cx)
                    .child(widgets::section_title(heading, cx))
                    .child(list),
            )
            .into_any_element()
    }
}

impl Render for ShiftsBoard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let actions = week_buttons(cx, false);
        let retry = cx.listener(|this, _, _, cx| this.load(cx));
        let body = match &self.data {
            Loadable::Ready(shifts) => {
                let shifts = shifts.clone();
                self.body(&shifts, cx)
            }
            other => widgets::loadable(other, retry, |_| div().into_any_element(), cx),
        };
        widgets::page(
            "hr-shifts",
            widgets::page_header(
                t("hrShifts.title"),
                Some(week_label(self.week).into()),
                actions,
                cx,
            ),
            body,
        )
    }
}

// ---- Schedule grid (`/hr/schedule`) ------------------------------------------------

pub fn schedule(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, _, cx| cx.new(Schedule::new).into())
}

struct ShiftForm {
    day: String,
    staff: Entity<ChoiceState>,
    start: Entity<InputState>,
    end: Entity<InputState>,
    error: Option<&'static str>,
}

struct Schedule {
    week: Date,
    data: Loadable<Vec<DayShift>>,
    staff: Loadable<Vec<StaffRef>>,
    form: Option<ShiftForm>,
    busy: bool,
    _load: Option<Task<()>>,
    _staff: Option<Task<()>>,
    _action: Option<Task<()>>,
}

impl WeekNav for Schedule {
    fn set_week(&mut self, start: Date, cx: &mut Context<Self>) {
        self.week = start;
        self.load(cx);
    }
    fn week(&self) -> Date {
        self.week
    }
}

impl Schedule {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            week: week_start(format::today()),
            data: Loadable::Idle,
            staff: Loadable::Idle,
            form: None,
            busy: false,
            _load: None,
            _staff: None,
            _action: None,
        };
        this.load(cx);
        this.load_staff(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        let days = week_dates(self.week);
        self._load = Some(spawn_api(
            cx,
            move |c| api::list_shifts_for_days(c, &days),
            |this, r, _| this.data = r.into(),
        ));
        cx.notify();
    }

    fn load_staff(&mut self, cx: &mut Context<Self>) {
        self.staff = Loadable::Loading;
        self._staff = Some(spawn_api(cx, api::list_staff, |this, r, _| {
            this.staff = r.into()
        }));
        cx.notify();
    }

    fn open_new(&mut self, day: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(staff) = self.staff.ready() else {
            return;
        };
        let choices = staff
            .iter()
            .map(|s| Choice::new(s.id.to_string(), s.name.clone()))
            .collect();
        self.form = Some(ShiftForm {
            day,
            staff: ui::select(choices, None, window, cx),
            start: ui::input_with(window, cx, "09:00"),
            end: ui::input_with(window, cx, "17:00"),
            error: None,
        });
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let staff_id = ui::selected(&form.staff, cx).and_then(|v| v.parse().ok());
        let start = ui::text(&form.start, cx);
        let end = ui::text(&form.end, cx);
        let shift = match validate_shift(staff_id, &form.day, &start, &end) {
            Ok(s) => s,
            Err(key) => {
                form.error = Some(key);
                cx.notify();
                return;
            }
        };
        form.error = None;
        self.busy = true;
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                api::create_schedule_shift(c, shift.staff_id, &shift.day, &shift.start, &shift.end)
            },
            |this, r, window, cx| {
                this.busy = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("hrShifts.schedule.shiftSaved"), cx);
                        this.form = None;
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn delete(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| api::delete_schedule_shift(c, id),
            |this, r, window, cx| match r {
                Ok(_) => {
                    notify::success(window, t("hrShifts.schedule.shiftRemoved"), cx);
                    this.load(cx);
                }
                Err(e) => notify::api_error(window, &e, cx),
            },
        ));
    }

    fn publish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let week = iso(self.week);
        self.busy = true;
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| api::publish_week(c, &week),
            |this, r, window, cx| {
                this.busy = false;
                match r {
                    Ok(_) => notify::success(window, t("hrShifts.schedule.weekPublished"), cx),
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn render_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.form.as_ref()?;
        let title = format!(
            "{} · {}",
            t("hrShifts.schedule.newShift"),
            format::date(&form.day)
        );
        Some(
            widgets::readable(560., cx)
                .child(
                    widgets::card(cx)
                        .child(widgets::section_title(title, cx))
                        .child(ui::select_field(
                            t("hrShifts.schedule.employee"),
                            &form.staff,
                            None,
                            cx,
                        ))
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_3()
                                .child(div().flex_1().child(ui::text_field(
                                    t("hrShifts.schedule.start"),
                                    &form.start,
                                    None,
                                    cx,
                                )))
                                .child(div().flex_1().child(ui::text_field(
                                    t("hrShifts.schedule.end"),
                                    &form.end,
                                    None,
                                    cx,
                                ))),
                        )
                        .when_some(form.error, |c, key| {
                            c.child(widgets::inline_error(t(key), cx))
                        })
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_2()
                                .justify_end()
                                .child(
                                    Button::new("cancel-shift")
                                        .ghost()
                                        .label(t("hrShifts.schedule.cancel"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.form = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("save-shift")
                                        .primary()
                                        .label(t("hrShifts.schedule.saveShift"))
                                        .loading(self.busy)
                                        .disabled(self.busy)
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.save(window, cx)
                                            }),
                                        ),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn grid(&self, shifts: &[DayShift], cx: &mut Context<Self>) -> AnyElement {
        let staff: Vec<StaffRef> = self.staff.ready().cloned().unwrap_or_default();
        let staff_ready = self.staff.ready().is_some();
        let today = iso(format::today());
        let columns = week_dates(self.week).into_iter().enumerate().map(|(i, d)| {
            let num = crate::logic::parse_date(&d)
                .map(|x| x.day().to_string())
                .unwrap_or_default();
            let cells = shifts.iter().filter(|s| s.date == d).map(|s| {
                let (name, _) = staff_name(&staff, s.staff_id);
                let id = s.id;
                let confirm_name = name.clone();
                v_flex()
                    .id(SharedString::from(format!("shift-{id}")))
                    .w_full()
                    .p_1p5()
                    .gap_0p5()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().accent))
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .truncate()
                            .text_start(cx)
                            .child(name),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .text_start(cx)
                            .child(format!("{} – {}", s.start_time, s.end_time)),
                    )
                    .on_click(cx.listener(move |_, _, window, cx| {
                        let view = cx.entity().downgrade();
                        notify::confirm(
                            window,
                            cx,
                            t("hrCommon.delete"),
                            t_args(
                                "hrShifts.schedule.confirmDelete",
                                &[("name", &confirm_name)],
                            ),
                            true,
                            move |window, cx| {
                                let _ = view.update(cx, |this, cx| this.delete(id, window, cx));
                            },
                        );
                    }))
            });
            let day = d.clone();
            v_flex()
                .flex_1()
                .min_w(px(130.))
                .border_e(px(1.), cx)
                .border_color(cx.theme().border)
                .child(
                    v_flex()
                        .px_3()
                        .py_2()
                        .bg(cx.theme().muted)
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(if d == today {
                                    cx.theme().primary
                                } else {
                                    cx.theme().muted_foreground
                                })
                                .text_start(cx)
                                .child(day_label(i)),
                        )
                        .child(div().text_sm().font_bold().text_start(cx).child(num)),
                )
                .child(
                    v_flex()
                        .p_2()
                        .gap_1p5()
                        .min_h(px(240.))
                        .children(cells)
                        .child(
                            Button::new(SharedString::from(format!("add-{i}")))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Plus)
                                .label(t("desktopHr.shifts.addShift"))
                                .disabled(!staff_ready)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_new(day.clone(), window, cx)
                                })),
                        ),
                )
        });
        div()
            .id("schedule-grid")
            .w_full()
            .overflow_x_scroll()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .min_w(px(910.))
                    .items_start()
                    .children(columns),
            )
            .into_any_element()
    }
}

impl Render for Schedule {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = window;
        let mut actions = week_buttons(cx, true);
        actions.push(
            ui::primary_button(
                "publish-week",
                t("hrShifts.schedule.publishWeek"),
                IconName::Send,
            )
            .disabled(self.busy)
            .on_click(cx.listener(|this, _, window, cx| this.publish(window, cx)))
            .into_any_element(),
        );
        let staff_error = self.staff.error().map(|_| {
            h_flex()
                .flex_row_dir(cx)
                .gap_3()
                .items_center()
                .child(widgets::inline_error(t("hrStaff.restricted.title"), cx).flex_1())
                .child(
                    Button::new("retry-staff")
                        .outline()
                        .small()
                        .label(t("hrCommon.retry"))
                        .on_click(cx.listener(|this, _, _, cx| this.load_staff(cx))),
                )
        });
        let retry = cx.listener(|this, _, _, cx| this.load(cx));
        let body = match &self.data {
            Loadable::Ready(shifts) => {
                let shifts = shifts.clone();
                self.grid(&shifts, cx)
            }
            other => widgets::loadable(other, retry, |_| div().into_any_element(), cx),
        };
        let form = self.render_form(cx);
        widgets::page(
            "hr-schedule",
            widgets::page_header(
                t("hrShifts.schedule.title"),
                Some(t("hrShifts.schedule.subtitle").into()),
                actions,
                cx,
            ),
            v_flex()
                .gap_4()
                .child(widgets::muted(week_label(self.week), cx))
                .children(staff_error)
                .children(form)
                .child(body),
        )
    }
}

// ---- My schedule (`/hr/my-schedule`) ------------------------------------------------

pub fn my_schedule(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, _, cx| cx.new(MySchedule::new).into())
}

struct MySchedule {
    week: Date,
    data: Loadable<Vec<MyShift>>,
    _task: Option<Task<()>>,
}

impl WeekNav for MySchedule {
    fn set_week(&mut self, start: Date, cx: &mut Context<Self>) {
        self.week = start;
        self.load(cx);
    }
    fn week(&self) -> Date {
        self.week
    }
}

impl MySchedule {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            week: week_start(format::today()),
            data: Loadable::Idle,
            _task: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        let week = iso(self.week);
        self._task = Some(spawn_api(
            cx,
            move |c| api::my_schedule(c, &week),
            |this, r, _| this.data = r.into(),
        ));
        cx.notify();
    }
}

fn my_status_label(status: &str) -> String {
    match status {
        "scheduled" | "in_progress" | "completed" => t(shift_status_key(status)),
        other => ui::or_dash(other),
    }
}

impl Render for MySchedule {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let actions = week_buttons(cx, true);
        let retry = cx.listener(|this, _, _, cx| this.load(cx));
        let today = iso(format::today());
        let body = match &self.data {
            Loadable::Ready(shifts) if shifts.is_empty() => widgets::empty_state(
                IconName::CalendarDays,
                t("hrShifts.mySchedule.emptyTitle"),
                Some(t("hrShifts.mySchedule.emptyDescription").into()),
                Some(
                    Button::new("refresh")
                        .outline()
                        .small()
                        .label(t("hrCommon.refresh"))
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element(),
            Loadable::Ready(shifts) => v_flex()
                .gap_2()
                .children(shifts.iter().enumerate().map(|(ix, s)| {
                    widgets::card(cx)
                        .id(SharedString::from(format!("my-shift-{ix}")))
                        .border_s(px(3.), cx)
                        .border_color(cx.theme().primary)
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .w_full()
                                .justify_between()
                                .items_center()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .gap_1()
                                        .min_w_0()
                                        .child(
                                            h_flex()
                                                .flex_row_dir(cx)
                                                .gap_2()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_bold()
                                                        .child(format::date(&s.date)),
                                                )
                                                .when(s.date == today, |d| {
                                                    d.child(widgets::status_tag(
                                                        t("hrShifts.today"),
                                                        Tone::Info,
                                                    ))
                                                })
                                                .when(!s.name.is_empty(), |d| {
                                                    d.child(widgets::muted(s.name.clone(), cx))
                                                }),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_row_dir(cx)
                                                .gap_1()
                                                .items_center()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(Icon::new(IconName::Clock).size_3())
                                                .child(time_range(&s.start_time, &s.end_time)),
                                        ),
                                )
                                .child(widgets::status_tag(
                                    my_status_label(&s.status),
                                    ui::status_tone(&s.status),
                                )),
                        )
                }))
                .into_any_element(),
            other => widgets::loadable(other, retry, |_| div().into_any_element(), cx),
        };
        widgets::page(
            "hr-my-schedule",
            widgets::page_header(
                t("hrNav.mySchedule"),
                Some(t("hrShifts.mySchedule.subtitle").into()),
                actions,
                cx,
            ),
            v_flex()
                .gap_4()
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_start(cx)
                        .child(week_label(self.week)),
                )
                .child(body),
        )
    }
}

// ---- Roster builder (`/hr/shifts/roster`) ---------------------------------------------

pub fn roster(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, _, cx| cx.new(RosterBuilder::new).into())
}

struct AssignForm {
    staff_id: i64,
    staff_name: String,
    date: String,
    shift: Entity<ChoiceState>,
}

struct RosterBuilder {
    week: Date,
    data: Loadable<Roster>,
    assign: Option<AssignForm>,
    busy: bool,
    _load: Option<Task<()>>,
    _action: Option<Task<()>>,
}

impl WeekNav for RosterBuilder {
    fn set_week(&mut self, start: Date, cx: &mut Context<Self>) {
        self.week = start;
        self.assign = None;
        self.load(cx);
    }
    fn week(&self) -> Date {
        self.week
    }
}

fn template_label(t: &api::ShiftTemplate) -> String {
    format!("{} – {} ({})", t.start_time, t.end_time, t.name)
}

impl RosterBuilder {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            week: week_start(format::today()),
            data: Loadable::Idle,
            assign: None,
            busy: false,
            _load: None,
            _action: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        let week = iso(self.week);
        self._load = Some(spawn_api(
            cx,
            move |c| api::get_roster(c, &week),
            |this, r, _| this.data = r.into(),
        ));
        cx.notify();
    }

    fn open_assign(
        &mut self,
        staff_id: i64,
        staff_name: String,
        date: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(roster) = self.data.ready() else {
            return;
        };
        let choices = roster
            .templates
            .iter()
            .map(|t| Choice::new(t.id.to_string(), template_label(t)))
            .collect();
        self.assign = Some(AssignForm {
            staff_id,
            staff_name,
            date,
            shift: ui::select(choices, None, window, cx),
        });
        cx.notify();
    }

    fn assign(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.assign.as_ref() else {
            return;
        };
        let Some(shift_id) = ui::selected(&form.shift, cx).and_then(|v| v.parse::<i64>().ok())
        else {
            return;
        };
        if self.busy {
            return;
        }
        let (staff_id, date) = (form.staff_id, form.date.clone());
        self.busy = true;
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| api::create_assignment(c, staff_id, shift_id, &date),
            |this, r, window, cx| {
                this.busy = false;
                match r {
                    Ok(warnings) => {
                        notify::success(window, t("hrShifts.assignmentCreated"), cx);
                        // Server-composed advisory text, shown as given and kept
                        // on screen until dismissed.
                        for w in warnings {
                            window.push_notification(Notification::warning(w).autohide(false), cx);
                        }
                        this.assign = None;
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn publish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.data.ready().is_some_and(|r| r.has_conflicts()) {
            notify::error(window, t("hrShifts.roster.cannotPublishConflicts"), cx);
            return;
        }
        let week = iso(self.week);
        self.busy = true;
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| api::publish_week(c, &week),
            |this, r, window, cx| {
                this.busy = false;
                match r {
                    Ok(_) => notify::success(window, t("hrShifts.roster.published"), cx),
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn render_assign(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.assign.as_ref()?;
        let can_assign = ui::selected(&form.shift, cx).is_some() && !self.busy;
        Some(
            widgets::readable(480., cx)
                .child(
                    widgets::card(cx)
                        .child(widgets::section_title(t("hrShifts.roster.assignShift"), cx))
                        .child(widgets::muted(
                            format!("{} · {}", form.staff_name, format::date(&form.date)),
                            cx,
                        ))
                        .child(widgets::field(
                            t("hrShifts.roster.selectShift"),
                            ui::select_el(&form.shift, t("hrShifts.roster.choosePlaceholder")),
                            None,
                            cx,
                        ))
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_2()
                                .justify_end()
                                .child(
                                    Button::new("cancel-assign")
                                        .ghost()
                                        .label(t("hrCommon.cancel"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.assign = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("do-assign")
                                        .primary()
                                        .label(t("hrShifts.roster.assign"))
                                        .loading(self.busy)
                                        .disabled(!can_assign)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.assign(window, cx)
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn grid(&self, roster: &Roster, cx: &mut Context<Self>) -> AnyElement {
        let dates = week_dates(self.week);
        let header = h_flex()
            .flex_row_dir(cx)
            .w_full()
            .bg(cx.theme().muted)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .w(px(170.))
                    .flex_none()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .text_start(cx)
                    .child(t("hrShifts.roster.employee")),
            )
            .children(dates.iter().enumerate().map(|(i, d)| {
                let num = crate::logic::parse_date(d)
                    .map(|x| x.day().to_string())
                    .unwrap_or_default();
                v_flex()
                    .flex_1()
                    .min_w(px(90.))
                    .py_2()
                    .items_center()
                    .border_s(px(1.), cx)
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().muted_foreground)
                            .child(day_label(i)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(num),
                    )
            }));
        let rows = roster.entries.iter().map(|entry| {
            let cells = dates.iter().map(|d| {
                let (staff_id, name, date) = (entry.staff_id, entry.staff_name.clone(), d.clone());
                let chips = entry.assignments.iter().filter(|a| &a.date == d).map(|a| {
                    let (fg, border) = if a.conflict {
                        (cx.theme().danger, cx.theme().danger)
                    } else {
                        (cx.theme().foreground, cx.theme().border)
                    };
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .border_1()
                        .border_color(border)
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .font_semibold()
                        .text_color(fg)
                        .truncate()
                        .child(format!("{}–{}", a.start_time, a.end_time))
                });
                v_flex()
                    .id(SharedString::from(format!("cell-{staff_id}-{d}")))
                    .flex_1()
                    .min_w(px(90.))
                    .min_h(px(48.))
                    .p_1()
                    .gap_0p5()
                    .border_s(px(1.), cx)
                    .border_color(cx.theme().border)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().accent))
                    .children(chips)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_assign(staff_id, name.clone(), date.clone(), window, cx)
                    }))
            });
            h_flex()
                .flex_row_dir(cx)
                .w_full()
                .items_stretch()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .w(px(170.))
                        .flex_none()
                        .px_3()
                        .py_2()
                        .text_sm()
                        .font_semibold()
                        .truncate()
                        .text_start(cx)
                        .child(entry.staff_name.clone()),
                )
                .children(cells)
        });
        div()
            .id("roster-grid")
            .w_full()
            .overflow_x_scroll()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .child(v_flex().min_w(px(800.)).child(header).children(rows))
            .into_any_element()
    }
}

impl Render for RosterBuilder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = week_buttons(cx, false);
        actions.push(
            ui::primary_button(
                "publish-roster",
                t("hrShifts.roster.publish"),
                IconName::Send,
            )
            .loading(self.busy && self.assign.is_none())
            .disabled(self.busy || self.data.ready().is_none())
            .on_click(cx.listener(|this, _, window, cx| this.publish(window, cx)))
            .into_any_element(),
        );
        let retry = cx.listener(|this, _, _, cx| this.load(cx));
        let body = match &self.data {
            Loadable::Ready(r) if r.entries.is_empty() => widgets::empty_state(
                IconName::TriangleAlert,
                t("hrShifts.roster.emptyTitle"),
                Some(t("hrShifts.roster.emptyDescription").into()),
                Some(
                    Button::new("refresh")
                        .outline()
                        .small()
                        .label(t("hrCommon.refresh"))
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element(),
            Loadable::Ready(r) => {
                let r = r.clone();
                v_flex()
                    .gap_3()
                    .when(r.has_conflicts(), |d| {
                        d.child(widgets::inline_error(
                            t("hrShifts.roster.conflictsWarning"),
                            cx,
                        ))
                    })
                    .children(self.render_assign(cx))
                    .child(self.grid(&r, cx))
                    .into_any_element()
            }
            other => widgets::loadable(other, retry, |_| div().into_any_element(), cx),
        };
        let subtitle = week_label(self.week);
        widgets::page(
            "hr-roster",
            widgets::page_header(
                t("hrShifts.roster.title"),
                Some(subtitle.into()),
                actions,
                cx,
            ),
            body,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{days_to_fetch, time_range, today_counts, validate_shift, week_dates};
    use crate::api::shifts::DayShift;
    use crate::logic::parse_date;

    #[test]
    fn week_ranges_cover_seven_days_and_today() {
        let monday = parse_date("2026-12-28").unwrap();
        let w = week_dates(monday);
        assert_eq!(w.first().map(String::as_str), Some("2026-12-28"));
        assert_eq!(w.last().map(String::as_str), Some("2027-01-03"));
        assert_eq!(
            days_to_fetch(monday, parse_date("2026-12-30").unwrap()).len(),
            7
        );
        let other = days_to_fetch(monday, parse_date("2027-02-01").unwrap());
        assert_eq!(other.len(), 8);
        assert_eq!(other[7], "2027-02-01");
    }

    #[test]
    fn shift_form_validation() {
        assert!(validate_shift(Some(3), "2026-12-10", "22:00", "06:00").is_ok());
        assert_eq!(
            validate_shift(None, "2026-12-10", "09:00", "17:00"),
            Err("hrShifts.schedule.fillAllFields")
        );
        assert_eq!(
            validate_shift(Some(3), "2026-12-10", "", "17:00"),
            Err("hrShifts.schedule.fillAllFields")
        );
        assert_eq!(
            validate_shift(Some(3), "2026-12-10", "9am", "17:00"),
            Err("desktopHr.shifts.invalidTime")
        );
        assert_eq!(
            validate_shift(Some(3), "not-a-date", "09:00", "17:00"),
            Err("desktopHr.shifts.invalidTime")
        );
    }

    #[test]
    fn overnight_durations_and_today_counts() {
        assert_eq!(time_range("22:00", "06:00"), "22:00 – 06:00 · 8h");
        assert_eq!(time_range("09:00", "17:30"), "09:00 – 17:30 · 8h 30m");
        assert_eq!(time_range("", "17:00"), "— – 17:00");
        let s = |date: &str, status: &str| DayShift {
            id: 1,
            staff_id: 1,
            date: date.into(),
            start_time: String::new(),
            end_time: String::new(),
            color: String::new(),
            status: status.into(),
        };
        let rows = vec![
            s("d", "scheduled"),
            s("d", "in_progress"),
            s("d", "scheduled"),
            s("x", "completed"),
        ];
        assert_eq!(today_counts(&rows, "d"), (2, 1, 0));
    }
}
