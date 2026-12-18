//! `/finance`: month-to-date figures, six-month chart, recent activity and
//! overdue invoices, all as the server's dashboard reports them.

use super::shared::{expense_status_label, money};
use crate::common;
use contracts::finance::dashboard::v1::{DashboardServiceClient, GetFinanceDashboardResponse};
use gpui_kit::component::Icon;
use rtylr_ui::prelude::*;

pub fn build(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    cx.new(Dashboard::new).into()
}

pub struct Dashboard {
    data: Loadable<GetFinanceDashboardResponse>,
    _load: Option<Task<()>>,
}

impl Dashboard {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut d = Self {
            data: Loadable::Loading,
            _load: None,
        };
        d.load(cx);
        d
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| DashboardServiceClient(c).get_finance_dashboard(),
            |this, r, _| this.data = r.into(),
        ));
    }

    fn chart(&self, d: &GetFinanceDashboardResponse, cx: &App) -> AnyElement {
        let max = d
            .monthly
            .iter()
            .flat_map(|m| [m.revenue, m.expenses])
            .fold(1.0_f64, f64::max);
        let h = 140.0;
        let bar = |v: f64, color: Hsla| {
            div()
                .w(px(18.))
                .h(px((v / max * h).max(0.0) as f32))
                .rounded_t(px(3.))
                .bg(color)
        };
        let legend = |color: Hsla, label: String| {
            h_flex()
                .flex_row_dir(cx)
                .gap_1()
                .items_center()
                .child(div().size(px(10.)).rounded(px(2.)).bg(color))
                .child(label)
        };
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .h(px(h as f32 + 22.))
                    .items_end()
                    .gap_6()
                    .children(d.monthly.iter().map(|m| {
                        v_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                h_flex()
                                    .flex_row_dir(cx)
                                    .items_end()
                                    .gap_1()
                                    .h(px(h as f32))
                                    .child(bar(m.revenue, cx.theme().success))
                                    .child(bar(m.expenses, cx.theme().danger.opacity(0.75))),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(month_label(&m.month)),
                            )
                    })),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_4()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(legend(cx.theme().success, t("finance.dashboard.revenue")))
                    .child(legend(cx.theme().danger, t("finance.dashboard.expenses"))),
            )
            .into_any_element()
    }

    fn body(&self, d: &GetFinanceDashboardResponse, cx: &App) -> AnyElement {
        let mut notices = vec![];
        if d.pending_expense_count.get() > 0 {
            notices.push(common::notice(
                IconName::Clock,
                Tone::Warning,
                t_count(
                    "finance.dashboard.pendingNotice",
                    d.pending_expense_count.get(),
                    &[("amount", &money(d.pending_expenses, cx))],
                ),
                Some(common::link_button(
                    "dash-review",
                    t("finance.profitLoss.reviewExpenses"),
                    "/finance/expenses",
                )),
                cx,
            ));
        }
        if d.overdue_invoice_count.get() > 0 {
            notices.push(common::notice(
                IconName::TriangleAlert,
                Tone::Danger,
                t_count(
                    "finance.dashboard.overdueNotice",
                    d.overdue_invoice_count.get(),
                    &[("amount", &money(d.overdue_amount, cx))],
                ),
                Some(common::link_button(
                    "dash-invoices",
                    t("finance.dashboard.viewInvoices"),
                    "/finance/invoices",
                )),
                cx,
            ));
        }
        let net_color = if d.net_profit_mtd < 0.0 {
            cx.theme().danger
        } else {
            cx.theme().success
        };
        let outstanding_hint = if d.overdue_amount > 0.0 {
            t_args(
                "finance.dashboard.overdueHint",
                &[("amount", &money(d.overdue_amount, cx))],
            )
        } else {
            t("finance.dashboard.outstandingHint")
        };
        let tiles = widgets::tile_row(
            vec![
                widgets::stat_tile(
                    t("finance.dashboard.revenueThisMonth"),
                    money(d.total_revenue_mtd, cx),
                    Some(t("finance.dashboard.revenueHint").into()),
                    cx,
                ),
                widgets::stat_tile(
                    t("finance.dashboard.expensesThisMonth"),
                    money(d.total_expenses_mtd, cx),
                    Some(t("finance.dashboard.expensesHint").into()),
                    cx,
                ),
                widgets::card(cx)
                    .min_w(px(180.))
                    .flex_1()
                    .gap_1()
                    .child(widgets::muted(
                        t("finance.dashboard.netProfitThisMonth"),
                        cx,
                    ))
                    .child(
                        div()
                            .text_2xl()
                            .font_semibold()
                            .text_start(cx)
                            .text_color(net_color)
                            .child(money(d.net_profit_mtd, cx)),
                    ),
                widgets::stat_tile(
                    t("finance.dashboard.outstanding"),
                    money(d.total_receivable, cx),
                    Some(outstanding_hint.into()),
                    cx,
                ),
            ],
            cx,
        );
        let has_chart = d
            .monthly
            .iter()
            .any(|m| m.revenue > 0.0 || m.expenses > 0.0);
        let chart = common::section(t("finance.dashboard.revenueVsExpenses"), cx)
            .flex_1()
            .min_w(px(320.))
            .child(if has_chart {
                self.chart(d, cx)
            } else {
                widgets::muted(t("finance.dashboard.chartEmpty"), cx).into_any_element()
            });
        let activity = common::section(t("finance.dashboard.recentActivity"), cx)
            .flex_1()
            .min_w(px(320.))
            .children(if d.recent_activity.is_empty() {
                vec![widgets::muted(t("finance.dashboard.activityEmpty"), cx).into_any_element()]
            } else {
                d.recent_activity
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        let income = a.kind == "payment";
                        let to = if income {
                            format!("/finance/invoices/{}", a.id)
                        } else {
                            format!("/finance/expenses/{}", a.id)
                        };
                        let sub = if income {
                            t("finance.dashboard.invoicePaid")
                        } else {
                            expense_status_label(&a.status)
                        };
                        let amount = if income {
                            format!("+{}", money(a.amount, cx))
                        } else {
                            money(a.amount, cx)
                        };
                        h_flex()
                            .id(SharedString::from(format!("act-{i}")))
                            .flex_row_dir(cx)
                            .gap_3()
                            .py_2()
                            .items_center()
                            .cursor_pointer()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .child(
                                Icon::new(if income {
                                    IconName::ArrowDownLeft
                                } else {
                                    IconName::ArrowUpRight
                                })
                                .size_4()
                                .text_color(if income {
                                    cx.theme().success
                                } else {
                                    cx.theme().danger
                                }),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_sm()
                                            .truncate()
                                            .text_start(cx)
                                            .child(a.description.clone()),
                                    )
                                    .child(
                                        widgets::muted(
                                            format!("{} · {}", common::day(&a.date), sub),
                                            cx,
                                        )
                                        .text_xs(),
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .when(income, |d| d.text_color(cx.theme().success))
                                    .child(amount),
                            )
                            .on_click(move |_, _, cx| navigate(to.clone(), cx))
                            .into_any_element()
                    })
                    .collect()
            });
        let overdue = (!d.overdue_invoices.is_empty()).then(|| {
            common::section(
                format!(
                    "{} ({})",
                    t("finance.overdue.title"),
                    d.overdue_invoices.len()
                ),
                cx,
            )
            .children(d.overdue_invoices.iter().take(6).map(|inv| {
                let to = format!("/finance/invoices/{}", inv.id);
                let number = if inv.invoice_number.is_empty() {
                    inv.id.to_string()
                } else {
                    inv.invoice_number.clone()
                };
                h_flex()
                    .id(SharedString::from(format!("overdue-{}", inv.id)))
                    .flex_row_dir(cx)
                    .justify_between()
                    .py_1()
                    .cursor_pointer()
                    .child(
                        v_flex()
                            .child(
                                div()
                                    .text_sm()
                                    .text_start(cx)
                                    .child(format!("{number} · {}", inv.client_name)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().danger)
                                    .text_start(cx)
                                    .child(t_count(
                                        "finance.overdue.daysOverdue",
                                        inv.days_overdue.get(),
                                        &[],
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .child(money(inv.amount_due, cx)),
                    )
                    .on_click(move |_, _, cx| navigate(to.clone(), cx))
            }))
        });
        v_flex()
            .gap_4()
            .children(notices)
            .child(tiles)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .items_start()
                    .gap_4()
                    .child(chart)
                    .child(activity),
            )
            .children(overdue)
            .into_any_element()
    }
}

fn month_label(key: &str) -> String {
    format!("{key}-01")
        .parse::<jiff::civil::Date>()
        .map(|d| match rtylr_core::i18n::language() {
            rtylr_core::Language::En => d.strftime("%b").to_string(),
            _ => d.strftime("%m/%y").to_string(),
        })
        .unwrap_or_else(|_| key.to_string())
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.data.ready().map(|d| self.body(d, cx));
        let body = common::show(
            &self.data,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "finance-dashboard",
            widgets::page_header(t("financeNav.dashboard"), None, vec![], cx),
            body,
        )
    }
}
