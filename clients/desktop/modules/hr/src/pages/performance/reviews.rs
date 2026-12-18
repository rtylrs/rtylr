//! `/hr/reviews`, `/hr/reviews/new` and `/hr/one-on-ones`.

use super::{card_grid, date_field, date_picker, picked_date, star_input, stars};
use crate::api::performance::{
    self as api, NewReview, OneOnOne, Person, Review, ONE_ON_ONE_MINUTES,
};
use crate::ui::{self, Choice, ChoiceState};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{
    button::Button,
    date_picker::DatePickerState,
    input::{InputState, TextareaState},
};
use rtylr_ui::prelude::*;

/// "Q4 2026" for the quarter containing `d`, the form's default period.
pub fn quarter_label(d: jiff::civil::Date) -> String {
    format!("Q{} {}", (d.month() - 1) / 3 + 1, d.year())
}

/// Local `YYYY-MM-DD` + `HH:MM` → an RFC 3339 instant.
pub fn schedule_instant(date: &str, time: &str) -> Option<String> {
    let d = crate::logic::parse_date(date)?;
    let minutes = crate::logic::parse_hhmm(time)?;
    let dt = d.at((minutes / 60) as i8, (minutes % 60) as i8, 0, 0);
    let zoned = dt.to_zoned(jiff::tz::TimeZone::system()).ok()?;
    Some(zoned.timestamp().to_string())
}

fn people_choices(people: &[Person]) -> Vec<Choice> {
    people
        .iter()
        .map(|p| Choice::new(p.id.to_string(), ui::or_dash(&p.name)))
        .collect()
}

fn picked_id(state: &Entity<ChoiceState>, cx: &App) -> Option<i64> {
    ui::selected(state, cx)
        .and_then(|v| v.parse().ok())
        .filter(|id: &i64| *id > 0)
}

// ---- Reviews list ----------------------------------------------------------------

pub struct Reviews {
    data: Loadable<Vec<Review>>,
    _task: Option<Task<()>>,
}

impl Reviews {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            data: Loadable::Idle,
            _task: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(cx, api::list_reviews, |this, r, _| {
            this.data = r.into()
        }));
    }

    fn card(r: &Review, cx: &App) -> AnyElement {
        let score = |key: &str, v: f64| {
            h_flex()
                .flex_row_dir(cx)
                .gap_1()
                .text_xs()
                .child(widgets::muted(t(key), cx).text_xs())
                .child(
                    div()
                        .font_semibold()
                        .child(format!("{}/5", v.round() as i64)),
                )
        };
        widgets::card(cx)
            .w(px(300.))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .items_start()
                    .gap_2()
                    .child(
                        v_flex()
                            .child(
                                div()
                                    .font_semibold()
                                    .text_start(cx)
                                    .child(ui::or_dash(&r.staff)),
                            )
                            .child(
                                widgets::muted(
                                    format!("{} • {}", r.period, ui::or_dash(&r.reviewer)),
                                    cx,
                                )
                                .text_xs(),
                            ),
                    )
                    .child(ui::status_tag("hrPerformance.statuses", r.status)),
            )
            .child(stars(r.overall, cx))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_3()
                    .child(score("hrReviews.page.goals", r.goals))
                    .child(score("hrReviews.page.values", r.values))
                    .child(score("hrReviews.page.skills", r.skills)),
            )
            .when(!r.notes.is_empty(), |c| {
                c.child(widgets::muted(format!("“{}”", r.notes), cx).italic())
            })
            .into_any_element()
    }
}

impl Render for Reviews {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let new = ui::primary_button("new-review", t("hrReviews.page.newReview"), IconName::Plus)
            .on_click(|_, _, cx| navigate("/hr/reviews/new", cx));
        let body = match &self.data {
            Loadable::Ready(rows) if rows.is_empty() => widgets::empty_state(
                IconName::ClipboardList,
                t("hrReviews.emptyTitle"),
                Some(t("hrReviews.emptyDescription").into()),
                Some(
                    Button::new("empty-new")
                        .outline()
                        .small()
                        .label(t("hrReviews.newReview"))
                        .on_click(|_, _, cx| navigate("/hr/reviews/new", cx))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element(),
            Loadable::Ready(rows) => {
                card_grid(rows.iter().map(|r| Self::card(r, cx)).collect(), cx)
            }
            other => {
                let retry = cx.listener(|this, _, _, cx| this.load(cx));
                widgets::loadable(other, retry, |_| div().into_any_element(), cx)
            }
        };
        widgets::page(
            "hr-reviews",
            widgets::page_header(
                t("hrReviews.page.title"),
                Some(t("hrReviews.page.subtitle").into()),
                vec![new.into_any_element()],
                cx,
            ),
            body,
        )
    }
}

// ---- New review --------------------------------------------------------------------

pub struct ReviewNew {
    staff: Loadable<Vec<Person>>,
    employee: Entity<ChoiceState>,
    reviewer: Entity<ChoiceState>,
    period: Entity<InputState>,
    notes: Entity<TextareaState>,
    goals: u8,
    values: u8,
    skills: u8,
    error: Option<SharedString>,
    saving: bool,
    _task: Option<Task<()>>,
}

impl ReviewNew {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let default_period = quarter_label(format::today());
        let period = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t("hrReviews.periodPlaceholder"))
                .default_value(default_period)
        });
        let mut this = Self {
            staff: Loadable::Idle,
            employee: ui::select(vec![], None, window, cx),
            reviewer: ui::select(vec![], None, window, cx),
            period,
            notes: ui::textarea(window, cx, ""),
            goals: 4,
            values: 4,
            skills: 4,
            error: None,
            saving: false,
            _task: None,
        };
        this.load(window, cx);
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.staff = Loadable::Loading;
        self._task = Some(spawn_api_in(
            window,
            cx,
            api::staff,
            |this, r, window, cx| {
                if let Ok(people) = &r {
                    ui::set_choices(&this.employee, people_choices(people), None, window, cx);
                    ui::set_choices(&this.reviewer, people_choices(people), None, window, cx);
                }
                this.staff = r.into();
            },
        ));
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(staff_id), Some(reviewer_id)) =
            (picked_id(&self.employee, cx), picked_id(&self.reviewer, cx))
        else {
            self.error = Some(t("hrReviews.errorPickBoth").into());
            notify::error(window, t("hrReviews.errorPickBoth"), cx);
            return;
        };
        self.error = None;
        self.saving = true;
        let review = NewReview {
            staff_id,
            reviewer_id,
            period: ui::text(&self.period, cx),
            goals: self.goals,
            values: self.values,
            skills: self.skills,
            notes: ui::area_text(&self.notes, cx),
        };
        self._task = Some(spawn_api_in(
            window,
            cx,
            move |c| api::create_review(c, &review),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(()) => {
                        notify::success(window, t("hrReviews.created"), cx);
                        navigate("/hr/reviews", cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }
}

impl Render for ReviewNew {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overall = api::overall_rating(self.goals, self.values, self.skills);
        let form = match &self.staff {
            Loadable::Ready(_) => {
                let rating = |label: &str, el: AnyElement, cx: &App| {
                    v_flex()
                        .gap_1()
                        .flex_1()
                        .min_w(px(140.))
                        .child(div().text_sm().font_medium().text_start(cx).child(t(label)))
                        .child(el)
                };
                let goals = star_input("goals", self.goals, cx, |v: &mut Self, n| v.goals = n);
                let values = star_input("values", self.values, cx, |v: &mut Self, n| v.values = n);
                let skills = star_input("skills", self.skills, cx, |v: &mut Self, n| v.skills = n);
                widgets::card(cx)
                    .gap_4()
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .gap_3()
                            .child(div().flex_1().min_w(px(220.)).child(ui::select_field(
                                t("hrReviews.employee"),
                                &self.employee,
                                self.error.clone(),
                                cx,
                            )))
                            .child(div().flex_1().min_w(px(220.)).child(ui::select_field(
                                t("hrReviews.reviewer"),
                                &self.reviewer,
                                None,
                                cx,
                            ))),
                    )
                    .child(ui::text_field(
                        t("hrReviews.period"),
                        &self.period,
                        None,
                        cx,
                    ))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .gap_3()
                            .child(rating("hrReviews.goals", goals, cx))
                            .child(rating("hrReviews.values", values, cx))
                            .child(rating("hrReviews.skills", skills, cx)),
                    )
                    .child(ui::area_field(t("hrReviews.notes"), &self.notes, cx))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .justify_between()
                            .p_2()
                            .rounded_md()
                            .bg(cx.theme().muted)
                            .child(widgets::muted(t("hrReviews.overallRating"), cx))
                            .child(stars(overall as f64, cx)),
                    )
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("cancel")
                                    .ghost()
                                    .label(t("hrCommon.cancel"))
                                    .on_click(|_, _, cx| navigate("/hr/reviews", cx)),
                            )
                            .child(
                                Button::new("submit")
                                    .primary()
                                    .label(t("hrReviews.form.submit"))
                                    .loading(self.saving)
                                    .disabled(self.saving)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.submit(window, cx)),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
            other => {
                let retry = cx.listener(|this, _, window, cx| this.load(window, cx));
                widgets::loadable(other, retry, |_| div().into_any_element(), cx)
            }
        };
        widgets::page(
            "hr-review-new",
            v_flex()
                .gap_2()
                .child(ui::back_button("/hr/reviews"))
                .child(widgets::page_header(
                    t("hrReviews.formTitle"),
                    Some(t("hrReviews.formSubtitle").into()),
                    vec![],
                    cx,
                )),
            widgets::readable(640., cx).child(form),
        )
    }
}

// ---- 1-on-1s -------------------------------------------------------------------------

pub struct OneOnOnes {
    data: Loadable<Vec<OneOnOne>>,
    people: Vec<Person>,
    form_open: bool,
    manager: Entity<ChoiceState>,
    report: Entity<ChoiceState>,
    date: Entity<DatePickerState>,
    time: Entity<InputState>,
    topics: Entity<InputState>,
    error: Option<SharedString>,
    saving: bool,
    _task: Option<Task<()>>,
    _staff_task: Option<Task<()>>,
}

impl OneOnOnes {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            data: Loadable::Idle,
            people: vec![],
            form_open: false,
            manager: ui::select(vec![], None, window, cx),
            report: ui::select(vec![], None, window, cx),
            date: date_picker(window, cx),
            time: ui::input_with(window, cx, "09:00"),
            topics: ui::input(window, cx, t("hrReviews.oneOnOnes.topicsPlaceholder")),
            error: None,
            saving: false,
            _task: None,
            _staff_task: None,
        };
        this.load(cx);
        this._staff_task = Some(spawn_api_in(
            window,
            cx,
            api::staff,
            |this, r, window, cx| {
                if let Ok(people) = r {
                    ui::set_choices(&this.manager, people_choices(&people), None, window, cx);
                    ui::set_choices(&this.report, people_choices(&people), None, window, cx);
                    this.people = people;
                }
            },
        ));
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._task = Some(spawn_api(cx, api::list_one_on_ones, |this, r, _| {
            this.data = r.into()
        }));
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let manager = picked_id(&self.manager, cx);
        let report = picked_id(&self.report, cx);
        let when = picked_date(&self.date, cx)
            .and_then(|d| schedule_instant(&d, &ui::text(&self.time, cx)));
        let (Some(manager), Some(report), Some(when)) = (manager, report, when) else {
            self.error = Some(t("hrReviews.oneOnOnes.errorCompleteAll").into());
            return;
        };
        self.error = None;
        self.saving = true;
        let topics = api::split_topics(&ui::text(&self.topics, cx));
        self._task = Some(spawn_api_in(
            window,
            cx,
            move |c| api::create_one_on_one(c, manager, report, when, &topics),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(()) => {
                        notify::success(window, t("desktopHr.performance.oneOnOneScheduled"), cx);
                        this.form_open = false;
                        ui::set_text(&this.topics, "", window, cx);
                        this.load(cx);
                    }
                    Err(e) => {
                        notify::api_error(window, &e, cx);
                        this.load(cx);
                    }
                }
            },
        ));
    }

    fn form(&self, cx: &mut Context<Self>) -> AnyElement {
        widgets::card(cx)
            .gap_3()
            .child(widgets::section_title(
                t("hrReviews.oneOnOnes.schedule"),
                cx,
            ))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_3()
                    .child(div().flex_1().min_w(px(220.)).child(ui::select_field(
                        t("hrReviews.oneOnOnes.manager"),
                        &self.manager,
                        None,
                        cx,
                    )))
                    .child(div().flex_1().min_w(px(220.)).child(ui::select_field(
                        t("hrReviews.oneOnOnes.report"),
                        &self.report,
                        None,
                        cx,
                    ))),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_3()
                    .child(div().flex_1().min_w(px(220.)).child(date_field(
                        t("hrReviews.oneOnOnes.when"),
                        &self.date,
                        None,
                        cx,
                    )))
                    .child(div().w(px(140.)).child(ui::text_field(
                        t("desktopHr.performance.time"),
                        &self.time,
                        None,
                        cx,
                    ))),
            )
            .child(ui::text_field(
                t("hrReviews.oneOnOnes.topics"),
                &self.topics,
                None,
                cx,
            ))
            .when_some(self.error.clone(), |c, e| {
                c.child(widgets::inline_error(e, cx))
            })
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-1on1")
                            .ghost()
                            .label(t("hrCommon.cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.form_open = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("save-1on1")
                            .primary()
                            .label(t("hrReviews.oneOnOnes.schedule"))
                            .loading(self.saving)
                            .disabled(self.saving || self.people.is_empty())
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn row(o: &OneOnOne, cx: &App) -> AnyElement {
        widgets::card(cx)
            .gap_2()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .gap_3()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(div().font_semibold().text_start(cx).child(format!(
                                "{} ↔ {}",
                                ui::or_dash(&o.manager),
                                ui::or_dash(&o.report)
                            )))
                            .child(
                                widgets::muted(
                                    format!(
                                        "{} • {} {}",
                                        format::date_time(&o.scheduled_at),
                                        ONE_ON_ONE_MINUTES,
                                        t("desktopHr.performance.minutes")
                                    ),
                                    cx,
                                )
                                .text_xs(),
                            ),
                    )
                    .child(ui::status_tag(
                        "desktopHr.performance.oneOnOneStatuses",
                        o.status,
                    )),
            )
            .when(!o.topics.is_empty(), |c| {
                c.child(
                    h_flex().flex_row_dir(cx).flex_wrap().gap_1().children(
                        o.topics
                            .iter()
                            .map(|tp| widgets::status_tag(tp.clone(), Tone::Neutral)),
                    ),
                )
            })
            .when(!o.notes.is_empty(), |c| {
                c.child(widgets::muted(format!("“{}”", o.notes), cx).italic())
            })
            .into_any_element()
    }
}

impl Render for OneOnOnes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = cx.listener(|this, _, _, cx| {
            this.form_open = true;
            cx.notify();
        });
        let schedule = ui::primary_button(
            "schedule-1on1",
            t("hrReviews.oneOnOnes.scheduleTitle"),
            IconName::Plus,
        )
        .on_click(open);
        let list = match &self.data {
            Loadable::Ready(rows) if rows.is_empty() => widgets::empty_state(
                IconName::MessageSquare,
                t("hrReviews.oneOnOnes.emptyTitle"),
                Some(t("hrReviews.oneOnOnes.emptyDescription").into()),
                None,
                cx,
            )
            .into_any_element(),
            Loadable::Ready(rows) => v_flex()
                .gap_2()
                .children(rows.iter().map(|o| Self::row(o, cx)))
                .into_any_element(),
            other => {
                let retry = cx.listener(|this, _, _, cx| this.load(cx));
                widgets::loadable(other, retry, |_| div().into_any_element(), cx)
            }
        };
        let form = self.form_open.then(|| self.form(cx));
        widgets::page(
            "hr-one-on-ones",
            widgets::page_header(
                t("hrReviews.oneOnOnes.title"),
                Some(t("hrReviews.oneOnOnes.subtitle").into()),
                vec![schedule.into_any_element()],
                cx,
            ),
            v_flex().gap_4().children(form).child(list),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{quarter_label, schedule_instant};

    #[test]
    fn quarter_of_a_date() {
        assert_eq!(quarter_label(jiff::civil::date(2026, 12, 10)), "Q4 2026");
        assert_eq!(quarter_label(jiff::civil::date(2026, 1, 1)), "Q1 2026");
        assert_eq!(quarter_label(jiff::civil::date(2026, 6, 30)), "Q2 2026");
    }

    #[test]
    fn schedule_needs_a_date_and_a_valid_time() {
        assert!(schedule_instant("2026-12-10", "09:30").is_some_and(|s| s.ends_with('Z')));
        assert!(schedule_instant("2026-12-10", "25:00").is_none());
        assert!(schedule_instant("", "09:00").is_none());
    }
}
