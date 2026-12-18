use crate::charts::{self, Point};
use crate::data::{self, Sales, ServiceCard, ServiceInputs};
use crate::ui;
use rtylr_api::contracts::insights::dashboard::v1::{
    DashboardServiceClient, GetDashboardSummaryResponse, GetHoursSummaryResponse,
    GetInsightsResponse, GetSalesSummaryResponse, RoadmapProject,
};
use rtylr_api::contracts::insights::financial::v1::{FinancialServiceClient, InvoiceAgingBucket};
use rtylr_api::contracts::insights::revenue::v1::{
    GetRevenueOverviewQuery, RevenuePoint, RevenueServiceClient,
};
use rtylr_ui::prelude::*;
use std::time::Duration;

/// The web refetches the Overview every minute.
const REFRESH: Duration = Duration::from_secs(60);

type Work = (GetInsightsResponse, Vec<RoadmapProject>);

pub struct Dashboard {
    summary: Loadable<GetDashboardSummaryResponse>,
    series: Loadable<Vec<RevenuePoint>>,
    work: Loadable<Work>,
    sales: Loadable<GetSalesSummaryResponse>,
    hours: Loadable<GetHoursSummaryResponse>,
    aging: Loadable<Vec<InvoiceAgingBucket>>,
    currency: String,
    tasks: [Option<Task<()>>; 8],
}

impl Dashboard {
    pub fn new(_: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            summary: Loadable::Loading,
            series: Loadable::Loading,
            work: Loadable::Loading,
            sales: Loadable::Loading,
            hours: Loadable::Loading,
            aging: Loadable::Loading,
            currency: "USD".into(),
            tasks: Default::default(),
        };
        this.tasks[6] = Some(ui::load_currency(cx, |v: &mut Self, c| v.currency = c));
        this.load_all(true, cx);
        this.tasks[7] = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(REFRESH).await;
            if this.update(cx, |v, cx| v.load_all(false, cx)).is_err() {
                break;
            }
        }));
        this
    }

    /// `first` shows spinners; a background refresh keeps the figures on
    /// screen until the new answer arrives.
    fn load_all(&mut self, first: bool, cx: &mut Context<Self>) {
        if first {
            self.summary = Loadable::Loading;
            self.load_series(cx);
            self.load_aging(cx);
        }
        self.tasks[0] = Some(spawn_api(
            cx,
            |c| DashboardServiceClient(c).get_dashboard_summary(),
            |v, r, _| v.summary = r.into(),
        ));
        self.tasks[1] = Some(spawn_api(
            cx,
            |c| {
                let d = DashboardServiceClient(c);
                Ok((d.get_insights()?, d.get_roadmap()?.projects))
            },
            |v, r, _| v.work = r.into(),
        ));
        self.tasks[2] = Some(spawn_api(
            cx,
            |c| DashboardServiceClient(c).get_sales_summary(),
            |v, r, _| v.sales = r.into(),
        ));
        self.tasks[3] = Some(spawn_api(
            cx,
            |c| DashboardServiceClient(c).get_hours_summary(),
            |v, r, _| v.hours = r.into(),
        ));
    }

    fn load_series(&mut self, cx: &mut Context<Self>) {
        let period = data::period();
        self.tasks[4] = Some(spawn_api(
            cx,
            move |c| {
                RevenueServiceClient(c).get_revenue_overview(&GetRevenueOverviewQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.series = r.map(|r| r.overview.trend).into(),
        ));
    }

    fn load_aging(&mut self, cx: &mut Context<Self>) {
        self.tasks[5] = Some(spawn_api(
            cx,
            |c| FinancialServiceClient(c).get_invoice_aging(),
            |v, r, _| v.aging = r.map(|r| r.aging.buckets).into(),
        ));
    }

    fn inputs(&self) -> ServiceInputs {
        let (total, done, overdue) = self
            .work
            .ready()
            .map(|(s, _)| (s.total_tasks.0, s.completed_tasks.0, s.overdue_tasks.0))
            .unwrap_or_default();
        ServiceInputs {
            sales: self.sales.ready().map(|s| Sales {
                open_pipeline: s.open_pipeline_value.0,
                open_deals: s.open_deal_count.0,
                won: s.won.value.0,
                won_delta: s.won.delta_pct,
                recent_won_deals: s.recent_won_deal_count.0,
                mrr: s.mrr.value.0,
                mrr_delta: s.mrr.delta_pct,
                active_contracts: s.active_contract_count.0,
            }),
            work_total: total,
            work_done: done,
            work_overdue: overdue,
            hours_logged: self
                .hours
                .ready()
                .map(|h| (h.logged.value.0, h.logged.delta_pct, h.prior_minutes.0)),
            aging: self
                .aging
                .ready()
                .map(|b| b.iter().map(|b| (b.bucket.clone(), b.amount)).collect())
                .unwrap_or_default(),
        }
    }

    fn service_card(&self, card: ServiceCard, s: &ServiceInputs, cx: &App) -> Div {
        let cur = &self.currency;
        let sales = s.sales.clone().unwrap_or_default();
        let (logged, logged_delta, _) = s.hours_logged.unwrap_or_default();
        let deals = |key: &str, n: i64| t_count(key, n, &[("formatted", &data::count(n))]);
        let (label, value, icon, detail, delta) = match card {
            ServiceCard::OpenPipeline => (
                "insights.dashboard.service.openPipeline",
                data::money_minor(sales.open_pipeline, cur),
                IconName::Target,
                Some(deals(
                    "insights.dashboard.service.openDeals",
                    sales.open_deals,
                )),
                None,
            ),
            ServiceCard::WonThisMonth => (
                "insights.dashboard.service.wonThisMonth",
                data::money_minor(sales.won, cur),
                IconName::Trophy,
                None,
                Some(sales.won_delta),
            ),
            ServiceCard::RecurringRevenue => (
                "insights.dashboard.service.recurringRevenue",
                data::money_minor(sales.mrr, cur),
                IconName::Repeat,
                Some(deals(
                    "insights.dashboard.service.activeContracts",
                    sales.active_contracts,
                )),
                Some(sales.mrr_delta),
            ),
            ServiceCard::TasksDone => (
                "insights.dashboard.service.tasksDone",
                t_args(
                    "insights.dashboard.service.tasksDoneValue",
                    &[
                        ("done", &data::count(s.work_done)),
                        ("total", &data::count(s.work_total)),
                    ],
                ),
                IconName::CircleCheck,
                None,
                None,
            ),
            ServiceCard::OverdueTasks => (
                "insights.dashboard.service.overdueTasks",
                data::count(s.work_overdue),
                IconName::TriangleAlert,
                None,
                None,
            ),
            ServiceCard::HoursLogged => (
                "insights.dashboard.service.hoursLogged",
                t_args(
                    "insights.dashboard.service.hoursValue",
                    &[("hours", &data::hours(logged))],
                ),
                IconName::Timer,
                None,
                Some(logged_delta),
            ),
            ServiceCard::UnpaidInvoices => (
                "insights.dashboard.service.unpaidInvoices",
                data::money_major(s.unpaid(), cur),
                IconName::FileText,
                None,
                None,
            ),
            ServiceCard::OverdueInvoices => (
                "insights.dashboard.service.overdueInvoices",
                data::money_major(s.overdue(), cur),
                IconName::Clock,
                None,
                None,
            ),
        };
        ui::kpi(t(label), value, icon, detail, delta, cx)
    }
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (y, m, d) = data::today_civil();
        let header = widgets::page_header(
            t("insights.dashboard.title"),
            Some(format::date(&format!("{y:04}-{m:02}-{d:02}")).into()),
            vec![],
            cx,
        );
        if let Some(e) = self.summary.error() {
            let body =
                widgets::error_state(e, cx.listener(|this, _, _, cx| this.load_all(true, cx)), cx);
            return widgets::page("insights-overview", header, body.into_any_element());
        }
        let cur = self.currency.clone();
        let spark: Vec<Point> = self
            .series
            .ready()
            .map(|s| {
                data::tail(s, 12)
                    .into_iter()
                    .map(|p| Point::new(p.date, p.amount))
                    .collect()
            })
            .unwrap_or_default();
        let kpis = widgets::loadable(
            &self.summary,
            cx.listener(|this, _, _, cx| this.load_all(true, cx)),
            |s| {
                let mut revenue = ui::kpi(
                    t("insights.dashboard.cards.revenue"),
                    data::money_minor(s.revenue.value.0, &cur),
                    IconName::DollarSign,
                    None,
                    Some(s.revenue.delta_pct),
                    cx,
                );
                if spark.len() > 1 {
                    revenue = revenue.child(charts::sparkline(spark, cx));
                }
                ui::grid(
                    vec![
                        revenue,
                        ui::kpi(
                            t("insights.dashboard.cards.customers"),
                            data::count(s.customers.value.0),
                            IconName::Users,
                            None,
                            Some(s.customers.delta_pct),
                            cx,
                        ),
                        ui::kpi(
                            t("insights.dashboard.cards.orders"),
                            data::count(s.orders.value.0),
                            IconName::ShoppingCart,
                            None,
                            Some(s.orders.delta_pct),
                            cx,
                        ),
                        ui::kpi(
                            t("insights.dashboard.cards.margin"),
                            format::percent(s.margin.value, 1),
                            IconName::Percent,
                            None,
                            Some(s.margin.delta_pct),
                            cx,
                        ),
                    ],
                    cx,
                )
                .into_any_element()
            },
            cx,
        );
        let inputs = self.inputs();
        let cards = inputs.cards();
        let service = (!cards.is_empty()).then(|| {
            v_flex()
                .gap_3()
                .child(widgets::section_title(
                    t("insights.dashboard.service.title"),
                    cx,
                ))
                .child(ui::grid(
                    cards
                        .iter()
                        .map(|c| self.service_card(*c, &inputs, cx))
                        .collect(),
                    cx,
                ))
        });
        let minutes: std::collections::HashMap<i64, i64> = self
            .hours
            .ready()
            .map(|h| {
                h.projects
                    .iter()
                    .map(|p| (p.project_id.0, p.minutes.0))
                    .collect()
            })
            .unwrap_or_default();
        let projects: Vec<RoadmapProject> = self
            .work
            .ready()
            .map(|(_, p)| {
                p.iter()
                    .filter(|p| p.total_tasks.0 > 0)
                    .take(6)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let projects = (!projects.is_empty()).then(|| {
            ui::section(
                t("insights.dashboard.service.projectsTitle"),
                v_flex().gap_3().children(projects.into_iter().map(|p| {
                    let mins = minutes.get(&p.project_id.0).copied().unwrap_or(0);
                    let mut detail = t_args(
                        "insights.dashboard.service.tasksDoneValue",
                        &[
                            ("done", &data::count(p.completed_tasks.0)),
                            ("total", &data::count(p.total_tasks.0)),
                        ],
                    );
                    if mins > 0 {
                        detail.push_str(" · ");
                        detail.push_str(&t_args(
                            "insights.dashboard.service.hoursThisMonth",
                            &[("hours", &data::hours(mins))],
                        ));
                    }
                    let target = format!("/insights/projects/{}", p.project_id.0);
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .justify_between()
                                .gap_3()
                                .text_sm()
                                .child(
                                    div()
                                        .id(SharedString::from(format!(
                                            "project-{}",
                                            p.project_id.0
                                        )))
                                        .truncate()
                                        .cursor_pointer()
                                        .hover(|s| s.underline())
                                        .child(p.project_name.clone())
                                        .on_click(move |_, _, cx| navigate(target.clone(), cx)),
                                )
                                .child(widgets::muted(detail, cx).text_xs()),
                        )
                        .child(ui::progress_bar(data::progress(p.progress_percent), cx))
                })),
                cx,
            )
        });
        let empty = self.summary.ready().is_some_and(|s| {
            inputs.is_empty(s.revenue.value.0, s.customers.value.0, s.orders.value.0)
        });
        widgets::page(
            "insights-overview",
            header,
            v_flex()
                .gap_6()
                .child(kpis)
                .children(service)
                .children(projects)
                .when(empty, |this| {
                    this.child(widgets::empty_state(
                        IconName::ChartColumn,
                        t("insights.dashboard.emptyTitle"),
                        Some(t("insights.dashboard.emptyDescription").into()),
                        None,
                        cx,
                    ))
                })
                .into_any_element(),
        )
    }
}
