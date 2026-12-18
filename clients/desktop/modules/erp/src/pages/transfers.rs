//! `/erp/transfers`: stock transfers between warehouses, with a draft form
//! and a receive action (web `StockTransfers.tsx`).

use crate::common::{self, Choice, ChoiceSelect, LIST_LIMIT};
use contracts::erp::product::v1::{ListProductsQuery, ProductServiceClient};
use contracts::erp::stock_transfer::v1::{
    CreateStockTransferItemRequest, CreateStockTransferRequest, ListStockTransfersQuery,
    StockTransfer, StockTransferServiceClient,
};
use contracts::erp::warehouse::v1::{ListWarehousesQuery, WarehouseServiceClient};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    select::{Select, SelectState},
    Icon,
};
use rtylr_ui::prelude::*;

const PAGE_SIZE: usize = 50;
const PERM_TRANSFER: &str = "erp:inventory:transfer";

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| TransfersPage::new(window, cx)).into()
}

// ------------------------------------------------------------ pure logic

/// One line of the draft form as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftItem {
    pub product_id: Option<String>,
    pub quantity: String,
}

/// The web's `toStockTransferItems`: keeps lines with a product and a
/// positive, finite quantity.
pub fn to_transfer_items(items: &[DraftItem]) -> Vec<(i64, f64)> {
    items
        .iter()
        .filter_map(|i| {
            let id: i64 = i.product_id.as_deref()?.trim().parse().ok()?;
            let qty = common::parse_num(&i.quantity).ok()??;
            (id > 0 && qty > 0.0).then_some((id, qty))
        })
        .collect()
}

/// Draft checks in the web's order; `Err` is the translation key.
pub fn validate_transfer(
    from: Option<&str>,
    to: Option<&str>,
    items: &[(i64, f64)],
) -> Result<(i64, i64), &'static str> {
    let (Some(from), Some(to)) = (
        from.and_then(|v| v.parse::<i64>().ok()),
        to.and_then(|v| v.parse::<i64>().ok()),
    ) else {
        return Err("erp.stockTransfers.warehousesRequired");
    };
    if from == to {
        return Err("erp.stockTransfers.warehousesMustDiffer");
    }
    if items.is_empty() {
        return Err("erp.stockTransfers.itemRequired");
    }
    Ok((from, to))
}

/// Only drafts and transfers on the way can be received.
pub fn can_receive(status: &str) -> bool {
    matches!(status, "draft" | "in_transit")
}

fn status_label(status: &str) -> String {
    match status {
        "draft" => t("desktopErp.transfers.status.draft"),
        "in_transit" => t("desktopErp.transfers.status.inTransit"),
        "received" => t("desktopErp.transfers.status.received"),
        "cancelled" => t("desktopErp.transfers.status.cancelled"),
        other => other.to_string(),
    }
}

fn status_tone(status: &str) -> Tone {
    match status {
        "received" => Tone::Success,
        "in_transit" => Tone::Info,
        "cancelled" => Tone::Danger,
        _ => Tone::Neutral,
    }
}

// ------------------------------------------------------------------ view

struct Line {
    product: ChoiceSelect,
    quantity: Entity<InputState>,
}

struct TransferForm {
    from: ChoiceSelect,
    to: ChoiceSelect,
    notes: Entity<InputState>,
    lines: Vec<Line>,
    error: Option<String>,
}

type Named = Vec<(i64, String)>;

pub struct TransfersPage {
    page: usize,
    transfers: Loadable<(Vec<StockTransfer>, bool)>,
    warehouses: Loadable<Named>,
    /// Products as picker options, `name (sku)`.
    products: Loadable<Vec<Choice>>,
    form: Option<TransferForm>,
    saving: bool,
    receiving: Option<i64>,
    _load: Option<Task<()>>,
    _warehouses: Option<Task<()>>,
    _products: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl TransfersPage {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            page: 1,
            transfers: Loadable::Loading,
            warehouses: Loadable::Loading,
            products: Loadable::Idle,
            form: None,
            saving: false,
            receiving: None,
            _load: None,
            _warehouses: None,
            _products: None,
            _save: None,
        };
        page.load(cx);
        page.load_warehouses(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.transfers = Loadable::Loading;
        let page = self.page as i64;
        self._load = Some(spawn_api(
            cx,
            move |c| {
                StockTransferServiceClient(c)
                    .list_stock_transfers(&ListStockTransfersQuery {
                        page: Some(page),
                        page_size: Some(PAGE_SIZE as i64),
                    })
                    .map(|r| (r.stock_transfers, r.has_more))
            },
            |this, r, _| this.transfers = r.into(),
        ));
    }

    fn load_warehouses(&mut self, cx: &mut Context<Self>) {
        self.warehouses = Loadable::Loading;
        self._warehouses = Some(spawn_api(
            cx,
            |c| {
                common::fetch_all(c, |c, offset| {
                    let r = WarehouseServiceClient(c).list_warehouses(&ListWarehousesQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(offset),
                    })?;
                    Ok((
                        r.warehouses
                            .into_iter()
                            .map(|w| (w.id.get(), w.name))
                            .collect(),
                        r.has_more,
                    ))
                })
            },
            |this, r, _| this.warehouses = r.into(),
        ));
    }

    fn load_products(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.products = Loadable::Loading;
        self._products = Some(spawn_api_in(
            window,
            cx,
            |c| {
                common::fetch_all(c, |c, offset| {
                    let r = ProductServiceClient(c).list_products(&ListProductsQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(offset),
                        ..Default::default()
                    })?;
                    let items = r
                        .products
                        .into_iter()
                        .map(|p| {
                            let id = p.id.get();
                            let name = if p.name.is_empty() {
                                t_args("erp.purchasing.productFallback", &[("id", &id.to_string())])
                            } else {
                                p.name
                            };
                            let title = if p.sku.is_empty() {
                                name
                            } else {
                                format!("{name} ({})", p.sku)
                            };
                            Choice::new(id.to_string(), title)
                        })
                        .collect();
                    Ok((items, r.has_more))
                })
            },
            |this, r, window, cx| {
                this.products = r.into();
                this.refresh_product_choices(window, cx);
            },
        ));
    }

    fn warehouse_choices(&self) -> Vec<Choice> {
        self.warehouses
            .ready()
            .map(|ws| {
                ws.iter()
                    .map(|(id, name)| Choice::new(id.to_string(), name.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn warehouse_name(&self, id: i64) -> String {
        self.warehouses
            .ready()
            .and_then(|ws| common::name_of(ws, id).map(str::to_string))
            .unwrap_or_else(|| {
                t_args(
                    "desktopErp.transfers.warehouseFallback",
                    &[("id", &id.to_string())],
                )
            })
    }

    fn product_select(&self, window: &mut Window, cx: &mut Context<Self>) -> ChoiceSelect {
        let items = self.products.ready().cloned().unwrap_or_default();
        cx.new(|cx| SelectState::new(items, None, window, cx).searchable(true))
    }

    fn refresh_product_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.products.ready().cloned().unwrap_or_default();
        if let Some(form) = &self.form {
            for line in &form.lines {
                let keep = common::selected(&line.product, cx);
                common::set_choices(&line.product, items.clone(), keep, window, cx);
            }
        }
    }

    fn new_line(&self, window: &mut Window, cx: &mut Context<Self>) -> Line {
        Line {
            product: self.product_select(window, cx),
            quantity: common::input(window, cx, t("erpCommon.qtyShort"), ""),
        }
    }

    fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.new_line(window, cx);
        self.form = Some(TransferForm {
            from: common::select(window, cx, self.warehouse_choices(), None),
            to: common::select(window, cx, self.warehouse_choices(), None),
            notes: common::input(window, cx, t("erpCommon.notesOptional"), ""),
            lines: vec![line],
            error: None,
        });
        if !matches!(self.products, Loadable::Ready(_) | Loadable::Loading) {
            self.load_products(window, cx);
        }
        cx.notify();
    }

    fn reload_form_sources(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.warehouses.error().is_some() {
            self.load_warehouses(cx);
        }
        if self.products.error().is_some() {
            self.load_products(window, cx);
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sources_ready = self.warehouses.ready().is_some() && self.products.ready().is_some();
        let Some(form) = self.form.as_mut() else {
            return;
        };
        if !sources_ready {
            form.error = Some(t("erp.stockTransfers.reloadBeforeCreate"));
            cx.notify();
            return;
        }
        let drafts: Vec<DraftItem> = form
            .lines
            .iter()
            .map(|l| DraftItem {
                product_id: common::selected(&l.product, cx),
                quantity: common::value(&l.quantity, cx),
            })
            .collect();
        let items = to_transfer_items(&drafts);
        let from = common::selected(&form.from, cx);
        let to = common::selected(&form.to, cx);
        let (from, to) = match validate_transfer(from.as_deref(), to.as_deref(), &items) {
            Ok(ids) => ids,
            Err(key) => {
                form.error = Some(t(key));
                cx.notify();
                return;
            }
        };
        form.error = None;
        let body = CreateStockTransferRequest {
            from_warehouse_id: from.into(),
            to_warehouse_id: to.into(),
            notes: common::value(&form.notes, cx),
            items: items
                .into_iter()
                .map(|(id, quantity)| CreateStockTransferItemRequest {
                    product_id: id.into(),
                    quantity,
                })
                .collect(),
        };
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| StockTransferServiceClient(c).create_stock_transfer(&body),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("erp.stockTransfers.draftCreated"), cx);
                        this.form = None;
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
                // The web refetches on failure too: a timed-out create may
                // still have landed.
                this.load(cx);
            },
        ));
        cx.notify();
    }

    fn receive(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.receiving = Some(id);
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                StockTransferServiceClient(c)
                    .update_stock_transfer_status(id, &serde_json::json!({ "status": "received" }))
            },
            |this, r, window, cx| {
                this.receiving = None;
                match r {
                    Ok(_) => notify::success(window, t("erp.stockTransfers.received"), cx),
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{} {}",
                            t("erp.stockTransfers.receiveFailed"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
                this.load(cx);
            },
        ));
        cx.notify();
    }

    fn render_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.form.as_ref()?;
        let warehouses_note = match &self.warehouses {
            Loadable::Failed(_) => Some(t("erp.stockTransfers.warehousesUnavailable")),
            Loadable::Ready(_) => None,
            _ => Some(t("erp.stockTransfers.loadingWarehouses")),
        };
        let products_note = match &self.products {
            Loadable::Failed(_) => Some(t("erp.stockTransfers.productsUnavailable")),
            Loadable::Ready(p) if p.is_empty() => Some(t("erp.stockTransfers.noProducts")),
            Loadable::Ready(_) => None,
            _ => Some(t("erp.stockTransfers.loadingProducts")),
        };
        let sources_failed = self.warehouses.error().is_some() || self.products.error().is_some();
        let single = form.lines.len() == 1;
        let lines = form.lines.iter().enumerate().map(|(ix, line)| {
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .child(
                    div().flex_1().min_w_0().child(
                        Select::new(&line.product)
                            .small()
                            .placeholder(t("erp.stockTransfers.selectProduct"))
                            .search_placeholder(t("erp.stockTransfers.searchProducts"))
                            .disabled(self.products.ready().is_none_or(|p| p.is_empty())),
                    ),
                )
                .child(common::sized(96., Input::new(&line.quantity).small()))
                .child(
                    Button::new(("remove-line", ix))
                        .ghost()
                        .small()
                        .icon(IconName::Trash)
                        .accessibility_label(t("erp.purchasing.form.removeItem"))
                        .disabled(single)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(f) = this.form.as_mut() {
                                if f.lines.len() > 1 && ix < f.lines.len() {
                                    f.lines.remove(ix);
                                }
                            }
                            cx.notify();
                        })),
                )
        });
        let warehouses_disabled = self.warehouses.ready().is_none();
        Some(
            widgets::card(cx)
                .max_w(px(640.))
                .child(widgets::section_title(
                    t("erp.stockTransfers.newTransferTitle"),
                    cx,
                ))
                .when(sources_failed, |c| {
                    c.child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_2()
                            .items_center()
                            .child(
                                widgets::inline_error(
                                    t("erp.stockTransfers.reloadBeforeCreate"),
                                    cx,
                                )
                                .flex_1(),
                            )
                            .child(
                                Button::new("reload-sources")
                                    .outline()
                                    .small()
                                    .label(t("desktop.actions.retry"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.reload_form_sources(window, cx)
                                    })),
                            ),
                    )
                })
                .child(common::form_row(
                    vec![
                        widgets::field(
                            t("erp.stockTransfers.from"),
                            Select::new(&form.from)
                                .small()
                                .placeholder(
                                    warehouses_note
                                        .clone()
                                        .unwrap_or_else(|| t("erp.stockTransfers.fromWarehouse")),
                                )
                                .disabled(warehouses_disabled),
                            None,
                            cx,
                        )
                        .into_any_element(),
                        widgets::field(
                            t("erp.stockTransfers.to"),
                            Select::new(&form.to)
                                .small()
                                .placeholder(
                                    warehouses_note
                                        .unwrap_or_else(|| t("erp.stockTransfers.toWarehouse")),
                                )
                                .disabled(warehouses_disabled),
                            None,
                            cx,
                        )
                        .into_any_element(),
                    ],
                    cx,
                ))
                .child(widgets::field(
                    t("erpCommon.notesOptional"),
                    Input::new(&form.notes).small(),
                    None,
                    cx,
                ))
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .font_medium()
                                .text_start(cx)
                                .child(t("erp.purchasing.form.items")),
                        )
                        .when_some(products_note, |c, n| c.child(widgets::muted(n, cx)))
                        .children(lines)
                        .child(
                            h_flex().flex_row_dir(cx).child(
                                Button::new("add-line")
                                    .ghost()
                                    .small()
                                    .label(t("erp.purchasing.form.addItem"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let line = this.new_line(window, cx);
                                        if let Some(f) = this.form.as_mut() {
                                            f.lines.push(line);
                                        }
                                        cx.notify();
                                    })),
                            ),
                        ),
                )
                .when_some(form.error.clone(), |c, e| {
                    c.child(widgets::inline_error(e, cx))
                })
                .child(common::form_actions(
                    self.saving,
                    t("erp.purchasing.form.createDraft"),
                    cx.listener(|this, _, _, cx| {
                        this.form = None;
                        cx.notify();
                    }),
                    cx.listener(|this, _, window, cx| this.submit(window, cx)),
                    cx,
                ))
                .into_any_element(),
        )
    }

    fn render_list(
        &self,
        transfers: &[StockTransfer],
        has_more: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_transfer = can(cx, PERM_TRANSFER);
        if transfers.is_empty() && self.page == 1 {
            let action = if can_transfer {
                Button::new("empty-new")
                    .outline()
                    .small()
                    .label(t("erp.stockTransfers.newTransfer"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
            } else {
                Button::new("empty-refresh")
                    .outline()
                    .small()
                    .label(t("erp.stockTransfers.refresh"))
                    .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
            };
            return widgets::empty_state(
                IconName::ArrowLeftRight,
                t("erp.stockTransfers.empty.title"),
                Some(t("erp.stockTransfers.empty.description").into()),
                Some(action.into_any_element()),
                cx,
            )
            .into_any_element();
        }
        let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
        let header = h_flex()
            .flex_row_dir(cx)
            .px_4()
            .py_2()
            .gap_3()
            .text_xs()
            .font_semibold()
            .text_color(cx.theme().muted_foreground)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .w(px(70.))
                    .text_start(cx)
                    .child(t("erp.stockTransfers.idColumn")),
            )
            .child(
                div()
                    .flex_1()
                    .text_start(cx)
                    .child(t("erp.stockTransfers.from")),
            )
            .child(div().w(px(16.)))
            .child(
                div()
                    .flex_1()
                    .text_start(cx)
                    .child(t("erp.stockTransfers.to")),
            )
            .child(
                div()
                    .w(px(60.))
                    .text_start(cx)
                    .child(t("erp.stockTransfers.items")),
            )
            .child(
                div()
                    .w(px(110.))
                    .text_start(cx)
                    .child(t("erp.stockTransfers.created")),
            )
            .child(
                div()
                    .w(px(110.))
                    .text_start(cx)
                    .child(t("erpCommon.status")),
            )
            .child(div().w(px(110.)));
        let rows = transfers.iter().map(|tr| {
            let id = tr.id.get();
            let busy = self.receiving == Some(id);
            h_flex()
                .flex_row_dir(cx)
                .px_4()
                .py_2()
                .gap_3()
                .items_center()
                .text_sm()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .w(px(70.))
                        .text_start(cx)
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("#{id}")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_start(cx)
                        .child(self.warehouse_name(tr.from_warehouse_id.get())),
                )
                .child(
                    div()
                        .w(px(16.))
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            Icon::new(if rtl {
                                IconName::ArrowLeft
                            } else {
                                IconName::ArrowRight
                            })
                            .small(),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_start(cx)
                        .child(self.warehouse_name(tr.to_warehouse_id.get())),
                )
                .child(
                    div()
                        .w(px(60.))
                        .text_start(cx)
                        .child(tr.items.len().to_string()),
                )
                .child(
                    div()
                        .w(px(110.))
                        .text_start(cx)
                        .text_color(cx.theme().muted_foreground)
                        .child(format::date(&tr.created_at)),
                )
                .child(div().w(px(110.)).child(widgets::status_tag(
                    status_label(&tr.status),
                    status_tone(&tr.status),
                )))
                .child(
                    div()
                        .w(px(110.))
                        .when(can_transfer && can_receive(&tr.status), |d| {
                            d.child(
                                Button::new(("receive", id as u64))
                                    .outline()
                                    .small()
                                    .icon(IconName::CircleCheck)
                                    .label(t("erp.stockTransfers.receive"))
                                    .accessibility_label(t_args(
                                        "erp.stockTransfers.receiveAria",
                                        &[("id", &id.to_string())],
                                    ))
                                    .loading(busy)
                                    .disabled(self.receiving.is_some())
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.receive(id, window, cx)
                                    })),
                            )
                        }),
                )
        });
        let page = self.page;
        v_flex()
            .child(
                widgets::card(cx)
                    .p_0()
                    .gap_0()
                    .overflow_hidden()
                    .child(header)
                    .children(rows),
            )
            .child(common::pager(
                page,
                has_more,
                transfers.len(),
                PAGE_SIZE,
                None,
                {
                    let view = cx.entity().downgrade();
                    move |p, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.page = p;
                            this.load(cx);
                        });
                    }
                },
                cx,
            ))
            .into_any_element()
    }
}

impl Render for TransfersPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = vec![Button::new("refresh")
            .outline()
            .small()
            .icon(IconName::RefreshCw)
            .label(t("erp.stockTransfers.refresh"))
            .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
            .into_any_element()];
        if can(cx, PERM_TRANSFER) {
            actions.push(
                common::primary_button(
                    "new-transfer",
                    t("erp.stockTransfers.newTransfer"),
                    IconName::Plus,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                .into_any_element(),
            );
        }
        let form = self.render_form(cx);
        let ready = self
            .transfers
            .ready()
            .cloned()
            .map(|(list, more)| self.render_list(&list, more, cx));
        let body = common::show(
            &self.transfers,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-transfers",
            widgets::page_header(
                t("erpNav.stockTransfers"),
                Some(t("erp.stockTransfers.subtitle").into()),
                actions,
                cx,
            ),
            v_flex().gap_4().children(form).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{can_receive, to_transfer_items, validate_transfer, DraftItem};

    fn line(product: Option<&str>, qty: &str) -> DraftItem {
        DraftItem {
            product_id: product.map(str::to_string),
            quantity: qty.into(),
        }
    }

    #[test]
    fn keeps_only_lines_with_a_product_and_positive_quantity() {
        let items = to_transfer_items(&[
            line(Some("10"), "5"),
            line(None, "3"),
            line(Some("11"), "0"),
            line(Some("12"), "-1"),
            line(Some("13"), "abc"),
            line(Some("14"), "2,5"),
            line(Some(" "), "1"),
        ]);
        assert_eq!(items, vec![(10, 5.0), (14, 2.5)]);
    }

    #[test]
    fn validation_follows_the_web_order() {
        let items = [(1, 1.0)];
        assert_eq!(
            validate_transfer(None, Some("2"), &items),
            Err("erp.stockTransfers.warehousesRequired")
        );
        assert_eq!(
            validate_transfer(Some("2"), Some("2"), &items),
            Err("erp.stockTransfers.warehousesMustDiffer")
        );
        assert_eq!(
            validate_transfer(Some("1"), Some("2"), &[]),
            Err("erp.stockTransfers.itemRequired")
        );
        assert_eq!(validate_transfer(Some("1"), Some("2"), &items), Ok((1, 2)));
    }

    #[test]
    fn only_open_transfers_can_be_received() {
        assert!(can_receive("draft"));
        assert!(can_receive("in_transit"));
        assert!(!can_receive("received"));
        assert!(!can_receive("cancelled"));
    }
}
