//! `/hr/attendance`: the clock-in widget (app, PIN, breaks) and history.

use super::{duration, unix_time};
use crate::api::time::{self as api, BreakLog, Location};
use crate::config;
use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    table::TableState,
};
use rtylr_api::contracts::hr::attendance::v1::AttendanceRecordPayload;
use rtylr_ui::prelude::*;

const PIN_MIN: usize = 4;
const PIN_MAX: usize = 6;

pub fn is_open(r: &AttendanceRecordPayload) -> bool {
    r.clock_out_at.is_none_or(|v| v.get() <= 0)
}

pub fn active_record(records: &[AttendanceRecordPayload]) -> Option<&AttendanceRecordPayload> {
    records.iter().find(|r| is_open(r))
}

/// The open break that belongs to the clocked-in employee (or any open one
/// when the record carries no employee id), as the web matches it.
pub fn active_break(breaks: &[BreakLog], employee_id: i64) -> Option<&BreakLog> {
    breaks.iter().find(|b| {
        b.is_open() && (employee_id <= 0 || b.employee_id == 0 || b.employee_id == employee_id)
    })
}

pub fn pin_push(pin: &str, digit: char) -> String {
    if pin.len() < PIN_MAX && digit.is_ascii_digit() {
        format!("{pin}{digit}")
    } else {
        pin.to_string()
    }
}

pub fn pin_valid(pin: &str) -> bool {
    (PIN_MIN..=PIN_MAX).contains(&pin.len()) && pin.chars().all(|c| c.is_ascii_digit())
}

/// The location clock-in uses: the default one, else the first.
pub fn clock_location(locations: &[Location]) -> Option<&Location> {
    locations
        .iter()
        .find(|l| l.is_default)
        .or_else(|| locations.first())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PinMode {
    ClockIn,
    Set,
    Confirm,
}

struct PinPad {
    mode: PinMode,
    pin: String,
    first: String,
    error: Option<String>,
}

pub struct Attendance {
    records: Loadable<Vec<AttendanceRecordPayload>>,
    locations: Loadable<Vec<Location>>,
    breaks: Loadable<Vec<BreakLog>>,
    busy: bool,
    pad: Option<PinPad>,
    table: Entity<TableState<RecordTable<AttendanceRecordPayload>>>,
    _records: Option<Task<()>>,
    _locations: Option<Task<()>>,
    _breaks: Option<Task<()>>,
    _action: Option<Task<()>>,
}

impl Attendance {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let columns = vec![
            ColumnDef::new(
                "date",
                t("hrAttendance.table.date"),
                |r: &AttendanceRecordPayload| format::date(&r.date).into(),
            )
            .width(150.)
            .sortable(|a, b| a.date.cmp(&b.date)),
            ColumnDef::new(
                "in",
                t("hrAttendance.table.clockIn"),
                |r: &AttendanceRecordPayload| unix_time(r.clock_in_at.get()).into(),
            )
            .width(190.)
            .view(|r, _, cx| {
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .child(unix_time(r.clock_in_at.get()))
                    .when(r.is_late, |this| {
                        this.child(widgets::status_tag(
                            t_args(
                                "hrAttendance.late",
                                &[("minutes", &r.late_minutes.to_string())],
                            ),
                            Tone::Danger,
                        ))
                    })
                    .into_any_element()
            }),
            ColumnDef::new(
                "out",
                t("hrAttendance.table.clockOut"),
                |r: &AttendanceRecordPayload| {
                    r.clock_out_at
                        .map(|v| unix_time(v.get()))
                        .unwrap_or_else(|| "—".into())
                        .into()
                },
            )
            .width(130.),
            ColumnDef::new(
                "duration",
                t("hrAttendance.table.duration"),
                |r: &AttendanceRecordPayload| {
                    r.duration_minutes
                        .filter(|m| *m > 0)
                        .map(|m| duration(m as i64))
                        .unwrap_or_else(|| "—".into())
                        .into()
                },
            )
            .width(120.)
            .end(),
            ColumnDef::new(
                "method",
                t("hrAttendance.table.method"),
                |r: &AttendanceRecordPayload| {
                    ui::status_label("hrAttendance.methods", &r.clock_in_method).into()
                },
            )
            .width(120.),
            ColumnDef::new(
                "status",
                t("hrAttendance.table.status"),
                |r: &AttendanceRecordPayload| {
                    ui::status_label("hrAttendance.statuses", &r.status).into()
                },
            )
            .width(130.)
            .view(|r, _, _| ui::status_tag("hrAttendance.statuses", &r.status)),
        ];
        let table = record_table(columns, vec![], t("hrAttendance.emptyTitle"), window, cx);
        let mut this = Self {
            records: Loadable::Idle,
            locations: Loadable::Idle,
            breaks: Loadable::Idle,
            busy: false,
            pad: None,
            table,
            _records: None,
            _locations: None,
            _breaks: None,
            _action: None,
        };
        this.load(cx);
        this.load_locations(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.records, Loadable::Ready(_)) {
            self.records = Loadable::Loading;
        }
        self._records = Some(spawn_api(cx, api::list_attendance, |this, r, cx| {
            this.records = r.into();
            let rows = this.records.ready().cloned().unwrap_or_default();
            let clocked_in = active_record(&rows).is_some();
            set_rows(&this.table, rows, cx);
            if clocked_in {
                this.load_breaks(cx);
            }
        }));
    }

    fn load_locations(&mut self, cx: &mut Context<Self>) {
        self.locations = Loadable::Loading;
        self._locations = Some(spawn_api(cx, api::list_locations, |this, r, _| {
            this.locations = r.into()
        }));
    }

    fn load_breaks(&mut self, cx: &mut Context<Self>) {
        self._breaks = Some(spawn_api(cx, api::list_breaks, |this, r, _| {
            this.breaks = r.into()
        }));
    }

    fn location_id(&self) -> Option<i64> {
        self.locations
            .ready()
            .and_then(|l| clock_location(l))
            .map(|l| l.id)
    }

    fn run(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        call: impl FnOnce(&rtylr_api::Client) -> Result<(), ApiError> + Send + 'static,
        ok: &'static str,
        then: fn(&mut Self, &mut Context<Self>),
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self._action = Some(spawn_api_in(
            window,
            cx,
            call,
            move |this, r, window, cx| {
                this.busy = false;
                match r {
                    Ok(()) => {
                        notify::success(window, t(ok), cx);
                        then(this, cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn clock_in(
        &mut self,
        method: &'static str,
        pin: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let location = self.location_id();
        self.run(
            window,
            cx,
            move |c| api::clock_in(c, method, location, pin),
            "hrAttendance.clockedIn",
            |this, cx| {
                this.pad = None;
                this.load(cx);
            },
        );
    }

    fn clock_out(&mut self, record_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |c| api::clock_out(c, record_id),
            "hrAttendance.clockedOut",
            |this, cx| {
                this.breaks = Loadable::Idle;
                this.load(cx);
            },
        );
    }

    fn toggle_break(&mut self, open: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        match open {
            Some(id) => self.run(
                window,
                cx,
                move |c| api::end_break(c, id),
                "hrOperations.toasts.breakEnded",
                |this, cx| this.load_breaks(cx),
            ),
            None => self.run(
                window,
                cx,
                |c| api::start_break(c, 0, "", "Lunch"),
                "hrOperations.toasts.breakStarted",
                |this, cx| this.load_breaks(cx),
            ),
        }
    }

    fn open_pad(&mut self, mode: PinMode, cx: &mut Context<Self>) {
        self.pad = Some(PinPad {
            mode,
            pin: String::new(),
            first: String::new(),
            error: None,
        });
        cx.notify();
    }

    fn submit_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pad) = self.pad.as_mut() else { return };
        if !pin_valid(&pad.pin) {
            pad.error = Some(t("hrAttendance.pinModal.pinLength"));
            cx.notify();
            return;
        }
        let pin = std::mem::take(&mut pad.pin);
        match pad.mode {
            PinMode::ClockIn => self.clock_in("pin", Some(pin), window, cx),
            PinMode::Set => {
                pad.first = pin;
                pad.error = None;
                pad.mode = PinMode::Confirm;
                cx.notify();
            }
            PinMode::Confirm => {
                if pin != pad.first {
                    pad.error = Some(t("hrAttendance.pinModal.pinMismatch"));
                    cx.notify();
                    return;
                }
                let user_id = user(cx).map(|u| u.id.get()).unwrap_or(0);
                self.run(
                    window,
                    cx,
                    move |c| api::set_pin(c, user_id, &pin),
                    "hrAttendance.pinModal.pinSaved",
                    |this, cx| {
                        this.pad = None;
                        cx.notify();
                    },
                );
            }
        }
    }

    fn render_pad(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pad = self.pad.as_ref()?;
        let (title, subtitle) = match pad.mode {
            PinMode::ClockIn => (
                "hrAttendance.pinModal.title",
                "hrAttendance.pinModal.subtitle",
            ),
            PinMode::Set => (
                "hrAttendance.pinModal.setTitle",
                "hrAttendance.pinModal.setSubtitle",
            ),
            PinMode::Confirm => (
                "hrAttendance.pinModal.confirmTitle",
                "hrAttendance.pinModal.confirmSubtitle",
            ),
        };
        let submit = if pad.mode == PinMode::ClockIn {
            "hrAttendance.pinModal.submit"
        } else {
            "hrAttendance.pinModal.savePin"
        };
        let filled = pad.pin.len();
        let accent = cx.theme().primary;
        let border = cx.theme().border;
        let dots = h_flex()
            .gap_2()
            .justify_center()
            .children((0..PIN_MAX).map(|i| {
                div()
                    .size(px(14.))
                    .rounded_full()
                    .border_2()
                    .border_color(if i < filled { accent } else { border })
                    .when(i < filled, |d| d.bg(accent))
            }));
        let key = |label: &'static str, cx: &mut Context<Self>| {
            Button::new(SharedString::from(format!("pin-{label}")))
                .outline()
                .w(px(64.))
                .h(px(44.))
                .label(label)
                .disabled(self.busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.pad.as_mut() {
                        p.pin = label
                            .chars()
                            .next()
                            .map(|d| pin_push(&p.pin, d))
                            .unwrap_or_default();
                        cx.notify();
                    }
                }))
        };
        let rows = [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"]];
        let mut grid = v_flex().gap_2().items_center();
        for row in rows {
            grid = grid.child(h_flex().gap_2().children(row.map(|d| key(d, cx))));
        }
        grid = grid.child(
            h_flex()
                .gap_2()
                .child(
                    Button::new("pin-back")
                        .ghost()
                        .w(px(64.))
                        .h(px(44.))
                        .icon(IconName::Delete)
                        .accessibility_label(t("hrCommon.delete"))
                        .disabled(self.busy || filled == 0)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = this.pad.as_mut() {
                                p.pin.pop();
                                cx.notify();
                            }
                        })),
                )
                .child(key("0", cx))
                .child(div().w(px(64.))),
        );
        Some(
            widgets::card(cx)
                .max_w(px(360.))
                .items_center()
                .child(widgets::section_title(t(title), cx))
                .child(widgets::muted(t(subtitle), cx))
                .child(dots)
                .when_some(pad.error.clone(), |this, e| {
                    this.child(div().text_xs().text_color(cx.theme().danger).child(e))
                })
                .child(grid)
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .child(
                            Button::new("pin-cancel")
                                .ghost()
                                .label(t("hrCommon.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pad = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("pin-submit")
                                .primary()
                                .label(t(submit))
                                .loading(self.busy)
                                .disabled(!pin_valid(&pad.pin) || self.busy)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.submit_pin(window, cx)),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_widget(&self, cx: &mut Context<Self>) -> AnyElement {
        let records = self.records.ready().map(Vec::as_slice).unwrap_or(&[]);
        let active = active_record(records).cloned();
        let employee_id = active.as_ref().map(|r| r.employee_id.get()).unwrap_or(0);
        let open_break = self
            .breaks
            .ready()
            .and_then(|b| active_break(b, employee_id))
            .map(|b| b.id);
        let (status, tone) = if open_break.is_some() {
            ("hrAttendance.clockWidget.onBreak", Tone::Warning)
        } else if active.is_some() {
            ("hrAttendance.clockWidget.clockedIn", Tone::Success)
        } else {
            ("hrAttendance.clockWidget.clockedOut", Tone::Neutral)
        };
        let header = h_flex()
            .flex_row_dir(cx)
            .justify_between()
            .items_center()
            .child(widgets::section_title(
                t("hrAttendance.clockWidget.title"),
                cx,
            ))
            .child(widgets::status_tag(t(status), tone));

        let body = if let Some(rec) = active {
            let rec_id = rec.id.get();
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .child(widgets::muted(
                            t_args(
                                "hrAttendance.clockWidget.since",
                                &[("time", &unix_time(rec.clock_in_at.get()))],
                            ),
                            cx,
                        ))
                        .when(rec.is_late, |this| {
                            this.child(widgets::status_tag(
                                t_args(
                                    "hrAttendance.late",
                                    &[("minutes", &rec.late_minutes.to_string())],
                                ),
                                Tone::Danger,
                            ))
                        }),
                )
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new("break")
                                .outline()
                                .icon(IconName::Coffee)
                                .label(t(if open_break.is_some() {
                                    "hrAttendance.clockWidget.endBreakBtn"
                                } else {
                                    "hrAttendance.clockWidget.startBreakBtn"
                                }))
                                .disabled(self.busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.toggle_break(open_break, window, cx)
                                })),
                        )
                        .child(
                            Button::new("clock-out")
                                .danger()
                                .icon(IconName::LogOut)
                                .label(t("hrAttendance.clockWidget.clockOutBtn"))
                                .disabled(self.busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.clock_out(rec_id, window, cx)
                                })),
                        ),
                )
                .into_any_element()
        } else {
            let methods = config::cached()
                .map(|c| c.clock_in_methods)
                .unwrap_or_default();
            let enabled = |m: &str| {
                if methods.is_empty() {
                    m == "app"
                } else {
                    methods.iter().any(|x| x == m)
                }
            };
            let locations_unavailable = !matches!(self.locations, Loadable::Ready(_));
            let disabled = self.busy || locations_unavailable;
            let mut buttons: Vec<AnyElement> = vec![];
            if enabled("app") {
                buttons.push(
                    Button::new("clock-in-app")
                        .primary()
                        .icon(IconName::LogIn)
                        .label(t("hrAttendance.clockWidget.clockInApp"))
                        .disabled(disabled)
                        .on_click(
                            cx.listener(|this, _, window, cx| {
                                this.clock_in("app", None, window, cx)
                            }),
                        )
                        .into_any_element(),
                );
            }
            if enabled("qr") {
                buttons.push(
                    Button::new("clock-in-qr")
                        .outline()
                        .icon(IconName::QrCode)
                        .label(t("hrAttendance.clockWidget.clockInQR"))
                        .on_click(|_, window, cx| {
                            notify::info(window, t("hrAttendance.qrComingSoon"), cx)
                        })
                        .into_any_element(),
                );
            }
            if enabled("pin") {
                buttons.push(
                    Button::new("clock-in-pin")
                        .outline()
                        .icon(IconName::KeyRound)
                        .label(t("hrAttendance.clockWidget.clockInPin"))
                        .disabled(disabled)
                        .on_click(cx.listener(|this, _, _, cx| this.open_pad(PinMode::ClockIn, cx)))
                        .into_any_element(),
                );
            }
            if enabled("gps") {
                // The desktop app has no location service to read coordinates from.
                buttons.push(
                    Button::new("clock-in-gps")
                        .outline()
                        .icon(IconName::MapPin)
                        .label(t("hrAttendance.clockWidget.clockInGps"))
                        .disabled(disabled)
                        .on_click(|_, window, cx| {
                            notify::error(window, t("hrAttendance.gps.locationUnavailable"), cx)
                        })
                        .into_any_element(),
                );
            }
            let note = match &self.locations {
                Loadable::Failed(_) => Some(
                    div()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child(t("hrAttendance.clockWidget.locationsLoadFailed")),
                ),
                Loadable::Idle | Loadable::Loading => Some(widgets::muted(
                    t("hrAttendance.clockWidget.loadingLocations"),
                    cx,
                )),
                Loadable::Ready(_) => None,
            };
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .gap_2()
                        .children(buttons),
                )
                .children(note)
                .when(enabled("pin"), |this| {
                    this.child(
                        div().child(
                            Button::new("set-pin")
                                .ghost()
                                .small()
                                .icon(IconName::Settings)
                                .label(t("hrAttendance.pinModal.setPin"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.open_pad(PinMode::Set, cx)),
                                ),
                        ),
                    )
                })
                .into_any_element()
        };
        widgets::card(cx)
            .child(header)
            .child(body)
            .into_any_element()
    }
}

impl Render for Attendance {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let widget = self.render_widget(cx);
        let pad = self.render_pad(cx);
        let shown = self.table.read(cx).delegate().rows().len();
        let history = match &self.records {
            Loadable::Ready(_) if shown == 0 => widgets::empty_state(
                IconName::CalendarCheck,
                t("hrAttendance.emptyTitle"),
                Some(t("hrAttendance.emptyDescription").into()),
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
            Loadable::Ready(_) => div()
                .w_full()
                .h(ui::table_height(shown))
                .child(table_view(&self.table))
                .into_any_element(),
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        widgets::page(
            "hr-attendance",
            widgets::page_header(
                t("hrAttendance.title"),
                Some(t("hrAttendance.subtitle").into()),
                vec![],
                cx,
            ),
            v_flex()
                .gap_4()
                .child(widget)
                .children(pad)
                .child(widgets::section_title(t("hrAttendance.history"), cx))
                .child(history),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{active_break, active_record, clock_location, pin_push, pin_valid};
    use crate::api::time::{BreakLog, Location};
    use rtylr_api::contracts::hr::attendance::v1::AttendanceRecordPayload;
    use rtylr_api::Int64;

    fn brk(id: i64, employee: i64, end: &str) -> BreakLog {
        BreakLog {
            id,
            employee_id: employee,
            staff_id: 0,
            staff_name: String::new(),
            start: "x".into(),
            end: end.into(),
            duration_min: None,
            kind: "Lunch".into(),
        }
    }

    #[test]
    fn open_record_and_break_matching() {
        let closed = AttendanceRecordPayload {
            id: Int64(1),
            clock_out_at: Some(Int64(10)),
            ..Default::default()
        };
        let open = AttendanceRecordPayload {
            id: Int64(2),
            clock_out_at: None,
            ..Default::default()
        };
        assert_eq!(
            active_record(&[closed.clone(), open]).map(|r| r.id.get()),
            Some(2)
        );
        assert!(active_record(&[closed]).is_none());
        let breaks = [brk(1, 9, ""), brk(2, 7, ""), brk(3, 7, "done")];
        assert_eq!(active_break(&breaks, 7).map(|b| b.id), Some(2));
        assert_eq!(active_break(&breaks, 0).map(|b| b.id), Some(1));
        assert!(active_break(&[brk(3, 7, "done")], 7).is_none());
    }

    #[test]
    fn pins_are_four_to_six_digits() {
        let mut pin = String::new();
        for d in "12345678".chars() {
            pin = pin_push(&pin, d);
        }
        assert_eq!(pin, "123456");
        assert!(pin_valid("1234"));
        assert!(!pin_valid("123"));
        assert!(!pin_valid("12a4"));
        assert_eq!(pin_push("12", 'x'), "12");
    }

    #[test]
    fn clocks_in_at_the_default_location() {
        let locs = vec![
            Location {
                id: 1,
                name: "A".into(),
                is_default: false,
            },
            Location {
                id: 2,
                name: "B".into(),
                is_default: true,
            },
        ];
        assert_eq!(clock_location(&locs).map(|l| l.id), Some(2));
        assert_eq!(clock_location(&locs[..1]).map(|l| l.id), Some(1));
        assert!(clock_location(&[]).is_none());
    }
}
