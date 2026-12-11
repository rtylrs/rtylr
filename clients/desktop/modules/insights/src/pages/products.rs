use crate::{data, ui};
use rtylr_api::contracts::insights::product::v1::{
    BestSeller, CategorySales, GetBestSellersQuery, GetProductPerformanceResponse,
    GetSlowMoversQuery, MarginBucket, ProductServiceClient, SlowMover,
};
use rtylr_ui::prelude::*;

pub struct ProductsPage {
    kpis: Loadable<GetProductPerformanceResponse>,
    best: Loadable<Vec<BestSeller>>,
    margins: Loadable<Vec<MarginBucket>>,
    slow: Loadable<Vec<SlowMover>>,
    categories: Loadable<Vec<CategorySales>>,
    currency: String,
    tasks: [Option<Task<()>>; 6],
}

fn units(n: f64) -> String {
    let n = n.round() as i64;
    t_count(
        "insights.products.units",
        n,
        &[("formatted", &data::count(n))],
    )
}

impl ProductsPage {
    pub fn new(_: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            kpis: Loadable::Loading,
            best: Loadable::Loading,
            margins: Loadable::Loading,
            slow: Loadable::Loading,
            categories: Loadable::Loading,
            currency: "USD".into(),
            tasks: Default::default(),
        };
        this.tasks[5] = Some(ui::load_currency(cx, |v: &mut Self, c| v.currency = c));
        this.load_kpis(cx);
        this.load_best(cx);
        this.load_margins(cx);
        this.load_slow(cx);
        this.load_categories(cx);
        this
    }

    fn load_kpis(&mut self, cx: &mut Context<Self>) {
        self.kpis = Loadable::Loading;
        self.tasks[0] = Some(spawn_api(
            cx,
            |c| ProductServiceClient(c).get_product_performance(),
            |v, r, _| v.kpis = r.into(),
        ));
    }

    fn load_best(&mut self, cx: &mut Context<Self>) {
        self.best = Loadable::Loading;
        self.tasks[1] = Some(spawn_api(
            cx,
            |c| ProductServiceClient(c).get_best_sellers(&GetBestSellersQuery { limit: Some(10) }),
            |v, r, _| v.best = r.map(|r| r.products).into(),
        ));
    }

    fn load_margins(&mut self, cx: &mut Context<Self>) {
        self.margins = Loadable::Loading;
        self.tasks[2] = Some(spawn_api(
            cx,
            |c| ProductServiceClient(c).get_product_margins(),
            |v, r, _| v.margins = r.map(|r| r.buckets).into(),
        ));
    }

    fn load_slow(&mut self, cx: &mut Context<Self>) {
        self.slow = Loadable::Loading;
        self.tasks[3] = Some(spawn_api(
            cx,
            |c| ProductServiceClient(c).get_slow_movers(&GetSlowMoversQuery { days: Some(60) }),
            |v, r, _| v.slow = r.map(|r| r.products).into(),
        ));
    }

    fn load_categories(&mut self, cx: &mut Context<Self>) {
        self.categories = Loadable::Loading;
        self.tasks[4] = Some(spawn_api(
            cx,
            |c| ProductServiceClient(c).get_category_performance(),
            |v, r, _| v.categories = r.map(|r| r.categories).into(),
        ));
    }
}

impl Render for ProductsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = widgets::page_header(t("insights.products.title"), None, vec![], cx);
        if let Some(e) = self.kpis.error() {
            let body =
                widgets::error_state(e, cx.listener(|this, _, _, cx| this.load_kpis(cx)), cx);
            return widgets::page("insights-products", header, body.into_any_element());
        }
        let cur = self.currency.clone();
        let kpis = widgets::loadable(
            &self.kpis,
            cx.listener(|this, _, _, cx| this.load_kpis(cx)),
            |k| {
                ui::grid(
                    vec![
                        ui::kpi(
                            t("insights.products.kpis.totalSkus"),
                            data::count(k.total_skus.0),
                            IconName::Package,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.products.kpis.activeSkus"),
                            data::count(k.active_skus.0),
                            IconName::ChartColumn,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.products.kpis.outOfStock"),
                            data::count(k.out_of_stock.0),
                            IconName::TrendingDown,
                            None,
                            None,
                            cx,
                        ),
                        ui::kpi(
                            t("insights.products.kpis.avgMargin"),
                            format::percent(k.avg_margin_pct, 1),
                            IconName::ChartColumn,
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
        let best = ui::list_state(
            &self.best,
            cx.listener(|this, _, _, cx| this.load_best(cx)),
            |s| s.is_empty(),
            (
                IconName::Package,
                "insights.products.emptyBestSellers.title",
                "insights.products.emptyBestSellers.description",
            ),
            |s| {
                v_flex()
                    .gap_1()
                    .children(s.iter().enumerate().map(|(i, p)| {
                        ui::row(
                            format!("#{}  {}", i + 1, p.name),
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_6()
                                .child(widgets::muted(units(p.units_sold), cx))
                                .child(
                                    div()
                                        .w(px(120.))
                                        .font_semibold()
                                        .text_end(cx)
                                        .child(data::money_minor(p.revenue_minor_units.0, &c1)),
                                ),
                            cx,
                        )
                    }))
                    .into_any_element()
            },
            cx,
        );
        let margins = ui::list_state(
            &self.margins,
            cx.listener(|this, _, _, cx| this.load_margins(cx)),
            |s| s.is_empty(),
            (
                IconName::ChartColumn,
                "insights.products.emptyMargins.title",
                "insights.products.emptyMargins.description",
            ),
            |s| {
                v_flex()
                    .gap_1()
                    .children(s.iter().map(|b| {
                        let n = b.product_count.0;
                        ui::row(
                            b.label.clone(),
                            div().font_semibold().child(t_count(
                                "insights.products.products",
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
        let slow = ui::list_state(
            &self.slow,
            cx.listener(|this, _, _, cx| this.load_slow(cx)),
            |s| s.is_empty(),
            (
                IconName::TrendingDown,
                "insights.products.emptySlowMovers.title",
                "insights.products.emptySlowMovers.description",
            ),
            |s| {
                v_flex()
                    .gap_1()
                    .children(s.iter().map(|p| {
                        ui::row(
                            p.name.clone(),
                            widgets::muted(
                                format!(
                                    "{} {}",
                                    format::number(p.stock_quantity, 0),
                                    t("insights.products.inStock")
                                ),
                                cx,
                            ),
                            cx,
                        )
                    }))
                    .into_any_element()
            },
            cx,
        );
        let categories =
            ui::list_state(
                &self.categories,
                cx.listener(|this, _, _, cx| this.load_categories(cx)),
                |s| s.is_empty(),
                (
                    IconName::Layers,
                    "insights.products.emptyCategoryMix.title",
                    "insights.products.emptyCategoryMix.description",
                ),
                |s| {
                    v_flex()
                        .gap_1()
                        .children(s.iter().map(|c| {
                            ui::row(
                                c.category_name.clone(),
                                h_flex()
                                    .flex_row_dir(cx)
                                    .gap_6()
                                    .child(widgets::muted(units(c.units_sold), cx))
                                    .child(
                                        div().w(px(120.)).font_semibold().text_end(cx).child(
                                            data::money_minor(c.revenue_minor_units.0, &cur),
                                        ),
                                    ),
                                cx,
                            )
                        }))
                        .into_any_element()
                },
                cx,
            );
        widgets::page(
            "insights-products",
            header,
            v_flex()
                .gap_5()
                .child(kpis)
                .child(ui::section(t("insights.products.bestSellers"), best, cx))
                .child(ui::section(t("insights.products.margins"), margins, cx))
                .child(ui::section(t("insights.products.slowMovers"), slow, cx))
                .child(ui::section(
                    t("insights.products.categoryMix"),
                    categories,
                    cx,
                ))
                .into_any_element(),
        )
    }
}
