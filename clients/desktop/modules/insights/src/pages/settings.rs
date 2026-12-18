use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
};
use rtylr_api::contracts::insights::report::v1::{
    ListScheduledReportsQuery, ReportServiceClient, ScheduledReport,
};
use rtylr_api::contracts::insights::setting::v1::{
    InsightsSettings, SettingServiceClient, UpdateInsightsSettingsRequest,
};
use rtylr_ui::prelude::*;

pub struct SettingsPage {
    settings: Loadable<InsightsSettings>,
    scheduled: Loadable<Vec<ScheduledReport>>,
    currency: Entity<InputState>,
    fiscal: Entity<InputState>,
    timezone: Entity<InputState>,
    saving: bool,
    tasks: [Option<Task<()>>; 4],
}

/// The web's defaults when the server has no settings row yet.
fn with_defaults(mut s: InsightsSettings) -> InsightsSettings {
    if s.currency.is_empty() {
        s.currency = "USD".into();
    }
    if s.fiscal_year_start.is_empty() {
        s.fiscal_year_start = "01-01".into();
    }
    if s.timezone.is_empty() {
        s.timezone = "UTC".into();
    }
    s
}

impl SettingsPage {
    pub fn new(_: &RouteMatch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let currency = cx.new(|cx| InputState::new(window, cx));
        let fiscal = cx.new(|cx| InputState::new(window, cx).placeholder("MM-DD"));
        let timezone = cx.new(|cx| InputState::new(window, cx));
        let mut this = Self {
            settings: Loadable::Loading,
            scheduled: Loadable::Idle,
            currency,
            fiscal,
            timezone,
            saving: false,
            tasks: Default::default(),
        };
        this.load(window, cx);
        if can(cx, "insights:reports:create") {
            this.load_scheduled(cx);
        }
        this
    }

    fn fill(&mut self, s: &InsightsSettings, window: &mut Window, cx: &mut Context<Self>) {
        for (input, value) in [
            (&self.currency, s.currency.clone()),
            (&self.fiscal, s.fiscal_year_start.clone()),
            (&self.timezone, s.timezone.clone()),
        ] {
            input.update(cx, |i, cx| i.set_value(value, window, cx));
        }
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = Loadable::Loading;
        self.tasks[0] = Some(spawn_api_in(
            window,
            cx,
            |c| SettingServiceClient(c).get_insights_settings(),
            |v, r, window, cx| {
                let r = r.map(|r| with_defaults(r.settings));
                if let Ok(s) = &r {
                    v.fill(s, window, cx);
                }
                v.settings = r.into();
            },
        ));
    }

    fn load_scheduled(&mut self, cx: &mut Context<Self>) {
        self.scheduled = Loadable::Loading;
        self.tasks[1] = Some(spawn_api(
            cx,
            |c| {
                ReportServiceClient(c).list_scheduled_reports(&ListScheduledReportsQuery {
                    page: Some(1),
                    limit: Some(100),
                    sort_by: Some("createdAt".into()),
                    sort_dir: Some("desc".into()),
                })
            },
            |v, r, _| v.scheduled = r.map(|r| r.reports).into(),
        ));
    }

    /// The update replaces the whole settings object, so the three edited
    /// fields are merged onto the loaded ones.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.settings.ready().cloned() else {
            return;
        };
        let settings = InsightsSettings {
            currency: self.currency.read(cx).value().trim().to_string(),
            fiscal_year_start: self.fiscal.read(cx).value().trim().to_string(),
            timezone: self.timezone.read(cx).value().trim().to_string(),
            ..current
        };
        self.saving = true;
        self.tasks[2] = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                SettingServiceClient(c)
                    .update_insights_settings(&UpdateInsightsSettingsRequest { settings })
            },
            |v, r, window, cx| {
                v.saving = false;
                match r {
                    Ok(r) => {
                        let s = with_defaults(r.settings);
                        v.fill(&s, window, cx);
                        v.settings = Loadable::Ready(s);
                        notify::success(window, t("insights.settings.saved"), cx);
                    }
                    Err(_) => notify::error(window, t("insights.errors.generic"), cx),
                }
            },
        ));
    }

    fn delete(&mut self, id: Int64, window: &mut Window, cx: &mut Context<Self>) {
        self.tasks[3] = Some(spawn_api_in(
            window,
            cx,
            move |c| ReportServiceClient(c).delete_scheduled_report(id),
            |v, r, window, cx| match r {
                Ok(_) => {
                    notify::success(window, t("insights.settings.scheduledReports.deleted"), cx);
                    v.load_scheduled(cx);
                }
                Err(e) => notify::api_error(window, &e, cx),
            },
        ));
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_edit = can(cx, "insights:settings:edit");
        let can_reports = can(cx, "insights:reports:create");
        let form = widgets::loadable(
            &self.settings,
            cx.listener(|this, _, window, cx| this.load(window, cx)),
            |_| {
                widgets::card(cx)
                    .child(widgets::field(
                        t("insights.settings.defaultCurrency"),
                        Input::new(&self.currency).disabled(!can_edit),
                        None,
                        cx,
                    ))
                    .child(widgets::field(
                        t("insights.settings.fiscalYearStart"),
                        Input::new(&self.fiscal).disabled(!can_edit),
                        None,
                        cx,
                    ))
                    .child(widgets::field(
                        t("insights.settings.timezone"),
                        Input::new(&self.timezone).disabled(!can_edit),
                        None,
                        cx,
                    ))
                    .into_any_element()
            },
            cx,
        );
        let save = if can_edit {
            h_flex()
                .flex_row_dir(cx)
                .child(
                    Button::new("save-insights-settings")
                        .primary()
                        .label(if self.saving {
                            t("insights.settings.saving")
                        } else {
                            t("insights.settings.save")
                        })
                        .loading(self.saving)
                        .disabled(self.saving || self.settings.ready().is_none())
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                )
                .into_any_element()
        } else {
            widgets::muted(t("insights.settings.readOnly"), cx).into_any_element()
        };
        let scheduled = can_reports.then(|| {
            let list =
                crate::ui::list_state(
                    &self.scheduled,
                    cx.listener(|this, _, _, cx| this.load_scheduled(cx)),
                    |s| s.is_empty(),
                    (
                        IconName::Clock,
                        "insights.settings.scheduledReports.empty.title",
                        "insights.settings.scheduledReports.empty.description",
                    ),
                    |s| {
                        v_flex()
                            .gap_1()
                            .children(s.iter().map(|r| {
                                let id = r.id;
                                let name = if r.template_name.is_empty() {
                                    r.template_id.to_string()
                                } else {
                                    r.template_name.clone()
                                };
                                crate::ui::row(
                                    name,
                                    h_flex()
                                        .flex_row_dir(cx)
                                        .gap_3()
                                        .child(widgets::muted(
                                            format!(
                                                "{} · {} · {}",
                                                r.frequency, r.channel, r.recipient_email
                                            ),
                                            cx,
                                        ))
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "delete-scheduled-{}",
                                                id.0
                                            )))
                                            .ghost()
                                            .small()
                                            .icon(IconName::Trash)
                                            .tooltip(t("insights.settings.scheduledReports.delete"))
                                            .on_click(cx.listener(move |_, _, window, cx| {
                                                let view = cx.entity().downgrade();
                                                notify::confirm(
                                                    window,
                                                    cx,
                                                    t("insights.settings.scheduledReports.delete"),
                                                    t("insights.settings.scheduledReports.delete"),
                                                    true,
                                                    move |window, cx| {
                                                        let _ = view.update(cx, |v, cx| {
                                                            v.delete(id, window, cx)
                                                        });
                                                    },
                                                );
                                            })),
                                        ),
                                    cx,
                                )
                            }))
                            .into_any_element()
                    },
                    cx,
                );
            crate::ui::section(t("insights.settings.scheduledReports.title"), list, cx)
        });
        widgets::page(
            "insights-settings",
            widgets::page_header(t("insights.settings.title"), None, vec![], cx),
            widgets::readable(720., cx)
                .child(form)
                .child(save)
                .children(scheduled),
        )
    }
}
