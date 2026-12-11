//! `/hr/time`: this week's own time entries, a running timer and the entry
//! form. The API resolves the caller from the session; the form still needs
//! the caller's `hr_employees.id`, read from `/hr/employees/me`.

use super::{duration, elapsed_label, group_by_date, timer_minutes, total_minutes};
use crate::api::time as api;
use crate::logic;
use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputState, TextareaState},
};
use parking_lot::Mutex;
use rtylr_api::contracts::hr::time_entry::v1::{CreateTimeEntryRequest, TimeEntryPayload};
use rtylr_ui::prelude::*;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryError {
    Date,
    Range,
    Duration,
}

impl EntryError {
    fn message(self) -> String {
        match self {
            EntryError::Date => t("hrCommon.required"),
            EntryError::Range => t("hrTimeLogging.form.invalidTimeRange"),
            EntryError::Duration => t("hrTimeLogging.form.durationRequired"),
        }
    }
}

/// Minutes an entry logs, validated as the web form does: start/end when both
/// are given in that mode (end must be later the same day), else hours and
/// minutes; at least one minute either way.
pub fn entry_minutes(
    use_start_end: bool,
    start: &str,
    end: &str,
    hours: &str,
    minutes: &str,
) -> Result<i64, EntryError> {
    if use_start_end && !start.is_empty() && !end.is_empty() {
        let (s, e) = (logic::parse_hhmm(start), logic::parse_hhmm(end));
        return match (s, e) {
            (Some(s), Some(e)) if e > s => Ok(e - s),
            (Some(_), Some(_)) => Err(EntryError::Range),
            _ => Err(EntryError::Duration),
        };
    }
    let num = |s: &str| -> Result<i64, EntryError> {
        if s.is_empty() {
            Ok(0)
        } else {
            s.parse::<i64>()
                .ok()
                .filter(|n| *n >= 0)
                .ok_or(EntryError::Duration)
        }
    };
    let total = num(hours)? * 60 + num(minutes)?;
    if total >= 1 {
        Ok(total)
    } else {
        Err(EntryError::Duration)
    }
}

// ---- Timer -------------------------------------------------------------------------

#[derive(Clone)]
struct TimerState {
    started: jiff::Timestamp,
    description: String,
}

// Per business, so a timer never follows the user into another tenant. Lives
// for the app session, like the web's tab-scoped storage.
static TIMERS: Mutex<Option<HashMap<Option<i64>, TimerState>>> = Mutex::new(None);

fn timer_get(business: Option<i64>) -> Option<TimerState> {
    TIMERS
        .lock()
        .as_ref()
        .and_then(|m| m.get(&business).cloned())
}

fn timer_set(business: Option<i64>, state: Option<TimerState>) {
    let mut guard = TIMERS.lock();
    let map = guard.get_or_insert_with(HashMap::new);
    match state {
        Some(s) => {
            map.insert(business, s);
        }
        None => {
            map.remove(&business);
        }
    }
}

// ---- Form --------------------------------------------------------------------------

struct EntryForm {
    date: Entity<InputState>,
    use_start_end: bool,
    start: Entity<InputState>,
    end: Entity<InputState>,
    hours: Entity<InputState>,
    minutes: Entity<InputState>,
    description: Entity<TextareaState>,
    billable: bool,
    source: &'static str,
    error: Option<EntryError>,
}

impl EntryForm {
    fn new(
        prefill_minutes: Option<i64>,
        description: &str,
        source: &'static str,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let (h, m) = prefill_minutes
            .map(|p| ((p / 60).to_string(), (p % 60).to_string()))
            .unwrap_or_default();
        let hours = ui::input_with(window, cx, h);
        let minutes = ui::input_with(window, cx, m);
        hours.update(cx, |s, cx| s.set_placeholder("0", window, cx));
        minutes.update(cx, |s, cx| s.set_placeholder("0", window, cx));
        Self {
            date: ui::input_with(window, cx, logic::iso(format::today())),
            use_start_end: false,
            start: ui::input(window, cx, "09:00"),
            end: ui::input(window, cx, "17:00"),
            hours,
            minutes,
            description: ui::textarea(window, cx, description.to_string()),
            billable: false,
            source,
            error: None,
        }
    }
}

pub struct TimeLogging {
    employee: Loadable<i64>,
    entries: Loadable<Vec<TimeEntryPayload>>,
    week_start: jiff::civil::Date,
    form: Option<EntryForm>,
    saving: bool,
    timer_desc: Entity<InputState>,
    business: Option<i64>,
    _employee: Option<Task<()>>,
    _entries: Option<Task<()>>,
    _action: Option<Task<()>>,
    _tick: Option<Task<()>>,
}

impl TimeLogging {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let business = client(cx).pinned_business_id();
        let mut this = Self {
            employee: Loadable::Idle,
            entries: Loadable::Idle,
            week_start: logic::week_start(format::today()),
            form: None,
            saving: false,
            timer_desc: ui::input(window, cx, t("hrTimeLogging.timerDescription")),
            business,
            _employee: None,
            _entries: None,
            _action: None,
            _tick: None,
        };
        this.load_employee(cx);
        if timer_get(business).is_some() {
            this.start_ticker(cx);
        }
        this
    }

    fn load_employee(&mut self, cx: &mut Context<Self>) {
        self.employee = Loadable::Loading;
        self._employee = Some(spawn_api(cx, api::my_employee_id, |this, r, cx| {
            this.employee = r.into();
            if this.employee.ready().is_some() {
                this.load(cx);
            }
        }));
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(&employee) = self.employee.ready() else {
            return;
        };
        if !matches!(self.entries, Loadable::Ready(_)) {
            self.entries = Loadable::Loading;
        }
        let date = logic::iso(self.week_start);
        self._entries = Some(spawn_api(
            cx,
            move |c| api::list_time_entries(c, &date, employee),
            |this, r, _| {
                this.entries = r.into();
            },
        ));
    }

    fn start_ticker(&mut self, cx: &mut Context<Self>) {
        self._tick = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }));
    }

    fn start_timer(&mut self, cx: &mut Context<Self>) {
        let description = ui::text(&self.timer_desc, cx);
        timer_set(
            self.business,
            Some(TimerState {
                started: jiff::Timestamp::now(),
                description,
            }),
        );
        self.start_ticker(cx);
        cx.notify();
    }

    fn stop_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._tick = None;
        let Some(state) = timer_get(self.business) else {
            cx.notify();
            return;
        };
        timer_set(self.business, None);
        ui::set_text(&self.timer_desc, "", window, cx);
        let secs = (jiff::Timestamp::now() - state.started).get_seconds();
        self.form = Some(EntryForm::new(
            Some(timer_minutes(secs)),
            &state.description,
            "timer",
            window,
            cx,
        ));
        cx.notify();
    }

    fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = Some(EntryForm::new(None, "", "manual", window, cx));
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(employee) = self.employee.ready().copied() else {
            return;
        };
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let date = ui::text(&form.date, cx);
        if logic::parse_date(&date).is_none() {
            form.error = Some(EntryError::Date);
            cx.notify();
            return;
        }
        let (start, end) = (ui::text(&form.start, cx), ui::text(&form.end, cx));
        let minutes = match entry_minutes(
            form.use_start_end,
            &start,
            &end,
            &ui::text(&form.hours, cx),
            &ui::text(&form.minutes, cx),
        ) {
            Ok(m) => m,
            Err(e) => {
                form.error = Some(e);
                cx.notify();
                return;
            }
        };
        form.error = None;
        let req = CreateTimeEntryRequest {
            date,
            description: ui::area_text(&form.description, cx),
            duration_minutes: minutes as i32,
            employee_id: employee.into(),
            start_time: form.use_start_end.then_some(start),
            end_time: form.use_start_end.then_some(end),
            is_billable: form.billable,
            source: form.source.into(),
            ..Default::default()
        };
        self.saving = true;
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| api::create_time_entry(c, &req),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(()) => {
                        notify::success(window, t("hrTimeLogging.created"), cx);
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
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            t("hrCommon.delete"),
            t("hrTimeLogging.noDescription"),
            true,
            move |window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this._action = Some(spawn_api_in(
                        window,
                        cx,
                        move |c| api::delete_time_entry(c, id),
                        |this, r, window, cx| match r {
                            Ok(()) => {
                                notify::success(window, t("hrTimeLogging.deleted"), cx);
                                this.load(cx);
                            }
                            Err(e) => notify::api_error(window, &e, cx),
                        },
                    ));
                });
            },
        );
    }

    fn render_timer(&self, cx: &mut Context<Self>) -> AnyElement {
        match timer_get(self.business) {
            Some(state) => {
                let secs = (jiff::Timestamp::now() - state.started).get_seconds();
                widgets::card(cx)
                    .border_color(cx.theme().primary)
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_3()
                            .items_center()
                            .child(div().size(px(8.)).rounded_full().bg(cx.theme().danger))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_semibold()
                                            .font_family("monospace")
                                            .child(elapsed_label(secs)),
                                    )
                                    .when(!state.description.is_empty(), |this| {
                                        this.child(
                                            widgets::muted(state.description.clone(), cx)
                                                .truncate(),
                                        )
                                    }),
                            )
                            .child(
                                Button::new("stop-timer")
                                    .danger()
                                    .icon(IconName::Square)
                                    .label(t("hrTimeLogging.stopTimer"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.stop_timer(window, cx)
                                    })),
                            ),
                    )
                    .into_any_element()
            }
            None => widgets::card(cx)
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .child(div().flex_1().min_w_0().child(Input::new(&self.timer_desc)))
                        .child(
                            Button::new("start-timer")
                                .primary()
                                .icon(IconName::Play)
                                .label(t("hrTimeLogging.startTimer"))
                                .on_click(cx.listener(|this, _, _, cx| this.start_timer(cx))),
                        ),
                )
                .into_any_element(),
        }
    }

    fn render_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.form.as_ref()?;
        let error = form.error;
        let range_error =
            (error == Some(EntryError::Range)).then(|| EntryError::Range.message().into());
        let duration_fields = if form.use_start_end {
            h_flex()
                .flex_row_dir(cx)
                .gap_3()
                .child(div().flex_1().child(ui::text_field(
                    t("hrTimeLogging.form.startTime"),
                    &form.start,
                    None,
                    cx,
                )))
                .child(div().flex_1().child(ui::text_field(
                    t("hrTimeLogging.form.endTime"),
                    &form.end,
                    range_error,
                    cx,
                )))
        } else {
            h_flex()
                .flex_row_dir(cx)
                .gap_3()
                .child(div().flex_1().child(ui::text_field(
                    t("hrTimeLogging.form.hours"),
                    &form.hours,
                    None,
                    cx,
                )))
                .child(div().flex_1().child(ui::text_field(
                    t("hrTimeLogging.form.minutes"),
                    &form.minutes,
                    None,
                    cx,
                )))
        };
        let date_error =
            (error == Some(EntryError::Date)).then(|| EntryError::Date.message().into());
        let employee_failed = self.employee.error().is_some();
        Some(
            widgets::readable(480., cx)
                .child(
                    widgets::card(cx)
                        .child(widgets::section_title(t("hrTimeLogging.form.title"), cx))
                        .child(ui::text_field(
                            t("hrTimeLogging.form.date"),
                            &form.date,
                            date_error,
                            cx,
                        ))
                        .child(
                            Checkbox::new("use-start-end")
                                .label(t("hrTimeLogging.form.useStartEnd"))
                                .checked(form.use_start_end)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    if let Some(f) = this.form.as_mut() {
                                        f.use_start_end = *checked;
                                        f.error = None;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(duration_fields)
                        .child(ui::area_field(
                            t("hrTimeLogging.form.description"),
                            &form.description,
                            cx,
                        ))
                        .child(
                            Checkbox::new("billable")
                                .label(t("hrTimeLogging.form.billable"))
                                .checked(form.billable)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    if let Some(f) = this.form.as_mut() {
                                        f.billable = *checked;
                                    }
                                    cx.notify();
                                })),
                        )
                        .when(employee_failed, |this| {
                            this.child(widgets::inline_error(
                                t("hrTimeLogging.form.employeeLookupFailed"),
                                cx,
                            ))
                        })
                        .when(error == Some(EntryError::Duration), |this| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().danger)
                                    .child(EntryError::Duration.message()),
                            )
                        })
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .justify_end()
                                .gap_2()
                                .child(
                                    Button::new("entry-cancel")
                                        .ghost()
                                        .label(t("hrCommon.cancel"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.form = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("entry-save")
                                        .primary()
                                        .label(t("hrCommon.save"))
                                        .loading(self.saving)
                                        .disabled(self.saving || self.employee.ready().is_none())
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

    fn render_entries(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Loadable::Failed(_) = &self.employee {
            return widgets::empty_state(
                IconName::Clock,
                t("hrTimeLogging.employeeLookupFailed"),
                Some(t("hrErrors.unauthorized").into()),
                Some(
                    Button::new("retry-employee")
                        .outline()
                        .small()
                        .label(t("hrCommon.retry"))
                        .on_click(cx.listener(|this, _, _, cx| this.load_employee(cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element();
        }
        let entries = match &self.entries {
            Loadable::Ready(e) => e,
            Loadable::Failed(e) => {
                return widgets::error_state(e, cx.listener(|this, _, _, cx| this.load(cx)), cx)
                    .into_any_element()
            }
            _ => return widgets::loading_state(cx).into_any_element(),
        };
        if entries.is_empty() {
            return widgets::empty_state(
                IconName::Clock,
                t("hrTimeLogging.emptyTitle"),
                Some(t("hrTimeLogging.emptyDescription").into()),
                Some(
                    Button::new("empty-add")
                        .outline()
                        .small()
                        .label(t("hrTimeLogging.addEntry"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element();
        }
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        v_flex()
            .gap_3()
            .children(
                group_by_date(entries)
                    .into_iter()
                    .map(|(date, rows, total)| {
                        let items = rows.into_iter().enumerate().map(|(i, e)| {
                            let id = e.id.get();
                            let times = match (&e.start_time, &e.end_time) {
                                (Some(s), Some(f)) if !s.is_empty() && !f.is_empty() => {
                                    Some(format!("{s} – {f}"))
                                }
                                _ => None,
                            };
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_3()
                                .items_center()
                                .px_4()
                                .py_2()
                                .when(i > 0, |d| d.border_t_1().border_color(border))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_medium()
                                                .truncate()
                                                .text_start(cx)
                                                .child(if e.description.is_empty() {
                                                    t("hrTimeLogging.noDescription")
                                                } else {
                                                    e.description.clone()
                                                }),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_row_dir(cx)
                                                .gap_2()
                                                .items_center()
                                                .text_xs()
                                                .text_color(muted)
                                                .children(times)
                                                .when(e.is_billable, |d| {
                                                    d.child(widgets::status_tag(
                                                        t("hrTimeLogging.billable"),
                                                        Tone::Success,
                                                    ))
                                                })
                                                .child(ui::status_tag(
                                                    "hrTimeLogging.statuses",
                                                    &e.status,
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .child(duration(e.duration_minutes as i64)),
                                )
                                .when(e.status == "draft", |d| {
                                    d.child(
                                        Button::new(SharedString::from(format!("del-{id}")))
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::Trash)
                                            .accessibility_label(t("hrCommon.delete"))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.delete(id, window, cx)
                                            })),
                                    )
                                })
                        });
                        v_flex()
                            .gap_1()
                            .child(
                                h_flex()
                                    .flex_row_dir(cx)
                                    .justify_between()
                                    .px_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(muted)
                                            .child(format::date(&date)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(cx.theme().primary)
                                            .child(duration(total)),
                                    ),
                            )
                            .child(widgets::card(cx).p_0().gap_0().children(items))
                    }),
            )
            .into_any_element()
    }
}

impl Render for TimeLogging {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let end = logic::add_days(self.week_start, 6);
        let total = self.entries.ready().map(|e| total_minutes(e)).unwrap_or(0);
        let subtitle = t_args(
            "hrTimeLogging.subtitle",
            &[
                ("start", &logic::iso(self.week_start)),
                ("end", &logic::iso(end)),
                ("total", &duration(total)),
            ],
        );
        let add = ui::primary_button("add-entry", t("hrTimeLogging.addEntry"), IconName::Plus)
            .disabled(self.form.is_some())
            .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)));
        let timer = self.render_timer(cx);
        let form = self.render_form(cx);
        let entries = self.render_entries(cx);
        widgets::page(
            "hr-time-logging",
            widgets::page_header(
                t("hrTimeLogging.title"),
                Some(subtitle.into()),
                vec![add.into_any_element()],
                cx,
            ),
            v_flex().gap_4().child(timer).children(form).child(entries),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{entry_minutes, EntryError};

    #[test]
    fn start_end_mode_needs_a_later_end() {
        assert_eq!(entry_minutes(true, "09:00", "17:30", "", ""), Ok(510));
        assert_eq!(
            entry_minutes(true, "17:00", "09:00", "", ""),
            Err(EntryError::Range)
        );
        assert_eq!(
            entry_minutes(true, "09:00", "09:00", "", ""),
            Err(EntryError::Range)
        );
        assert_eq!(
            entry_minutes(true, "9am", "17:00", "", ""),
            Err(EntryError::Duration)
        );
    }

    #[test]
    fn hours_and_minutes_mode() {
        assert_eq!(entry_minutes(false, "", "", "1", "30"), Ok(90));
        assert_eq!(entry_minutes(false, "", "", "", "5"), Ok(5));
        assert_eq!(
            entry_minutes(false, "", "", "", ""),
            Err(EntryError::Duration)
        );
        assert_eq!(
            entry_minutes(false, "", "", "-1", "0"),
            Err(EntryError::Duration)
        );
        assert_eq!(
            entry_minutes(false, "", "", "x", "0"),
            Err(EntryError::Duration)
        );
        // Start/end mode with a blank side falls back to hours and minutes.
        assert_eq!(entry_minutes(true, "09:00", "", "2", "0"), Ok(120));
    }
}
