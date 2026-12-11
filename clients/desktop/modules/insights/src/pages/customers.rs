use crate::charts::{self, Point};
use crate::{data, ui};
use rtylr_api::contracts::insights::customer::v1::{
    ChurnAnalysis, CustomerAnalytics, CustomerServiceClient, GetChurnAnalysisQuery,
    GetCustomerAnalyticsQuery, GetTopCustomersQuery, LTVSegment, TopCustomerEntry,
};
use rtylr_ui::prelude::*;

pub struct CustomersPage {
    kpis: Loadable<CustomerAnalytics>,
    top: Loadable<Vec<TopCustomerEntry>>,
    ltv: Loadable<Vec<LTVSegment>>,
    churn: Loadable<ChurnAnalysis>,
    currency: String,
    tasks: [Option<Task<()>>; 5],
}

impl CustomersPage {
    pub fn new(_: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            kpis: Loadable::Loading,
            top: Loadable::Loading,
            ltv: Loadable::Loading,
            churn: Loadable::Loading,
            currency: "USD".into(),
            tasks: Default::default(),
        };
        this.tasks[4] = Some(ui::load_currency(cx, |v: &mut Self, c| v.currency = c));
        this.load_kpis(cx);
        this.load_top(cx);
        this.load_ltv(cx);
        this.load_churn(cx);
        this
    }

    fn load_kpis(&mut self, cx: &mut Context<Self>) {
        self.kpis = Loadable::Loading;
        let period = data::period();
        self.tasks[0] = Some(spawn_api(
            cx,
            move |c| {
                CustomerServiceClient(c).get_customer_analytics(&GetCustomerAnalyticsQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.kpis = r.map(|r| r.analytics).into(),
        ));
    }

    fn load_top(&mut self, cx: &mut Context<Self>) {
        self.top = Loadable::Loading;
        let period = data::period();
        self.tasks[1] = Some(spawn_api(
            cx,
            move |c| {
                CustomerServiceClient(c).get_top_customers(&GetTopCustomersQuery {
                    page: Some(1),
                    limit: Some(10),
                    sort_by: Some("totalSpent".into()),
                    sort_dir: Some("desc".into()),
                    period: Some(period),
                })
            },
            |v, r, _| v.top = r.map(|r| r.customers).into(),
        ));
    }

    fn load_ltv(&mut self, cx: &mut Context<Self>) {
        self.ltv = Loadable::Loading;
        self.tasks[2] = Some(spawn_api(
            cx,
            |c| CustomerServiceClient(c).get_ltv_analysis(),
            |v, r, _| v.ltv = r.map(|r| r.analysis.segments).into(),
        ));
    }

    fn load_churn(&mut self, cx: &mut Context<Self>) {
        self.churn = Loadable::Loading;
        let period = data::period();
        self.tasks[3] = Some(spawn_api(
            cx,
            move |c| {
                CustomerServiceClient(c).get_churn_analysis(&GetChurnAnalysisQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.churn = r.map(|r| r.analysis).into(),
        ));
    }
}

impl Render for CustomersPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = widgets::page_header(t("insights.customers.title"), None, vec![], cx);
        if let Some(e) = self.kpis.error() {
            let body =
                widgets::error_state(e, cx.listener(|this, _, _, cx| this.load_kpis(cx)), cx);
            return widgets::page("insights-customers", header, body.into_any_element());
        }
        let kpis = widgets::loadable(
            &self.kpis,
            cx.listener(|this, _, _, cx| this.load_kpis(cx)),
            |a| {
                // The web derives active and churned from the rates.
                let total = a.total as f64;
                let active = (total * a.retention_rate / 100.0).round() as i64;
                let churned = (total * a.churn_rate / 100.0).round() as i64;
                ui::grid(
                    vec![
                        ui::kpi(
                            t("insights.customers.kpis.total"),
                            data::count(a.total as i64),
                            IconName::Users,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.customers.kpis.newThisMonth"),
                            data::count(a.new_this_period as i64),
                            IconName::UserPlus,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.customers.kpis.active"),
                            data::count(active),
                            IconName::Star,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.customers.kpis.churned"),
                            data::count(churned),
                            IconName::UserMinus,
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
        let cur = self.currency.clone();
        let top = ui::list_state(
            &self.top,
            cx.listener(|this, _, _, cx| this.load_top(cx)),
            |s| s.is_empty(),
            (
                IconName::Users,
                "insights.customers.emptyTop.title",
                "insights.customers.emptyTop.description",
            ),
            |s| {
                let points = s
                    .iter()
                    .map(|c| Point::new(c.name.clone(), c.total_spent))
                    .collect();
                let height = 40. + 28. * s.len() as f32;
                charts::bars(
                    "top-customers",
                    points,
                    height.max(160.),
                    true,
                    t("insights.charts.topCustomers"),
                    move |v| data::money_major(v, &cur),
                    cx,
                )
                .into_any_element()
            },
            cx,
        );
        let ltv = ui::list_state(
            &self.ltv,
            cx.listener(|this, _, _, cx| this.load_ltv(cx)),
            |s| s.is_empty(),
            (
                IconName::DollarSign,
                "insights.customers.emptyLtv.title",
                "insights.customers.emptyLtv.description",
            ),
            |s| {
                v_flex()
                    .gap_1()
                    .children(s.iter().map(|b| {
                        let n = b.customer_count as i64;
                        ui::row(
                            b.segment.clone(),
                            div().font_semibold().child(t_count(
                                "insights.customers.customers",
                                n,
                                &[("formatted", &data::count(n))],
                            )),
                            cx,
                        )
                    }))
                    .into_any_element()
            },
            cx,
        );
        let churn = widgets::loadable(
            &self.churn,
            cx.listener(|this, _, _, cx| this.load_churn(cx)),
            |c| {
                // One 30-day window, as the web shows it.
                ui::row(
                    t_args("desktopInsights.customers.windowDays", &[("days", "30")]),
                    h_flex()
                        .gap_1()
                        .child(
                            div()
                                .font_semibold()
                                .child(format::percent(c.churn_rate, 1)),
                        )
                        .child(widgets::muted(
                            format!(
                                "({} {})",
                                data::count(c.churned_count as i64),
                                t("insights.customers.churnedCount")
                            ),
                            cx,
                        )),
                    cx,
                )
                .into_any_element()
            },
            cx,
        );
        widgets::page(
            "insights-customers",
            header,
            v_flex()
                .gap_5()
                .child(kpis)
                .child(ui::section(t("insights.customers.top"), top, cx))
                .child(ui::section(t("insights.customers.ltv"), ltv, cx))
                .child(ui::section(t("insights.customers.churn"), churn, cx))
                .into_any_element(),
        )
    }
}
