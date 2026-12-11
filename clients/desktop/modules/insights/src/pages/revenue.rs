use crate::charts::{self, Point};
use crate::{data, ui};
use rtylr_api::contracts::insights::revenue::v1::{
    GetRevenueByAppQuery, GetRevenueComparisonQuery, GetRevenueOverviewQuery, RevenueByApp,
    RevenueComparison, RevenuePoint, RevenueServiceClient,
};
use rtylr_ui::prelude::*;

pub struct RevenuePage {
    series: Loadable<Vec<RevenuePoint>>,
    by_app: Loadable<Vec<RevenueByApp>>,
    comparison: Loadable<RevenueComparison>,
    currency: String,
    tasks: [Option<Task<()>>; 4],
}

impl RevenuePage {
    pub fn new(_: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            series: Loadable::Loading,
            by_app: Loadable::Loading,
            comparison: Loadable::Loading,
            currency: "USD".into(),
            tasks: Default::default(),
        };
        this.tasks[3] = Some(ui::load_currency(cx, |v: &mut Self, c| v.currency = c));
        this.load_series(cx);
        this.load_by_app(cx);
        this.load_comparison(cx);
        this
    }

    fn load_series(&mut self, cx: &mut Context<Self>) {
        self.series = Loadable::Loading;
        let period = data::period();
        self.tasks[0] = Some(spawn_api(
            cx,
            move |c| {
                RevenueServiceClient(c).get_revenue_overview(&GetRevenueOverviewQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.series = r.map(|r| r.overview.trend).into(),
        ));
    }

    fn load_by_app(&mut self, cx: &mut Context<Self>) {
        self.by_app = Loadable::Loading;
        let period = data::period();
        self.tasks[1] = Some(spawn_api(
            cx,
            move |c| {
                RevenueServiceClient(c).get_revenue_by_app(&GetRevenueByAppQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.by_app = r.map(|r| r.apps).into(),
        ));
    }

    fn load_comparison(&mut self, cx: &mut Context<Self>) {
        self.comparison = Loadable::Loading;
        let period = data::period();
        self.tasks[2] = Some(spawn_api(
            cx,
            move |c| {
                RevenueServiceClient(c).get_revenue_comparison(&GetRevenueComparisonQuery {
                    period: Some(period),
                    compare_to: Some("previous_period".into()),
                })
            },
            // The web reads the first comparison; none means zero.
            |v, r, _| {
                v.comparison = r
                    .map(|r| r.comparisons.into_iter().next().unwrap_or_default())
                    .into()
            },
        ));
    }
}

impl Render for RevenuePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cur = self.currency.clone();
        let comparison = widgets::loadable(
            &self.comparison,
            cx.listener(|this, _, _, cx| this.load_comparison(cx)),
            |c| {
                ui::grid(
                    vec![
                        ui::kpi(
                            t("insights.revenue.currentPeriod"),
                            data::money_major(c.current, &cur),
                            IconName::DollarSign,
                            None,
                            None,
                            cx,
                        )
                        .child(ui::delta_line(
                            c.change,
                            "insights.revenue.vsPrevious",
                            cx,
                        )),
                        ui::kpi(
                            t("insights.revenue.previousPeriod"),
                            data::money_major(c.previous, &cur),
                            IconName::CalendarClock,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.revenue.difference"),
                            data::money_major(c.current - c.previous, &cur),
                            IconName::ArrowLeftRight,
                            None,
                            None,
                            cx,
                        ),
                    ],
                    cx,
                )
                .into_any_element()
            },
            cx,
        );
        let c1 = cur.clone();
        let trend = ui::list_state(
            &self.series,
            cx.listener(|this, _, _, cx| this.load_series(cx)),
            |s| s.is_empty(),
            (
                IconName::TrendingUp,
                "insights.revenue.emptyTrend.title",
                "insights.revenue.emptyTrend.description",
            ),
            |s| {
                let points = s
                    .iter()
                    .map(|p| Point::new(format::date(&p.date), p.amount))
                    .collect();
                charts::area(
                    "revenue-trend",
                    points,
                    220.,
                    t("insights.charts.revenueTrend"),
                    move |v| data::money_major(v, &c1),
                    cx,
                )
                .into_any_element()
            },
            cx,
        );
        let c2 = cur.clone();
        let by_app = ui::list_state(
            &self.by_app,
            cx.listener(|this, _, _, cx| this.load_by_app(cx)),
            |s| s.is_empty(),
            (
                IconName::ChartPie,
                "insights.revenue.emptyByApp.title",
                "insights.revenue.emptyByApp.description",
            ),
            |s| {
                let points = s
                    .iter()
                    .map(|a| Point::new(a.app.clone(), a.amount))
                    .collect();
                charts::bars(
                    "revenue-by-app",
                    points,
                    180.,
                    false,
                    t("insights.charts.revenueByApp"),
                    move |v| data::money_major(v, &c2),
                    cx,
                )
                .into_any_element()
            },
            cx,
        );
        widgets::page(
            "insights-revenue",
            widgets::page_header(
                t("insights.revenue.title"),
                Some(t("insights.revenue.subtitle").into()),
                vec![],
                cx,
            ),
            v_flex()
                .gap_5()
                .child(comparison)
                .child(ui::section(t("insights.revenue.trend"), trend, cx))
                .child(ui::section(t("insights.revenue.byApp"), by_app, cx)),
        )
    }
}
