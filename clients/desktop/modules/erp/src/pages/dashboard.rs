//! `/erp`: the operations overview (web `Dashboard.tsx`).

use super::alerts::is_critical;
use crate::common;
use contracts::erp::product::v1::{
    GetDashboardResponse, ListProductsQuery, Product, ProductServiceClient,
};
use contracts::hub::activity::v1::{ActivityEntry, ActivityServiceClient, ListActivityQuery};
use gpui_kit::component::Icon;
use rtylr_ui::prelude::*;

pub fn build(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    cx.new(DashboardPage::new).into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ago {
    JustNow,
    Minutes(i64),
    Hours(i64),
    Days(i64),
    /// Older than a week: show the date.
    Date,
}

/// Bucketing of the web's `timeAgo`, from seconds elapsed.
pub(crate) fn ago(seconds: i64) -> Ago {
    match seconds {
        s if s < 60 => Ago::JustNow,
        s if s < 3_600 => Ago::Minutes(s / 60),
        s if s < 86_400 => Ago::Hours(s / 3_600),
        s if s < 604_800 => Ago::Days(s / 86_400),
        _ => Ago::Date,
    }
}

fn time_ago(raw: &str) -> String {
    let Ok(then) = raw.trim().parse::<jiff::Timestamp>() else {
        return format::date(raw);
    };
    let secs = jiff::Timestamp::now().as_second() - then.as_second();
    let n = |key: &str, v: i64| t_args(key, &[("count", &v.to_string())]);
    match ago(secs) {
        Ago::JustNow => t("desktopErp.dashboard.justNow"),
        Ago::Minutes(m) => n("desktopErp.dashboard.minutesAgo", m),
        Ago::Hours(h) => n("desktopErp.dashboard.hoursAgo", h),
        Ago::Days(d) => n("desktopErp.dashboard.daysAgo", d),
        Ago::Date => format::date(raw),
    }
}

/// Purchase-order status label and colour, as on the web dashboard.
pub(crate) fn po_status(status: &str) -> (String, Tone) {
    let s = status.to_lowercase();
    let tone = match s.as_str() {
        "received" => Tone::Success,
        "sent" | "approved" | "partial" => Tone::Info,
        "pending_approval" => Tone::Warning,
        _ => Tone::Neutral,
    };
    let key = format!("erp.purchasing.status.{s}");
    let label = if matches!(
        s.as_str(),
        "draft" | "sent" | "approved" | "partial" | "received" | "cancelled"
    ) {
        t(&key)
    } else {
        title_case(&s)
    };
    (label, tone)
}

fn title_case(s: &str) -> String {
    s.split(['_', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub struct DashboardPage {
    stats: Loadable<GetDashboardResponse>,
    products: Loadable<Vec<Product>>,
    activity: Loadable<Vec<ActivityEntry>>,
    _tasks: Vec<Task<()>>,
    _currency: Option<Task<()>>,
}

impl DashboardPage {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            stats: Loadable::Loading,
            products: Loadable::Loading,
            activity: Loadable::Loading,
            _tasks: vec![],
            _currency: common::ensure_currency(cx),
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.stats = Loadable::Loading;
        self.products = Loadable::Loading;
        self.activity = Loadable::Loading;
        self._tasks = vec![
            spawn_api(
                cx,
                |c| ProductServiceClient(c).get_dashboard(),
                |this, r, _| this.stats = r.into(),
            ),
            spawn_api(
                cx,
                |c| {
                    ProductServiceClient(c).list_products(&ListProductsQuery {
                        search: Some(String::new()),
                        category_id: Some(Int64(0)),
                        limit: Some(5),
                        offset: Some(0),
                    })
                },
                |this, r, _| this.products = r.map(|r| r.products).into(),
            ),
            spawn_api(
                cx,
                |c| {
                    ActivityServiceClient(c).list_activity(&ListActivityQuery {
                        limit: Some(8),
                        offset: None,
                    })
                },
                |this, r, _| this.activity = r.map(|r| r.activities).into(),
            ),
        ];
    }

    fn stat(
        id: &'static str,
        label: String,
        value: String,
        hint: Option<(String, bool)>,
        icon: IconName,
        to: &'static str,
        cx: &App,
    ) -> AnyElement {
        widgets::card(cx)
            .id(id)
            .flex_1()
            .min_w(px(200.))
            .cursor_pointer()
            .hover(|s| s.border_color(cx.theme().primary.opacity(0.4)))
            .on_click(move |_, _, cx| navigate(to, cx))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .items_center()
                    .child(widgets::muted(label, cx))
                    .child(
                        div()
                            .size_7()
                            .rounded_lg()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(cx.theme().primary.opacity(0.1))
                            .child(Icon::new(icon).small().text_color(cx.theme().primary)),
                    ),
            )
            .child(div().text_2xl().font_bold().text_start(cx).child(value))
            .when_some(hint, |d, (h, good)| {
                d.child(
                    div()
                        .text_xs()
                        .text_start(cx)
                        .text_color(if good {
                            cx.theme().success
                        } else {
                            cx.theme().danger
                        })
                        .child(h),
                )
            })
            .into_any_element()
    }

    fn panel(
        title: String,
        icon: IconName,
        color: Hsla,
        badge: Option<AnyElement>,
        body: AnyElement,
        cx: &App,
    ) -> Div {
        widgets::card(cx)
            .flex_1()
            .min_w(px(260.))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .items_center()
                    .child(Icon::new(icon).small().text_color(color))
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .font_semibold()
                            .text_start(cx)
                            .child(title),
                    )
                    .children(badge),
            )
            .child(body)
    }

    fn ranked(items: Vec<(String, Option<String>)>, empty: String, cx: &App) -> AnyElement {
        if items.is_empty() {
            return widgets::muted(empty, cx).into_any_element();
        }
        v_flex()
            .gap_1p5()
            .children(items.into_iter().enumerate().map(|(i, (name, extra))| {
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .text_xs()
                    .child(
                        div()
                            .w(px(16.))
                            .text_color(cx.theme().muted_foreground)
                            .child((i + 1).to_string()),
                    )
                    .child(div().flex_1().truncate().text_start(cx).child(name))
                    .children(extra.map(|e| div().text_color(cx.theme().muted_foreground).child(e)))
            }))
            .into_any_element()
    }

    fn partial_error(cx: &App) -> AnyElement {
        div()
            .text_xs()
            .text_color(cx.theme().danger)
            .text_start(cx)
            .child(t("erpErrors.generic"))
            .into_any_element()
    }

    fn render_body(&self, s: &GetDashboardResponse, cx: &mut Context<Self>) -> AnyElement {
        let critical = s
            .low_stock_items
            .iter()
            .filter(|i| is_critical(i.current_stock))
            .count() as i64;
        let stats = widgets::tile_row(
            vec![
                div().flex_1().min_w(px(200.)).flex().child(Self::stat(
                    "stat-products",
                    t("erp.dashboard.totalProducts"),
                    s.total_products.to_string(),
                    None,
                    IconName::Package,
                    "/erp/inventory",
                    cx,
                )),
                div().flex_1().min_w(px(200.)).flex().child(Self::stat(
                    "stat-low",
                    t("erp.dashboard.lowStockItems"),
                    s.low_stock_count.to_string(),
                    Some((
                        t_count(
                            "erp.dashboard.criticalCount",
                            critical,
                            &[("count", &critical.to_string())],
                        ),
                        false,
                    )),
                    IconName::TriangleAlert,
                    "/erp/alerts",
                    cx,
                )),
                div().flex_1().min_w(px(200.)).flex().child(Self::stat(
                    "stat-pending",
                    t("erp.dashboard.pendingOrders"),
                    s.pending_orders.to_string(),
                    Some((t("erp.dashboard.needsReview"), true)),
                    IconName::ShoppingCart,
                    "/erp/purchasing",
                    cx,
                )),
                div().flex_1().min_w(px(200.)).flex().child(Self::stat(
                    "stat-suppliers",
                    t("erp.dashboard.totalSuppliers"),
                    s.total_suppliers.to_string(),
                    None,
                    IconName::Users,
                    "/erp/suppliers",
                    cx,
                )),
            ],
            cx,
        );

        let value = Self::panel(
            t("erp.dashboard.inventoryValue"),
            IconName::TrendingUp,
            cx.theme().success,
            None,
            v_flex()
                .child(
                    div()
                        .text_2xl()
                        .font_bold()
                        .text_start(cx)
                        .child(common::money(s.inventory_value, cx)),
                )
                .child(widgets::muted(t("desktopErp.dashboard.valueHint"), cx))
                .into_any_element(),
            cx,
        );
        let top_items = Self::panel(
            t("erp.dashboard.topItems"),
            IconName::Package,
            cx.theme().primary,
            None,
            match &self.products {
                Loadable::Ready(p) => Self::ranked(
                    p.iter().take(5).map(|p| (p.name.clone(), None)).collect(),
                    t("erp.dashboard.noProducts"),
                    cx,
                ),
                Loadable::Failed(_) => Self::partial_error(cx),
                _ => widgets::muted(t("common.loading"), cx).into_any_element(),
            },
            cx,
        );
        let top_categories = Self::panel(
            t("erp.dashboard.topCategories"),
            IconName::Tags,
            cx.theme().primary,
            None,
            Self::ranked(
                s.top_categories
                    .iter()
                    .take(5)
                    .map(|c| (c.name.clone(), Some(c.product_count.to_string())))
                    .collect(),
                t("erp.dashboard.noCategories"),
                cx,
            ),
            cx,
        );
        let activity = Self::panel(
            t("erp.dashboard.recentActivity"),
            IconName::Activity,
            cx.theme().info,
            None,
            match &self.activity {
                Loadable::Ready(a) if a.is_empty() => {
                    widgets::muted(t("erp.dashboard.noRecentActivity"), cx).into_any_element()
                }
                Loadable::Ready(a) => v_flex()
                    .gap_2()
                    .children(a.iter().take(5).map(|a| {
                        let icon = match a.entity_type.as_str() {
                            "order" => IconName::ShoppingCart,
                            "product" => IconName::Package,
                            "transfer" => IconName::TrendingUp,
                            "supplier" => IconName::Users,
                            _ => IconName::Activity,
                        };
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_2()
                            .items_start()
                            .child(
                                Icon::new(icon)
                                    .xsmall()
                                    .mt_1()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_medium()
                                            .truncate()
                                            .text_start(cx)
                                            .child(a.description.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .text_start(cx)
                                            .child(time_ago(&a.created_at)),
                                    ),
                            )
                    }))
                    .into_any_element(),
                Loadable::Failed(_) => Self::partial_error(cx),
                _ => widgets::muted(t("common.loading"), cx).into_any_element(),
            },
            cx,
        );

        let low_badge = widgets::status_tag(
            t_count(
                "desktopErp.dashboard.itemsCount",
                s.low_stock_count as i64,
                &[("count", &s.low_stock_count.to_string())],
            ),
            Tone::Danger,
        )
        .into_any_element();
        let low_stock = Self::panel(
            t("erp.dashboard.lowStockAlert"),
            IconName::TrendingDown,
            cx.theme().danger,
            Some(low_badge),
            if s.low_stock_items.is_empty() {
                widgets::muted(t("erp.dashboard.noLowStockItems"), cx).into_any_element()
            } else {
                v_flex()
                    .gap_1()
                    .children(s.low_stock_items.iter().take(5).enumerate().map(|(ix, i)| {
                        let path = format!("/erp/products/{}", i.product_id);
                        h_flex()
                            .id(("low", ix))
                            .flex_row_dir(cx)
                            .items_center()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(cx.theme().muted)
                            .cursor_pointer()
                            .on_click(move |_, _, cx| navigate(path.clone(), cx))
                            .child(div().flex_1().min_w_0().child(super::inventory::two_line(
                                i.name.clone(),
                                Some(i.sku.clone().into()),
                                cx,
                            )))
                            .child(
                                div()
                                    .w(px(64.))
                                    .text_center()
                                    .text_sm()
                                    .font_bold()
                                    .text_color(if is_critical(i.current_stock) {
                                        cx.theme().danger
                                    } else {
                                        cx.theme().warning
                                    })
                                    .child(common::qty(i.current_stock)),
                            )
                            .child(
                                div()
                                    .w(px(64.))
                                    .text_end(cx)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(common::qty(i.reorder_point)),
                            )
                    }))
                    .into_any_element()
            },
            cx,
        );
        let orders = Self::panel(
            t("erp.dashboard.recentPurchaseOrders"),
            IconName::Clock,
            cx.theme().primary,
            None,
            if s.recent_orders.is_empty() {
                widgets::muted(t("erp.dashboard.noPurchaseOrders"), cx).into_any_element()
            } else {
                v_flex()
                    .gap_1()
                    .children(s.recent_orders.iter().take(3).map(|o| {
                        let (label, tone) = po_status(&o.status);
                        h_flex()
                            .flex_row_dir(cx)
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(cx.theme().muted)
                            .child(div().flex_1().min_w_0().child(super::inventory::two_line(
                                o.po_number.clone(),
                                Some(format::date(&o.created_at).into()),
                                cx,
                            )))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .truncate()
                                    .text_start(cx)
                                    .child(o.supplier_name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .child(common::money(o.total, cx)),
                            )
                            .child(widgets::status_tag(label, tone))
                    }))
                    .into_any_element()
            },
            cx,
        );

        v_flex()
            .gap_4()
            .child(stats)
            .child(widgets::tile_row(
                vec![value, top_items, top_categories, activity],
                cx,
            ))
            .child(widgets::tile_row(vec![low_stock, orders], cx))
            .into_any_element()
    }
}

impl Render for DashboardPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = vec![];
        if can(cx, "erp:products:create") {
            actions.push(
                common::primary_button(
                    "dashboard-new-product",
                    t("erp.dashboard.newProduct"),
                    IconName::PackagePlus,
                )
                .on_click(|_, _, cx| navigate("/erp/products/new", cx))
                .into_any_element(),
            );
        }
        let ready = self
            .stats
            .ready()
            .cloned()
            .map(|s| self.render_body(&s, cx));
        let body = common::show(
            &self.stats,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-dashboard",
            widgets::page_header(
                t("erp.dashboard.inventoryOverview"),
                Some(format::date(&format::today().to_string()).into()),
                actions,
                cx,
            ),
            body,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{ago, title_case, Ago};

    #[test]
    fn time_ago_buckets_match_the_web() {
        assert_eq!(ago(30), Ago::JustNow);
        assert_eq!(ago(150), Ago::Minutes(2));
        assert_eq!(ago(7_200), Ago::Hours(2));
        assert_eq!(ago(3 * 86_400), Ago::Days(3));
        assert_eq!(ago(8 * 86_400), Ago::Date);
    }

    #[test]
    fn unknown_statuses_are_title_cased() {
        assert_eq!(title_case("pending_approval"), "Pending Approval");
    }
}
