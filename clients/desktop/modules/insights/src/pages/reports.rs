use crate::{data, ui};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use rtylr_api::contracts::insights::report::v1::{
    ExportRevenueReportQuery, GenerateRevenueReportRequest, ListReportTemplatesQuery,
    ReportServiceClient, ReportTemplate,
};
use rtylr_ui::prelude::*;
use std::path::PathBuf;

pub struct ReportsPage {
    templates: Loadable<Vec<ReportTemplate>>,
    exporting: bool,
    generating: bool,
    tasks: [Option<Task<()>>; 4],
}

fn save_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

impl ReportsPage {
    pub fn new(_: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            templates: Loadable::Loading,
            exporting: false,
            generating: false,
            tasks: Default::default(),
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.templates = Loadable::Loading;
        self.tasks[0] = Some(spawn_api(
            cx,
            |c| {
                ReportServiceClient(c).list_report_templates(&ListReportTemplatesQuery {
                    page: Some(1),
                    limit: Some(50),
                    sort_by: Some(String::new()),
                    sort_dir: Some(String::new()),
                    r#type: Some(String::new()),
                })
            },
            |v, r, _| v.templates = r.map(|r| r.templates).into(),
        ));
    }

    fn generate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generating = true;
        let (from, to) = data::default_range(data::today_civil());
        self.tasks[1] = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                ReportServiceClient(c).generate_revenue_report(&GenerateRevenueReportRequest {
                    format: "pdf".into(),
                    from_date: from,
                    to_date: to,
                })
            },
            |v, r, window, cx| {
                v.generating = false;
                match r {
                    Ok(_) => notify::success(window, t("insights.reports.generateQueued"), cx),
                    Err(_) => notify::error(window, t("insights.errors.generic"), cx),
                }
            },
        ));
    }

    /// The export answers with the CSV text; the desktop asks where to save it.
    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.exporting = true;
        let (from, to) = data::default_range(data::today_civil());
        self.tasks[2] = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                ReportServiceClient(c).export_revenue_report(&ExportRevenueReportQuery {
                    from: Some(from),
                    to: Some(to),
                })
            },
            |v, r, window, cx| {
                v.exporting = false;
                let res = match r {
                    Ok(res) => res,
                    Err(e) => return notify::api_error(window, &e, cx),
                };
                let name = if res.filename.trim().is_empty() {
                    "revenue-report.csv".to_string()
                } else {
                    res.filename
                };
                let picked = cx.prompt_for_new_path(&save_dir(), Some(&name));
                let csv = res.csv;
                v.tasks[3] = Some(cx.spawn_in(window, async move |this, cx| {
                    let Ok(Ok(Some(path))) = picked.await else {
                        return;
                    };
                    let shown = path.display().to_string();
                    let written = cx
                        .background_spawn(async move { std::fs::write(&path, csv) })
                        .await;
                    let _ = this.update_in(cx, |_, window, cx| match written {
                        Ok(()) => notify::success(
                            window,
                            t_args("desktopInsights.reports.saved", &[("path", &shown)]),
                            cx,
                        ),
                        Err(e) => notify::error(window, e.to_string(), cx),
                    });
                }));
            },
        ));
    }
}

impl Render for ReportsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = vec![];
        if can(cx, "insights:reports:export") {
            actions.push(
                Button::new("export-revenue")
                    .outline()
                    .icon(IconName::Download)
                    .label(t("insights.reports.exportRevenue"))
                    .loading(self.exporting)
                    .disabled(self.exporting)
                    .on_click(cx.listener(|this, _, window, cx| this.export(window, cx)))
                    .into_any_element(),
            );
        }
        actions.push(
            Button::new("generate-revenue")
                .primary()
                .icon(IconName::FileText)
                .label(t("insights.reports.generateRevenue"))
                .loading(self.generating)
                .disabled(self.generating)
                .on_click(cx.listener(|this, _, window, cx| this.generate(window, cx)))
                .into_any_element(),
        );
        let templates = ui::list_state(
            &self.templates,
            cx.listener(|this, _, _, cx| this.load(cx)),
            |s| s.is_empty(),
            (
                IconName::FileText,
                "insights.reports.empty.title",
                "insights.reports.empty.description",
            ),
            |s| {
                v_flex()
                    .gap_1()
                    .children(s.iter().map(|tpl| {
                        v_flex()
                            .w_full()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(cx.theme().muted)
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .text_start(cx)
                                    .child(tpl.name.clone()),
                            )
                            .when(!tpl.description.is_empty(), |d| {
                                d.child(widgets::muted(tpl.description.clone(), cx).text_xs())
                            })
                    }))
                    .into_any_element()
            },
            cx,
        );
        widgets::page(
            "insights-reports",
            widgets::page_header(t("insights.reports.title"), None, actions, cx),
            ui::section(t("insights.reports.templates"), templates, cx),
        )
    }
}
