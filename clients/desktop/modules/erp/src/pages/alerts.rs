//! `/erp/alerts`: every product under its low-stock threshold (web
//! `LowStockAlerts.tsx`).

use crate::common::{self, LIST_LIMIT};
use contracts::erp::inventory::v1::{
    GetLowStockQuery, InventoryReportItem, InventoryServiceClient,
};
use gpui_kit::component::{button::Button, Icon};
use rtylr_ui::prelude::*;

/// Stock at or below this is critical rather than low (web threshold).
pub(crate) const CRITICAL_STOCK: f64 = 5.0;

pub(crate) fn is_critical(stock: f64) -> bool {
    stock <= CRITICAL_STOCK
}

pub fn build(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    cx.new(AlertsPage::new).into()
}

pub struct AlertsPage {
    items: Loadable<Vec<InventoryReportItem>>,
    _load: Option<Task<()>>,
}

impl AlertsPage {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            items: Loadable::Loading,
            _load: None,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.items = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| {
                common::fetch_all(c, |c, offset| {
                    let r = InventoryServiceClient(c).get_low_stock(&GetLowStockQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(offset),
                    })?;
                    Ok((r.items, r.has_more))
                })
            },
            |this, r, _| this.items = r.into(),
        ));
    }

    fn render_list(&self, items: &[InventoryReportItem], cx: &mut Context<Self>) -> AnyElement {
        if items.is_empty() {
            return widgets::empty_state(
                IconName::CircleCheck,
                t("erp.lowStockAlerts.empty.title"),
                Some(t("erp.lowStockAlerts.empty.description").into()),
                Some(
                    Button::new("view-inventory")
                        .outline()
                        .small()
                        .label(t("erp.lowStockAlerts.viewInventory"))
                        .on_click(|_, _, cx| navigate("/erp/inventory", cx))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element();
        }
        v_flex()
            .w_full()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .overflow_hidden()
            .children(items.iter().enumerate().map(|(ix, item)| {
                let color = if is_critical(item.stock_quantity) {
                    cx.theme().danger
                } else {
                    cx.theme().warning
                };
                let path = format!("/erp/products/{}", item.product_id);
                h_flex()
                    .id(("alert", ix))
                    .flex_row_dir(cx)
                    .gap_3()
                    .items_center()
                    .px_4()
                    .py_3()
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().accent))
                    .when(ix > 0, |d| d.border_t_1().border_color(cx.theme().border))
                    .on_click(move |_, _, cx| navigate(path.clone(), cx))
                    .child(
                        div()
                            .size_9()
                            .flex_none()
                            .rounded_lg()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(color.opacity(0.12))
                            .child(Icon::new(IconName::TriangleAlert).small().text_color(color)),
                    )
                    .child(div().flex_1().min_w_0().child(super::inventory::two_line(
                        item.product_name.clone(),
                        Some(item.sku.clone().into()),
                        cx,
                    )))
                    .child(
                        v_flex()
                            .items_end()
                            .child(
                                div().text_sm().font_bold().text_color(color).child(
                                    format!("{} {}", common::qty(item.stock_quantity), item.unit)
                                        .trim()
                                        .to_string(),
                                ),
                            )
                            .child(widgets::muted(
                                t_args(
                                    "desktopErp.alerts.min",
                                    &[("value", &common::qty(item.low_stock_threshold))],
                                ),
                                cx,
                            )),
                    )
            }))
            .into_any_element()
    }
}

impl Render for AlertsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subtitle = self.items.ready().map(|i| {
            let n = i.len() as i64;
            SharedString::from(t_count(
                "desktopErp.alerts.subtitle",
                n,
                &[("count", &n.to_string())],
            ))
        });
        let ready = self
            .items
            .ready()
            .cloned()
            .map(|i| self.render_list(&i, cx));
        let body = common::show(
            &self.items,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-alerts",
            widgets::page_header(t("erpNav.lowStockAlerts"), subtitle, vec![], cx),
            body,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::is_critical;

    #[test]
    fn five_units_or_fewer_is_critical() {
        assert!(is_critical(5.0));
        assert!(is_critical(0.0));
        assert!(!is_critical(5.5));
    }
}
