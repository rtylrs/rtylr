use crate::{data, ui};
use rtylr_api::contracts::insights::financial::v1::{
    CashFlowPoint, ExpenseByCategory, FinancialServiceClient, GetCashFlowAnalyticsQuery,
    GetExpenseAnalyticsQuery, InvoiceAgingBucket,
};
use rtylr_ui::prelude::*;

pub struct FinancialPage {
    cash_flow: Loadable<Vec<CashFlowPoint>>,
    expenses: Loadable<Vec<ExpenseByCategory>>,
    aging: Loadable<Vec<InvoiceAgingBucket>>,
    currency: String,
    tasks: [Option<Task<()>>; 4],
}

impl FinancialPage {
    pub fn new(_: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            cash_flow: Loadable::Loading,
            expenses: Loadable::Loading,
            aging: Loadable::Loading,
            currency: "USD".into(),
            tasks: Default::default(),
        };
        this.tasks[3] = Some(ui::load_currency(cx, |v: &mut Self, c| v.currency = c));
        this.load_cash_flow(cx);
        this.load_expenses(cx);
        this.load_aging(cx);
        this
    }

    fn load_cash_flow(&mut self, cx: &mut Context<Self>) {
        self.cash_flow = Loadable::Loading;
        let period = data::period();
        self.tasks[0] = Some(spawn_api(
            cx,
            move |c| {
                FinancialServiceClient(c).get_cash_flow_analytics(&GetCashFlowAnalyticsQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.cash_flow = r.map(|r| r.analytics.trend).into(),
        ));
    }

    fn load_expenses(&mut self, cx: &mut Context<Self>) {
        self.expenses = Loadable::Loading;
        let period = data::period();
        self.tasks[1] = Some(spawn_api(
            cx,
            move |c| {
                FinancialServiceClient(c).get_expense_analytics(&GetExpenseAnalyticsQuery {
                    period: Some(period),
                })
            },
            |v, r, _| v.expenses = r.map(|r| r.analytics.by_category).into(),
        ));
    }

    fn load_aging(&mut self, cx: &mut Context<Self>) {
        self.aging = Loadable::Loading;
        self.tasks[2] = Some(spawn_api(
            cx,
            |c| FinancialServiceClient(c).get_invoice_aging(),
            |v, r, _| v.aging = r.map(|r| r.aging.buckets).into(),
        ));
    }
}

impl Render for FinancialPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cur = self.currency.clone();
        let c1 = cur.clone();
        let expenses = ui::list_state(
            &self.expenses,
            cx.listener(|this, _, _, cx| this.load_expenses(cx)),
            |s| s.is_empty(),
            (
                IconName::Receipt,
                "insights.financial.emptyExpenses.title",
                "insights.financial.emptyExpenses.description",
            ),
            |s| {
                v_flex()
                    .gap_1()
                    .children(s.iter().map(|e| {
                        ui::row(
                            e.category.clone(),
                            div()
                                .font_semibold()
                                .child(data::money_major(e.amount, &c1)),
                            cx,
                        )
                    }))
                    .into_any_element()
            },
            cx,
        );
        let c2 = cur.clone();
        let aging = ui::list_state(
            &self.aging,
            cx.listener(|this, _, _, cx| this.load_aging(cx)),
            |s| s.is_empty(),
            (
                IconName::Clock,
                "insights.financial.emptyAging.title",
                "insights.financial.emptyAging.description",
            ),
            |s| {
                v_flex()
                    .gap_1()
                    .children(s.iter().map(|b| {
                        let n = b.count as i64;
                        ui::row(
                            b.bucket.clone(),
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_4()
                                .child(widgets::muted(
                                    t_count(
                                        "insights.financial.invoices",
                                        n,
                                        &[("formatted", &data::count(n))],
                                    ),
                                    cx,
                                ))
                                .child(
                                    div()
                                        .font_semibold()
                                        .child(data::money_major(b.amount, &c2)),
                                ),
                            cx,
                        )
                    }))
                    .into_any_element()
            },
            cx,
        );
        let cash_flow = ui::list_state(
            &self.cash_flow,
            cx.listener(|this, _, _, cx| this.load_cash_flow(cx)),
            |s| s.is_empty(),
            (
                IconName::ArrowLeftRight,
                "insights.financial.emptyCashFlow.title",
                "insights.financial.emptyCashFlow.description",
            ),
            |s| {
                v_flex()
                    .gap_1()
                    .children(s.iter().map(|p| {
                        ui::row(
                            format::date(&p.date),
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_6()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(cx.theme().success)
                                        .child(format!("+{}", data::money_major(p.inflow, &cur))),
                                )
                                .child(
                                    div()
                                        .text_color(cx.theme().danger)
                                        .child(format!("-{}", data::money_major(p.outflow, &cur))),
                                )
                                .child(
                                    div()
                                        .w(px(120.))
                                        .font_semibold()
                                        .text_end(cx)
                                        .child(data::money_major(p.inflow - p.outflow, &cur)),
                                ),
                            cx,
                        )
                    }))
                    .into_any_element()
            },
            cx,
        );
        widgets::page(
            "insights-financial",
            widgets::page_header(t("insights.financial.title"), None, vec![], cx),
            v_flex()
                .gap_5()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .gap_4()
                        .items_start()
                        .child(
                            ui::section(t("insights.financial.expenses"), expenses, cx)
                                .w_auto()
                                .flex_1()
                                .min_w(px(320.)),
                        )
                        .child(
                            ui::section(t("insights.financial.aging"), aging, cx)
                                .w_auto()
                                .flex_1()
                                .min_w(px(320.)),
                        ),
                )
                .child(ui::section(t("insights.financial.cashFlow"), cash_flow, cx)),
        )
    }
}
