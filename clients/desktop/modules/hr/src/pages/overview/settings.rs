//! `/settings/hr`: work week, overtime, PTO, currency and industry, the
//! company directory switch and a link to leave policies.

use crate::api::overview::{self as api, HrSettings, SETTINGS_CURRENCIES};
use crate::config::{self, HrConfig};
use crate::ui::{self, Choice, ChoiceState};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::InputState,
    switch::Switch,
};
use rtylr_ui::prelude::*;
use serde_json::json;

/// A non-negative number, or `None` for blank/invalid input.
pub(crate) fn parse_non_negative(raw: &str) -> Option<f64> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
}

struct Form {
    week_start: Entity<ChoiceState>,
    currency: Entity<ChoiceState>,
    industry: Entity<ChoiceState>,
    weekly_hours: Entity<InputState>,
    overtime_after: Entity<InputState>,
    pto_days: Entity<InputState>,
}

pub struct Settings {
    config: Loadable<HrConfig>,
    form: Option<Form>,
    errors: [Option<SharedString>; 3],
    saving: bool,
    directory_saving: Option<bool>,
    _task: Option<Task<()>>,
    _save: Option<Task<()>>,
    _directory: Option<Task<()>>,
}

impl Settings {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            config: Loadable::Idle,
            form: None,
            errors: [None, None, None],
            saving: false,
            directory_saving: None,
            _task: None,
            _save: None,
            _directory: None,
        };
        this.load(window, cx);
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config = Loadable::Loading;
        self._task = Some(spawn_api_in(
            window,
            cx,
            config::fetch,
            |this, r, window, cx| {
                if let Ok(c) = &r {
                    if this.form.is_none() {
                        this.form = Some(Self::build_form(
                            &HrSettings::from_config(&c.raw),
                            window,
                            cx,
                        ));
                    }
                }
                this.config = r.into();
            },
        ));
    }

    fn build_form(s: &HrSettings, window: &mut Window, cx: &mut Context<Self>) -> Form {
        let week_start = ui::select(
            vec![
                Choice::t("Monday", "hrSetup.hrSettings.monday"),
                Choice::t("Sunday", "hrSetup.hrSettings.sunday"),
            ],
            Some(&s.work_week_start),
            window,
            cx,
        );
        let currencies = SETTINGS_CURRENCIES
            .iter()
            .map(|c| {
                Choice::new(
                    *c,
                    format!("{c}, {}", t(&format!("hrCommon.currencies.{c}"))),
                )
            })
            .collect();
        let currency = ui::select(currencies, Some(&s.currency), window, cx);
        let mut industries = vec![Choice::new("", "-")];
        industries.extend(
            super::industries()
                .into_iter()
                .map(|(v, l)| Choice::new(v, l)),
        );
        let industry = ui::select(industries, Some(&s.industry), window, cx);
        Form {
            week_start,
            currency,
            industry,
            weekly_hours: ui::input_with(window, cx, s.weekly_hours.to_string()),
            overtime_after: ui::input_with(window, cx, s.overtime_after_hours.to_string()),
            pto_days: ui::input_with(window, cx, s.pto_policy_days.to_string()),
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = &self.form else { return };
        let nums = [&f.weekly_hours, &f.overtime_after, &f.pto_days]
            .map(|i| parse_non_negative(&ui::text(i, cx)));
        self.errors = nums.map(|n| n.is_none().then(|| t("hrCommon.required").into()));
        let [Some(weekly_hours), Some(overtime_after_hours), Some(pto_policy_days)] = nums else {
            cx.notify();
            return;
        };
        let settings = HrSettings {
            work_week_start: ui::selected(&f.week_start, cx).unwrap_or_else(|| "Monday".into()),
            weekly_hours,
            overtime_after_hours,
            pto_policy_days,
            currency: ui::selected(&f.currency, cx).unwrap_or_else(|| "USD".into()),
            industry: ui::selected(&f.industry, cx).unwrap_or_default(),
        };
        self.saving = true;
        let business = client(cx).pinned_business_id();
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| api::save_settings(c, &settings),
            move |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(c) => {
                        config::store(business, c.clone());
                        this.config = Loadable::Ready(c);
                        notify::success(window, t("hrSetup.hrSettings.saved"), cx);
                    }
                    Err(e) => {
                        config::invalidate();
                        notify::error(
                            window,
                            format!("{} {}", t("hrErrors.saveSettings"), error_message(&e)),
                            cx,
                        );
                    }
                }
            },
        ));
        cx.notify();
    }

    fn set_directory(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.directory_saving = Some(enabled);
        let business = client(cx).pinned_business_id();
        self._directory = Some(spawn_api_in(
            window,
            cx,
            move |c| api::upsert_config(c, json!({ "directory_enabled": enabled })),
            move |this, r, window, cx| {
                this.directory_saving = None;
                match r {
                    Ok(c) => {
                        config::store(business, c.clone());
                        this.config = Loadable::Ready(c);
                        notify::success(window, t("hrSetup.configSaved"), cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn general(&self, cx: &mut Context<Self>) -> AnyElement {
        let retry = cx.listener(|this, _, window, cx| this.load(window, cx));
        let Some(f) = &self.form else {
            return match &self.config {
                Loadable::Failed(e) => widgets::card(cx)
                    .child(widgets::section_title(
                        t("hrErrors.hrSettingsLoadFailed"),
                        cx,
                    ))
                    .child(widgets::error_state(e, retry, cx))
                    .into_any_element(),
                _ => widgets::loading_state(cx).into_any_element(),
            };
        };
        let [e_weekly, e_ot, e_pto] = self.errors.clone();
        let row = |a: AnyElement, b: AnyElement, cx: &App| {
            h_flex()
                .flex_row_dir(cx)
                .gap_4()
                .child(div().flex_1().child(a))
                .child(div().flex_1().child(b))
        };
        widgets::card(cx)
            .child(row(
                ui::select_field(
                    t("hrSetup.hrSettings.workWeekStart"),
                    &f.week_start,
                    None,
                    cx,
                ),
                ui::text_field(
                    t("hrSetup.hrSettings.weeklyHours"),
                    &f.weekly_hours,
                    e_weekly,
                    cx,
                ),
                cx,
            ))
            .child(row(
                ui::text_field(
                    t("hrSetup.hrSettings.overtimeAfter"),
                    &f.overtime_after,
                    e_ot,
                    cx,
                ),
                ui::text_field(t("hrSetup.hrSettings.ptoPolicy"), &f.pto_days, e_pto, cx),
                cx,
            ))
            .child(row(
                ui::select_field(t("hrSetup.hrSettings.currency"), &f.currency, None, cx),
                ui::select_field(t("hrSetup.hrSettings.industry"), &f.industry, None, cx),
                cx,
            ))
            .child(
                h_flex().flex_row_dir(cx).justify_end().child(
                    Button::new("save-hr-settings")
                        .primary()
                        .label(if self.saving {
                            t("hrCommon.loading")
                        } else {
                            t("hrSetup.hrSettings.save")
                        })
                        .disabled(self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                ),
            )
            .into_any_element()
    }

    fn directory(&self, cx: &mut Context<Self>) -> AnyElement {
        let body =
            match &self.config {
                Loadable::Ready(c) => {
                    let enabled = self.directory_saving.unwrap_or(c.directory_enabled);
                    Switch::new("hr-directory-enabled")
                        .checked(enabled)
                        .accessibility_label(t("hrSetup.hrSettings.directoryTitle"))
                        .disabled(self.directory_saving.is_some())
                        .on_click(cx.listener(|this, v: &bool, window, cx| {
                            this.set_directory(*v, window, cx)
                        }))
                        .into_any_element()
                }
                Loadable::Failed(_) => div().into_any_element(),
                _ => widgets::muted(t("hrCommon.loading"), cx).into_any_element(),
            };
        widgets::card(cx)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_4()
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1()
                            .child(widgets::section_title(
                                t("hrSetup.hrSettings.directoryTitle"),
                                cx,
                            ))
                            .child(widgets::muted(
                                t("hrSetup.hrSettings.directoryDescription"),
                                cx,
                            )),
                    )
                    .child(body),
            )
            .into_any_element()
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let leave = widgets::card(cx).child(
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(200.))
                        .gap_1()
                        .child(widgets::section_title(
                            t("hrSetup.hrSettings.leavePoliciesTitle"),
                            cx,
                        ))
                        .child(widgets::muted(
                            t("hrSetup.hrSettings.leavePoliciesDescription"),
                            cx,
                        )),
                )
                .child(
                    Button::new("manage-leave")
                        .outline()
                        .label(t("hrSetup.hrSettings.manageLeavePolicies"))
                        .on_click(|_, _, cx| navigate("/settings/hr/leave-policy", cx)),
                ),
        );
        widgets::page(
            "hr-settings",
            widgets::page_header(
                t("hrSetup.hrSettings.pageTitle"),
                Some(t("hrSetup.hrSettings.subtitle").into()),
                vec![],
                cx,
            ),
            widgets::readable(720., cx)
                .child(self.general(cx))
                .child(self.directory(cx))
                .child(leave),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::parse_non_negative;

    #[test]
    fn numbers_must_be_non_negative() {
        assert_eq!(parse_non_negative(" 40 "), Some(40.0));
        assert_eq!(parse_non_negative("7.5"), Some(7.5));
        assert_eq!(parse_non_negative("-1"), None);
        assert_eq!(parse_non_negative(""), None);
        assert_eq!(parse_non_negative("abc"), None);
    }
}
