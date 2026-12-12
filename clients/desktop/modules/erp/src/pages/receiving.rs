//! `/erp/receiving`: receive line items against open purchase orders (web
//! `Receiving.tsx`).

use super::purchasing::{
    all_orders, all_products, all_suppliers, po_label, product_name, supplier_name, PoStatus,
};
use contracts::erp::product::v1::Product;
use contracts::erp::purchase_order::v1::{
    PurchaseOrder, PurchaseOrderItem, PurchaseOrderServiceClient, UpdatePurchaseOrderStatusBody,
};
use contracts::erp::supplier::v1::Supplier;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::Icon;
use rtylr_ui::prelude::*;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| ReceivingPage::new(window, cx)).into()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReceiveLine {
    /// The order's own line, sent back with the new received quantity.
    pub item: PurchaseOrderItem,
    pub expected: f64,
    pub received: f64,
    /// Already booked into stock; the server refuses to lower a line below it.
    pub previously: f64,
}

/// Seeds the stepper: lines nothing has been received for start at the
/// ordered quantity, as on the web.
pub(crate) fn seed_lines(items: &[PurchaseOrderItem]) -> Vec<ReceiveLine> {
    items
        .iter()
        .map(|i| ReceiveLine {
            item: i.clone(),
            expected: i.quantity_ordered,
            received: if i.quantity_received > 0.0 {
                i.quantity_received
            } else {
                i.quantity_ordered
            },
            previously: i.quantity_received,
        })
        .collect()
}

/// Steps a line, kept between what is already booked and what was ordered.
pub(crate) fn adjust(line: &mut ReceiveLine, delta: f64) {
    line.received = (line.received + delta)
        .max(line.previously)
        .min(line.expected);
}

#[derive(Debug, PartialEq)]
pub(crate) struct Receipt {
    pub status: &'static str,
    /// Units ordered but not received.
    pub variance: f64,
    pub items: Vec<PurchaseOrderItem>,
}

/// The web's `completeReceipt` checks; errors are translation keys.
pub(crate) fn receipt(lines: &[ReceiveLine]) -> Result<Receipt, &'static str> {
    if lines.is_empty() {
        return Err("erp.receiving.validation.noItems");
    }
    if lines.iter().any(|l| l.received > l.expected) {
        return Err("erp.receiving.validation.overReceived");
    }
    // The server derives partial vs received from the quantities and only
    // reads them for the received status.
    let status = if lines.iter().any(|l| l.received > 0.0) {
        "received"
    } else {
        "approved"
    };
    Ok(Receipt {
        status,
        variance: lines.iter().map(|l| l.expected - l.received).sum(),
        items: lines
            .iter()
            .map(|l| PurchaseOrderItem {
                quantity_ordered: l.expected,
                quantity_received: l.received,
                ..l.item.clone()
            })
            .collect(),
    })
}

pub struct ReceivingPage {
    orders: Loadable<Vec<PurchaseOrder>>,
    suppliers: Vec<Supplier>,
    products: Vec<Product>,
    selected: Option<PurchaseOrder>,
    detail: Loadable<()>,
    lines: Vec<ReceiveLine>,
    saving: bool,
    _load: Option<Task<()>>,
    _lookups: Vec<Task<()>>,
    _detail: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl ReceivingPage {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            orders: Loadable::Loading,
            suppliers: vec![],
            products: vec![],
            selected: None,
            detail: Loadable::Idle,
            lines: vec![],
            saving: false,
            _load: None,
            _lookups: vec![],
            _detail: None,
            _save: None,
        };
        page.load(cx);
        // Names are a convenience; a failed lookup falls back to ids.
        page._lookups = vec![
            spawn_api(cx, all_suppliers, |this, r, _| {
                this.suppliers = r.unwrap_or_default()
            }),
            spawn_api(cx, all_products, |this, r, _| {
                this.products = r.unwrap_or_default()
            }),
        ];
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.orders = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| all_orders(c, ""),
            |this, r, _| {
                this.orders = r
                    .map(|o| {
                        o.into_iter()
                            .filter(|o| PoStatus::from_api(&o.status).is_open())
                            .collect()
                    })
                    .into()
            },
        ));
    }

    fn select(&mut self, order: PurchaseOrder, cx: &mut Context<Self>) {
        let id = order.id.get();
        self.selected = Some(order);
        self.lines.clear();
        self.load_detail(id, cx);
    }

    fn load_detail(&mut self, id: i64, cx: &mut Context<Self>) {
        self.detail = Loadable::Loading;
        self._detail = Some(spawn_api(
            cx,
            move |c| PurchaseOrderServiceClient(c).get_purchase_order(id),
            move |this, r, _| {
                if this.selected.as_ref().map(|o| o.id.get()) != Some(id) {
                    return;
                }
                match r {
                    Ok(r) => {
                        this.lines = seed_lines(&r.purchase_order.items);
                        this.detail = Loadable::Ready(());
                    }
                    Err(e) => this.detail = Loadable::Failed(e),
                }
            },
        ));
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.lines.clear();
        self.detail = Loadable::Idle;
        self._detail = None;
        cx.notify();
    }

    fn step(&mut self, ix: usize, delta: f64, cx: &mut Context<Self>) {
        if let Some(line) = self.lines.get_mut(ix) {
            adjust(line, delta);
        }
        cx.notify();
    }

    fn complete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected.as_ref().map(|o| o.id.get()) else {
            return;
        };
        let receipt = match receipt(&self.lines) {
            Ok(r) => r,
            Err(key) => {
                notify::error(window, t(key), cx);
                return;
            }
        };
        let variance = receipt.variance;
        let body = UpdatePurchaseOrderStatusBody {
            status: receipt.status.into(),
            items: receipt.items,
            // The desktop app has no picker yet: the server uses the ERP
            // Settings default warehouse.
            warehouse_id: None,
        };
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| PurchaseOrderServiceClient(c).update_purchase_order_status(id, &body),
            move |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        let msg = if variance == 0.0 {
                            t("erp.receiving.toast.completed")
                        } else {
                            let n = common_qty(variance);
                            t_count(
                                "erp.receiving.toast.completedVariance",
                                variance.round() as i64,
                                &[("count", &n)],
                            )
                        };
                        notify::success(window, msg, cx);
                        this.close(cx);
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn render_lines(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.lines.is_empty() {
            return widgets::muted(t("erp.receiving.validation.noItems"), cx).into_any_element();
        }
        v_flex()
            .gap_2()
            .children(self.lines.iter().enumerate().map(|(ix, line)| {
                let pid = line.item.product_id.get();
                let name = product_name(&self.products, pid);
                let sku = self
                    .products
                    .iter()
                    .find(|p| p.id.get() == pid)
                    .map(|p| p.sku.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| pid.to_string());
                let variance = line.received - line.expected;
                let expected = common_qty(line.expected);
                h_flex()
                    .flex_row_dir(cx)
                    .gap_3()
                    .items_center()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(cx.theme().muted)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .truncate()
                                    .text_start(cx)
                                    .child(name.clone()),
                            )
                            .child(widgets::muted(
                                format!(
                                    "{sku} / {}",
                                    t_count(
                                        "erp.receiving.expected",
                                        line.expected.round() as i64,
                                        &[("count", &expected)]
                                    )
                                ),
                                cx,
                            )),
                    )
                    .child(
                        Button::new(SharedString::from(format!("dec-{ix}")))
                            .outline()
                            .small()
                            .icon(IconName::Minus)
                            .accessibility_label(t_args(
                                "erp.receiving.decrease",
                                &[("name", &name)],
                            ))
                            .disabled(line.received <= line.previously)
                            .on_click(cx.listener(move |this, _, _, cx| this.step(ix, -1.0, cx))),
                    )
                    .child(
                        div()
                            .min_w(px(48.))
                            .text_center()
                            .font_semibold()
                            .child(common_qty(line.received)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("inc-{ix}")))
                            .outline()
                            .small()
                            .icon(IconName::Plus)
                            .accessibility_label(t_args(
                                "erp.receiving.increase",
                                &[("name", &name)],
                            ))
                            .disabled(line.received >= line.expected)
                            .on_click(cx.listener(move |this, _, _, cx| this.step(ix, 1.0, cx))),
                    )
                    .child(div().min_w(px(56.)).child(if variance == 0.0 {
                        widgets::status_tag(t("erp.receiving.ok"), Tone::Success)
                    } else {
                        widgets::status_tag(
                            format!(
                                "{}{}",
                                if variance > 0.0 { "+" } else { "" },
                                common_qty(variance)
                            ),
                            Tone::Danger,
                        )
                    }))
            }))
            .into_any_element()
    }

    fn render_selected(&self, order: &PurchaseOrder, cx: &mut Context<Self>) -> AnyElement {
        let id = order.id.get();
        let lines = match &self.detail {
            Loadable::Failed(_) => widgets::inline_error(t("erp.receiving.error.loadFailed"), cx)
                .child(
                    Button::new("detail-retry")
                        .outline()
                        .xsmall()
                        .mt_2()
                        .label(t("desktop.actions.retry"))
                        .on_click(cx.listener(move |this, _, _, cx| this.load_detail(id, cx))),
                )
                .into_any_element(),
            Loadable::Ready(()) => self.render_lines(cx),
            _ => widgets::loading_state(cx).into_any_element(),
        };
        widgets::card(cx)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .items_center()
                    .child(widgets::section_title(
                        t_args("erp.receiving.receiveFor", &[("label", &po_label(order))]),
                        cx,
                    ))
                    .child(
                        Button::new("close-receipt")
                            .ghost()
                            .small()
                            .icon(IconName::X)
                            .accessibility_label(t("erp.receiving.closeDetails"))
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
            )
            .child(lines)
            .child(
                h_flex().flex_row_dir(cx).child(
                    Button::new("mark-received")
                        .primary()
                        .small()
                        .icon(IconName::Check)
                        .label(t("erp.receiving.markReceived"))
                        .loading(self.saving)
                        .disabled(self.lines.is_empty() || self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.complete(window, cx))),
                ),
            )
            .into_any_element()
    }

    fn render_orders(&self, orders: &[PurchaseOrder], cx: &mut Context<Self>) -> AnyElement {
        if orders.is_empty() {
            return widgets::empty_state(
                IconName::PackageCheck,
                t("erp.receiving.empty.title"),
                Some(t("erp.receiving.empty.description").into()),
                Some(
                    Button::new("go-purchasing")
                        .outline()
                        .small()
                        .label(t("erp.receiving.goToPurchasing"))
                        .on_click(|_, _, cx| navigate("/erp/purchasing", cx))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element();
        }
        v_flex()
            .gap_2()
            .children(orders.iter().map(|o| {
                let status = PoStatus::from_api(&o.status);
                let order = o.clone();
                let expected = o
                    .expected_delivery
                    .as_deref()
                    .map(format::date)
                    .unwrap_or_else(|| "—".into());
                let summary = if o.items.is_empty() {
                    format!("{} {expected}", t("erp.purchasing.columns.expected"))
                } else {
                    t_args(
                        "erp.receiving.orderSummary",
                        &[("count", &o.items.len().to_string()), ("date", &expected)],
                    )
                };
                widgets::card(cx)
                    .id(SharedString::from(format!("open-po-{}", o.id.get())))
                    .py_3()
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().accent))
                    .on_click(cx.listener(move |this, _, _, cx| this.select(order.clone(), cx)))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_3()
                            .items_center()
                            .child(
                                Icon::new(IconName::PackageCheck)
                                    .size_5()
                                    .text_color(cx.theme().primary),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_medium()
                                            .truncate()
                                            .text_start(cx)
                                            .child(format!(
                                                "{} / {}",
                                                po_label(o),
                                                supplier_name(&self.suppliers, o.supplier_id.get())
                                            )),
                                    )
                                    .child(widgets::muted(summary, cx)),
                            )
                            .child(widgets::status_tag(status.label(), status.tone())),
                    )
            }))
            .into_any_element()
    }
}

fn common_qty(v: f64) -> String {
    crate::common::qty(v)
}

impl Render for ReceivingPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.selected.clone() {
            Some(order) => self.render_selected(&order, cx),
            None => {
                let ready = self
                    .orders
                    .ready()
                    .cloned()
                    .map(|o| self.render_orders(&o, cx));
                crate::common::show(
                    &self.orders,
                    ready,
                    cx.listener(|this, _, _, cx| this.load(cx)),
                    cx,
                )
            }
        };
        widgets::page(
            "erp-receiving",
            widgets::page_header(
                t("erp.receiving.title"),
                Some(t("erp.receiving.description").into()),
                vec![],
                cx,
            ),
            widgets::readable(900., cx).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{adjust, receipt, seed_lines};
    use rtylr_api::contracts::erp::purchase_order::v1::PurchaseOrderItem;

    fn item(id: i64, ordered: f64, received: f64) -> PurchaseOrderItem {
        PurchaseOrderItem {
            id: id.into(),
            product_id: 9.into(),
            quantity_ordered: ordered,
            quantity_received: received,
            unit_cost: 2.5,
            ..Default::default()
        }
    }

    #[test]
    fn steps_stay_between_booked_and_ordered() {
        let mut lines = seed_lines(&[item(1, 10.0, 0.0), item(2, 5.0, 3.0)]);
        assert_eq!(lines[0].received, 10.0);
        assert_eq!(lines[1].received, 3.0);
        adjust(&mut lines[0], 1.0);
        assert_eq!(lines[0].received, 10.0);
        adjust(&mut lines[1], -1.0);
        assert_eq!(lines[1].received, 3.0);
        adjust(&mut lines[1], 1.0);
        assert_eq!(lines[1].received, 4.0);
    }

    #[test]
    fn receipt_reports_variance_and_keeps_line_details() {
        let mut lines = seed_lines(&[item(1, 10.0, 0.0), item(2, 5.0, 3.0)]);
        adjust(&mut lines[0], -4.0);
        let r = receipt(&lines).unwrap();
        assert_eq!(r.status, "received");
        assert_eq!(r.variance, 6.0);
        assert_eq!(r.items[0].quantity_received, 6.0);
        assert_eq!(r.items[0].unit_cost, 2.5);
        assert_eq!(r.items[1].id.get(), 2);
    }

    #[test]
    fn receipt_refuses_empty_and_over_received_orders() {
        assert_eq!(
            receipt(&[]).unwrap_err(),
            "erp.receiving.validation.noItems"
        );
        let mut lines = seed_lines(&[item(1, 2.0, 0.0)]);
        lines[0].received = 3.0;
        assert_eq!(
            receipt(&lines).unwrap_err(),
            "erp.receiving.validation.overReceived"
        );
        lines[0].received = 0.0;
        assert_eq!(receipt(&lines).unwrap().status, "approved");
    }
}
