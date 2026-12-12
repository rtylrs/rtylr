//! `/erp/purchasing`: purchase orders with status cards, line-item details,
//! draft creation, send/approve and a printable copy (web `Purchasing.tsx`).

use crate::common::{self, Choice, ChoiceSelect};
use contracts::erp::product::v1::{ListProductsQuery, Product, ProductServiceClient};
use contracts::erp::purchase_order::v1::{
    CreatePurchaseOrderItemRequest, CreatePurchaseOrderRequest, ListPurchaseOrdersQuery,
    PurchaseOrder, PurchaseOrderServiceClient, UpdatePurchaseOrderStatusBody,
};
use contracts::erp::supplier::v1::{ListSuppliersQuery, Supplier, SupplierServiceClient};
use gpui_kit::component::Icon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    select::Select,
};
use rtylr_api::{ApiError, Client};
use rtylr_ui::prelude::*;
use std::collections::HashMap;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| PurchasingPage::new(window, cx)).into()
}

const PAGE_SIZE: i32 = 50;
const FETCH_PAGE: i32 = 100;

// ------------------------------------------------------------------ status

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PoStatus {
    Draft,
    Sent,
    Approved,
    Partial,
    Received,
    Cancelled,
}

impl PoStatus {
    /// The five status cards, in the web's order.
    pub const CARDS: [PoStatus; 5] = [
        PoStatus::Draft,
        PoStatus::Sent,
        PoStatus::Approved,
        PoStatus::Partial,
        PoStatus::Received,
    ];

    /// The web's `displayPurchaseOrderStatus`: unknown values read as draft.
    pub fn from_api(s: &str) -> Self {
        match s {
            "sent" => PoStatus::Sent,
            "approved" => PoStatus::Approved,
            "received" => PoStatus::Received,
            "partial" => PoStatus::Partial,
            "cancelled" => PoStatus::Cancelled,
            _ => PoStatus::Draft,
        }
    }

    pub fn api(self) -> &'static str {
        match self {
            PoStatus::Draft => "draft",
            PoStatus::Sent => "sent",
            PoStatus::Approved => "approved",
            PoStatus::Partial => "partial",
            PoStatus::Received => "received",
            PoStatus::Cancelled => "cancelled",
        }
    }

    pub fn label(self) -> String {
        t(&format!("erp.purchasing.status.{}", self.api()))
    }

    pub fn tone(self) -> Tone {
        match self {
            PoStatus::Draft => Tone::Neutral,
            PoStatus::Sent => Tone::Warning,
            PoStatus::Approved | PoStatus::Partial => Tone::Info,
            PoStatus::Received => Tone::Success,
            PoStatus::Cancelled => Tone::Danger,
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            PoStatus::Draft => IconName::FileText,
            PoStatus::Sent => IconName::Send,
            PoStatus::Approved => IconName::ThumbsUp,
            PoStatus::Partial => IconName::Clock,
            PoStatus::Received => IconName::CircleCheck,
            PoStatus::Cancelled => IconName::Trash,
        }
    }

    /// Open orders can still be received.
    pub fn is_open(self) -> bool {
        matches!(
            self,
            PoStatus::Sent | PoStatus::Approved | PoStatus::Partial
        )
    }
}

/// Orders per status card, counted over the complete collection.
pub(crate) fn status_counts(orders: &[PurchaseOrder]) -> [usize; 5] {
    let mut counts = [0; 5];
    for o in orders {
        if let Some(ix) = PoStatus::CARDS
            .iter()
            .position(|s| *s == PoStatus::from_api(&o.status))
        {
            counts[ix] += 1;
        }
    }
    counts
}

/// The number the business gave the order, or its id when it has none.
pub(crate) fn po_label(o: &PurchaseOrder) -> String {
    let n = o.po_number.trim();
    if n.is_empty() {
        format!("PO-{}", o.id.get())
    } else {
        n.to_string()
    }
}

// ----------------------------------------------------------- shared loads

/// Every supplier, page by page.
pub(crate) fn all_suppliers(c: &Client) -> Result<Vec<Supplier>, ApiError> {
    common::fetch_all(c, |c, offset| {
        let page = (offset / FETCH_PAGE as i64) as i32 + 1;
        let r = SupplierServiceClient(c).list_suppliers(&ListSuppliersQuery {
            page: Some(page),
            page_size: Some(FETCH_PAGE),
        })?;
        Ok((r.suppliers, r.has_more))
    })
}

/// Every product, for pickers and names that must not stop at page one.
pub(crate) fn all_products(c: &Client) -> Result<Vec<Product>, ApiError> {
    common::fetch_all(c, |c, offset| {
        let r = ProductServiceClient(c).list_products(&ListProductsQuery {
            search: None,
            category_id: None,
            limit: Some(common::LIST_LIMIT),
            offset: Some(offset),
        })?;
        Ok((r.products, r.has_more))
    })
}

/// Every purchase order with `status` (empty for all).
pub(crate) fn all_orders(c: &Client, status: &str) -> Result<Vec<PurchaseOrder>, ApiError> {
    let status = status.to_string();
    common::fetch_all(c, move |c, offset| {
        let page = (offset / FETCH_PAGE as i64) as i32 + 1;
        let r = PurchaseOrderServiceClient(c).list_purchase_orders(&ListPurchaseOrdersQuery {
            status: Some(status.clone()),
            page: Some(page),
            page_size: Some(FETCH_PAGE),
        })?;
        Ok((r.purchase_orders, r.has_more))
    })
}

pub(crate) fn supplier_name(suppliers: &[Supplier], id: i64) -> String {
    suppliers
        .iter()
        .find(|s| s.id.get() == id)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| {
            t_args(
                "erp.purchasing.supplierFallback",
                &[("id", &id.to_string())],
            )
        })
}

pub(crate) fn product_name(products: &[Product], id: i64) -> String {
    products
        .iter()
        .find(|p| p.id.get() == id)
        .map(|p| p.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| t_args("erp.purchasing.productFallback", &[("id", &id.to_string())]))
}

/// Asks where to save `contents` and writes it there. The desktop has no
/// print or download API, so printable copies and exports become files.
pub(crate) fn save_file<V: 'static>(
    name: &str,
    contents: String,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Task<()> {
    let dir = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let rx = cx.prompt_for_new_path(&dir, Some(name));
    cx.spawn_in(window, async move |_, cx| {
        let path = match rx.await {
            Ok(Ok(Some(path))) => path,
            Ok(Ok(None)) => return,
            _ => {
                let _ = cx.update(|window, cx| {
                    notify::error(window, t("desktopErp.purchasing.saveFailed"), cx)
                });
                return;
            }
        };
        let written = cx
            .background_spawn(async move { std::fs::write(&path, contents).map(|_| path) })
            .await;
        let _ = cx.update(|window, cx| match written {
            Ok(path) => notify::success(
                window,
                t_args(
                    "desktopErp.purchasing.saved",
                    &[("path", &path.display().to_string())],
                ),
                cx,
            ),
            Err(e) => {
                log::warn!("save {e}");
                notify::error(window, t("desktopErp.purchasing.saveFailed"), cx)
            }
        });
    })
}

pub(crate) fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// One CSV field, quoted as the web's export does.
pub(crate) fn csv_field(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// The web's `PrintPOButton` page, as a standalone HTML document.
fn printable_html(
    o: &PurchaseOrder,
    supplier: &str,
    products: &[Product],
    currency: &str,
) -> String {
    let money = |v: f64| escape_html(&format::money(v, currency));
    let e = |k: &str| escape_html(&t(k));
    let rows: String = o
        .items
        .iter()
        .enumerate()
        .map(|(ix, item)| {
            let line = if item.total_cost != 0.0 { item.total_cost } else { item.quantity_ordered * item.unit_cost };
            format!(
                "<tr><td>{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                ix + 1,
                escape_html(&product_name(products, item.product_id.get())),
                escape_html(&common::qty(item.quantity_ordered)),
                money(item.unit_cost),
                money(line)
            )
        })
        .collect();
    let notes = if o.notes.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<p class=\"notes\"><span class=\"label\">{}</span><br />{}</p>",
            e("erp.purchasing.print.notes"),
            escape_html(&o.notes)
        )
    };
    let title = escape_html(&t_args(
        "erp.purchasing.print.title",
        &[("label", &po_label(o))],
    ));
    let dir = if rtylr_core::i18n::language().is_rtl() {
        "rtl"
    } else {
        "ltr"
    };
    let expected = o
        .expected_delivery
        .as_deref()
        .map(format::date)
        .unwrap_or_default();
    format!(
        r#"<!doctype html>
<html dir="{dir}"><head><meta charset="utf-8" /><title>{title}</title>
<style>
* {{ box-sizing: border-box; }}
body {{ font-family: Helvetica, Arial, sans-serif; padding: 32px; color: #111; }}
h1 {{ margin: 0 0 8px; font-size: 24px; }}
.row {{ display: flex; gap: 16px; margin: 20px 0; }}
.box {{ border: 1px solid #ddd; padding: 16px; border-radius: 8px; flex: 1; }}
.label {{ font-size: 10px; text-transform: uppercase; color: #888; letter-spacing: 0.05em; }}
.value {{ font-size: 14px; margin-top: 4px; font-weight: 600; }}
table {{ width: 100%; border-collapse: collapse; margin-top: 24px; }}
th, td {{ border: 1px solid #ddd; padding: 8px 12px; text-align: start; font-size: 12px; }}
th {{ background: #f5f5f5; text-transform: uppercase; font-size: 10px; }}
.num {{ text-align: end; }}
.totals {{ margin-top: 16px; margin-inline-start: auto; width: 260px; }}
.totals div {{ display: flex; justify-content: space-between; padding: 4px 0; font-size: 13px; }}
.totals .grand {{ font-size: 16px; font-weight: 700; border-top: 1px solid #ddd; padding-top: 8px; }}
.notes {{ margin-top: 24px; font-size: 12px; }}
</style></head><body>
<h1>{title}</h1>
<div class="row">
<div class="box"><div class="label">{l_supplier}</div><div class="value">{supplier}</div></div>
<div class="box"><div class="label">{l_date}</div><div class="value">{date}</div></div>
<div class="box"><div class="label">{l_expected}</div><div class="value">{expected}</div></div>
</div>
<table><thead><tr><th>#</th><th>{l_product}</th><th class="num">{l_qty}</th><th class="num">{l_unit}</th><th class="num">{l_total}</th></tr></thead>
<tbody>{rows}</tbody></table>
<div class="totals">
<div><span>{l_subtotal}</span><span>{subtotal}</span></div>
<div><span>{l_tax}</span><span>{tax}</span></div>
<div class="grand"><span>{l_total}</span><span>{total}</span></div>
</div>
{notes}
<script>window.onload = () => window.print();</script>
</body></html>"#,
        l_supplier = e("erp.purchasing.columns.supplier"),
        supplier = escape_html(supplier),
        l_date = e("erp.purchasing.print.orderDate"),
        date = escape_html(&format::date(&o.created_at)),
        l_expected = e("erp.purchasing.columns.expected"),
        expected = escape_html(&expected),
        l_product = e("erpCommon.product"),
        l_qty = e("erpCommon.quantity"),
        l_unit = e("erp.purchasing.print.unitCost"),
        l_total = e("erpCommon.total"),
        l_subtotal = e("erp.purchasing.print.subtotal"),
        subtotal = money(o.subtotal),
        l_tax = e("erp.purchasing.print.tax"),
        tax = money(o.tax_amount),
        total = money(o.total),
    )
}

// -------------------------------------------------------------- draft form

#[derive(Clone, Debug, Default)]
pub(crate) struct DraftLine {
    pub product: Option<String>,
    pub qty: String,
    pub cost: String,
}

/// The web's `handleCreatePO` checks. Lines without a product or a positive
/// quantity are dropped; the error is a translation key.
pub(crate) fn build_po(
    supplier: Option<&str>,
    po_number: &str,
    expected: &str,
    notes: &str,
    lines: &[DraftLine],
) -> Result<CreatePurchaseOrderRequest, &'static str> {
    let supplier_id = supplier.and_then(|s| s.parse::<i64>().ok());
    let po_number = po_number.trim();
    let Some(supplier_id) = supplier_id.filter(|_| !po_number.is_empty()) else {
        return Err("erp.purchasing.supplierAndPoRequired");
    };
    let expected = expected.trim();
    if !expected.is_empty() && expected.parse::<jiff::civil::Date>().is_err() {
        return Err("desktopErp.purchasing.invalidDate");
    }
    let mut items = vec![];
    for line in lines {
        let Some(product_id) = line.product.as_deref().and_then(|p| p.parse::<i64>().ok()) else {
            continue;
        };
        let Ok(Some(qty)) = common::parse_num(&line.qty) else {
            continue;
        };
        if qty <= 0.0 {
            continue;
        }
        let unit_cost = common::parse_non_negative(&line.cost)
            .map_err(|_| "desktopErp.purchasing.invalidCost")?;
        items.push(CreatePurchaseOrderItemRequest {
            product_id: product_id.into(),
            quantity_ordered: qty,
            unit_cost: unit_cost.unwrap_or(0.0),
        });
    }
    if items.is_empty() {
        return Err("erp.purchasing.itemRequired");
    }
    Ok(CreatePurchaseOrderRequest {
        supplier_id: supplier_id.into(),
        po_number: po_number.to_string(),
        tax_amount: 0.0,
        expected_delivery: expected.to_string(),
        notes: notes.trim().to_string(),
        items,
    })
}

struct ItemRow {
    id: usize,
    product: ChoiceSelect,
    qty: Entity<InputState>,
    cost: Entity<InputState>,
}

struct PoForm {
    supplier: ChoiceSelect,
    po_number: Entity<InputState>,
    expected: Entity<InputState>,
    notes: Entity<InputState>,
    items: Vec<ItemRow>,
    next_row: usize,
    error: Option<String>,
}

fn week_from_today() -> String {
    format::today()
        .checked_add(jiff::Span::new().days(7))
        .map(|d| d.to_string())
        .unwrap_or_default()
}

// ------------------------------------------------------------------- page

pub struct PurchasingPage {
    page: usize,
    filter: Option<PoStatus>,
    orders: Loadable<(Vec<PurchaseOrder>, bool)>,
    all_orders: Loadable<Vec<PurchaseOrder>>,
    /// Line items per order; `None` when the detail could not be loaded.
    details: HashMap<i64, Option<PurchaseOrder>>,
    suppliers: Loadable<Vec<Supplier>>,
    products: Loadable<Vec<Product>>,
    expanded: Option<i64>,
    form: Option<PoForm>,
    saving: bool,
    busy: Option<i64>,
    _tasks: Vec<Task<()>>,
    _load: Option<Task<()>>,
    _details: Option<Task<()>>,
    _counts: Option<Task<()>>,
    _save: Option<Task<()>>,
    _currency: Option<Task<()>>,
}

impl PurchasingPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            page: 1,
            filter: None,
            orders: Loadable::Loading,
            all_orders: Loadable::Loading,
            details: HashMap::new(),
            suppliers: Loadable::Loading,
            products: Loadable::Loading,
            expanded: None,
            form: None,
            saving: false,
            busy: None,
            _tasks: vec![],
            _load: None,
            _details: None,
            _counts: None,
            _save: None,
            _currency: None,
        };
        page._currency = common::ensure_currency(cx);
        page.load(cx);
        page.load_counts(cx);
        page.load_lookups(window, cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.orders = Loadable::Loading;
        let status = self.filter.map(|s| s.api().to_string()).unwrap_or_default();
        let page = self.page as i32;
        self._load = Some(spawn_api(
            cx,
            move |c| {
                let r = PurchaseOrderServiceClient(c).list_purchase_orders(
                    &ListPurchaseOrdersQuery {
                        status: Some(status),
                        page: Some(page),
                        page_size: Some(PAGE_SIZE),
                    },
                )?;
                Ok((r.purchase_orders, r.has_more))
            },
            |this, r, cx| {
                this.orders = r.into();
                this.load_details(cx);
            },
        ));
    }

    /// The list carries no line items, so each row's detail is fetched, as
    /// the web's per-row `usePurchaseOrder`.
    fn load_details(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self
            .orders
            .ready()
            .map(|(o, _)| {
                o.iter()
                    .map(|o| o.id.get())
                    .filter(|id| !self.details.contains_key(id))
                    .collect()
            })
            .unwrap_or_default();
        if ids.is_empty() {
            return;
        }
        self._details = Some(spawn_api(
            cx,
            move |c| {
                Ok(ids
                    .into_iter()
                    .map(|id| {
                        (
                            id,
                            PurchaseOrderServiceClient(c)
                                .get_purchase_order(id)
                                .ok()
                                .map(|r| r.purchase_order),
                        )
                    })
                    .collect::<Vec<_>>())
            },
            |this, r: Result<Vec<(i64, Option<PurchaseOrder>)>, ApiError>, _| {
                if let Ok(found) = r {
                    this.details.extend(found);
                }
            },
        ));
    }

    fn load_counts(&mut self, cx: &mut Context<Self>) {
        self._counts = Some(spawn_api(
            cx,
            |c| all_orders(c, ""),
            |this, r, _| this.all_orders = r.into(),
        ));
    }

    fn load_lookups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.suppliers = Loadable::Loading;
        self.products = Loadable::Loading;
        let suppliers = spawn_api_in(window, cx, all_suppliers, |this, r, window, cx| {
            this.suppliers = r.into();
            this.refresh_form_choices(window, cx);
        });
        let products = spawn_api_in(window, cx, all_products, |this, r, window, cx| {
            this.products = r.into();
            this.refresh_form_choices(window, cx);
        });
        self._tasks = vec![suppliers, products];
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.details.clear();
        self.load(cx);
        self.load_counts(cx);
    }

    fn supplier_choices(&self) -> Vec<Choice> {
        self.suppliers
            .ready()
            .map(|s| {
                s.iter()
                    .map(|s| Choice::new(s.id.get().to_string(), s.name.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn product_choices(&self) -> Vec<Choice> {
        self.products
            .ready()
            .map(|p| {
                p.iter()
                    .map(|p| Choice::new(p.id.get().to_string(), p.name.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn refresh_form_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (suppliers, products) = (self.supplier_choices(), self.product_choices());
        let Some(form) = self.form.as_ref() else {
            return;
        };
        let keep = common::selected(&form.supplier, cx);
        common::set_choices(&form.supplier, suppliers, keep, window, cx);
        for row in &form.items {
            let keep = common::selected(&row.product, cx);
            common::set_choices(&row.product, products.clone(), keep, window, cx);
        }
    }

    fn new_row(&self, id: usize, window: &mut Window, cx: &mut Context<Self>) -> ItemRow {
        ItemRow {
            id,
            product: common::select(window, cx, self.product_choices(), None),
            qty: common::input(window, cx, t("erpCommon.qtyShort"), ""),
            cost: common::input(window, cx, t("erp.purchasing.cost"), ""),
        }
    }

    fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = self.new_row(0, window, cx);
        self.form = Some(PoForm {
            supplier: common::select(window, cx, self.supplier_choices(), None),
            po_number: common::input(window, cx, t("erp.purchasing.form.poNumber"), ""),
            expected: common::input(window, cx, "YYYY-MM-DD", week_from_today()),
            notes: common::input(window, cx, t("erpCommon.notesOptional"), ""),
            items: vec![first],
            next_row: 1,
            error: None,
        });
        cx.notify();
    }

    fn add_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.form.as_ref().map(|f| f.next_row) else {
            return;
        };
        let row = self.new_row(id, window, cx);
        if let Some(form) = self.form.as_mut() {
            form.items.push(row);
            form.next_row += 1;
        }
        cx.notify();
    }

    fn remove_row(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some(form) = self.form.as_mut() {
            if form.items.len() > 1 {
                form.items.retain(|r| r.id != id);
            }
        }
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref() else {
            return;
        };
        let lines: Vec<DraftLine> = form
            .items
            .iter()
            .map(|r| DraftLine {
                product: common::selected(&r.product, cx),
                qty: common::value(&r.qty, cx),
                cost: common::value(&r.cost, cx),
            })
            .collect();
        let result = build_po(
            common::selected(&form.supplier, cx).as_deref(),
            &common::value(&form.po_number, cx),
            &common::value(&form.expected, cx),
            &common::value(&form.notes, cx),
            &lines,
        );
        let body = match result {
            Ok(body) => body,
            Err(key) => {
                if let Some(form) = self.form.as_mut() {
                    form.error = Some(t(key));
                }
                cx.notify();
                return;
            }
        };
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| PurchaseOrderServiceClient(c).create_purchase_order(&body),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("erp.purchasing.draftCreated"), cx);
                        this.form = None;
                        this.reload(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn approve(&mut self, o: &PurchaseOrder, window: &mut Window, cx: &mut Context<Self>) {
        let (id, label) = (o.id.get(), po_label(o));
        self.busy = Some(id);
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                PurchaseOrderServiceClient(c).approve_purchase_order(id, &serde_json::json!({}))
            },
            move |this, r, window, cx| {
                this.busy = None;
                match r {
                    Ok(_) => {
                        notify::success(
                            window,
                            t_args("erp.purchasing.toast.approved", &[("label", &label)]),
                            cx,
                        );
                        this.reload(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn send(&mut self, o: &PurchaseOrder, window: &mut Window, cx: &mut Context<Self>) {
        let (id, label) = (o.id.get(), po_label(o));
        self.busy = Some(id);
        let body = UpdatePurchaseOrderStatusBody {
            status: "sent".into(),
            items: vec![],
            warehouse_id: None,
        };
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| PurchaseOrderServiceClient(c).update_purchase_order_status(id, &body),
            move |this, r, window, cx| {
                this.busy = None;
                match r {
                    Ok(_) => {
                        notify::success(
                            window,
                            t_args("erp.purchasing.toast.sent", &[("label", &label)]),
                            cx,
                        );
                        this.reload(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn print(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Some(order)) = self.details.get(&id) else {
            return;
        };
        let suppliers = self
            .suppliers
            .ready()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let products = self.products.ready().map(Vec::as_slice).unwrap_or_default();
        let html = printable_html(
            order,
            &supplier_name(suppliers, order.supplier_id.get()),
            products,
            &common::currency(cx),
        );
        let name = format!("{}.html", po_label(order).replace(['/', '\\'], "-"));
        self._save = Some(save_file(&name, html, window, cx));
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let status = self.filter.map(|s| s.api().to_string()).unwrap_or_default();
        let suppliers = self.suppliers.ready().cloned().unwrap_or_default();
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| all_orders(c, &status),
            move |this, r, window, cx| match r {
                Ok(orders) => {
                    let mut csv =
                        String::from("id,supplier,createdAt,expectedDelivery,items,total,status");
                    for o in &orders {
                        let items = if o.items.is_empty() {
                            String::new()
                        } else {
                            o.items.len().to_string()
                        };
                        let row = [
                            o.id.get().to_string(),
                            supplier_name(&suppliers, o.supplier_id.get()),
                            o.created_at.clone(),
                            o.expected_delivery.clone().unwrap_or_default(),
                            items,
                            o.total.to_string(),
                            PoStatus::from_api(&o.status).label(),
                        ];
                        csv.push('\n');
                        csv.push_str(
                            &row.iter()
                                .map(|f| csv_field(f))
                                .collect::<Vec<_>>()
                                .join(","),
                        );
                    }
                    this._save = Some(save_file("purchase-orders.csv", csv, window, cx));
                }
                Err(e) => notify::api_error(window, &e, cx),
            },
        ));
    }

    fn set_filter(&mut self, s: PoStatus, cx: &mut Context<Self>) {
        self.filter = if self.filter == Some(s) {
            None
        } else {
            Some(s)
        };
        self.page = 1;
        self.expanded = None;
        self.load(cx);
    }

    // ---------------------------------------------------------- rendering

    fn render_cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let counts = self.all_orders.ready().map(|o| status_counts(o));
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_3()
            .children(PoStatus::CARDS.iter().enumerate().map(|(ix, s)| {
                let s = *s;
                let active = self.filter == Some(s);
                let count = match (&self.all_orders, counts) {
                    (_, Some(c)) => c[ix].to_string(),
                    (Loadable::Failed(_), _) => "—".into(),
                    _ => "…".into(),
                };
                widgets::card(cx)
                    .id(SharedString::from(format!("po-card-{}", s.api())))
                    .flex_1()
                    .min_w(px(150.))
                    .cursor_pointer()
                    .when(active, |c| c.border_color(cx.theme().primary))
                    .hover(|st| st.bg(cx.theme().accent))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_filter(s, cx)))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_3()
                            .items_center()
                            .child(
                                Icon::new(s.icon())
                                    .size_5()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                v_flex()
                                    .child(div().text_lg().font_bold().text_start(cx).child(count))
                                    .child(widgets::muted(s.label(), cx)),
                            ),
                    )
            }))
            .into_any_element()
    }

    fn render_form(&self, form: &PoForm, cx: &mut Context<Self>) -> AnyElement {
        let rows = form.items.iter().map(|row| {
            let id = row.id;
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(200.))
                        .child(Select::new(&row.product).placeholder(t("erpCommon.product"))),
                )
                .child(common::sized(90., Input::new(&row.qty)))
                .child(common::sized(110., Input::new(&row.cost)))
                .child(
                    Button::new(SharedString::from(format!("po-row-del-{id}")))
                        .ghost()
                        .small()
                        .icon(IconName::Trash)
                        .accessibility_label(t("erp.purchasing.form.removeItem"))
                        .disabled(form.items.len() == 1)
                        .on_click(cx.listener(move |this, _, _, cx| this.remove_row(id, cx))),
                )
        });
        let items: Vec<AnyElement> = rows.map(IntoElement::into_any_element).collect();
        widgets::card(cx)
            .max_w(px(760.))
            .child(widgets::section_title(
                t("erp.purchasing.newPurchaseOrder"),
                cx,
            ))
            .when_some(form.error.clone(), |c, e| {
                c.child(widgets::inline_error(e, cx))
            })
            .child(common::form_row(
                vec![
                    widgets::field(
                        t("erp.purchasing.columns.supplier"),
                        Select::new(&form.supplier)
                            .placeholder(t("erp.purchasing.form.selectSupplier")),
                        None,
                        cx,
                    )
                    .into_any_element(),
                    widgets::field(
                        t("erp.purchasing.form.poNumber"),
                        Input::new(&form.po_number),
                        None,
                        cx,
                    )
                    .into_any_element(),
                ],
                cx,
            ))
            .child(common::form_row(
                vec![
                    widgets::field(
                        t("erp.purchasing.columns.expected"),
                        Input::new(&form.expected),
                        None,
                        cx,
                    )
                    .into_any_element(),
                    widgets::field(
                        t("erpCommon.notesOptional"),
                        Input::new(&form.notes),
                        None,
                        cx,
                    )
                    .into_any_element(),
                ],
                cx,
            ))
            .child(
                div()
                    .text_sm()
                    .font_medium()
                    .text_start(cx)
                    .child(t("erp.purchasing.form.items")),
            )
            .children(items)
            .child(
                h_flex().flex_row_dir(cx).child(
                    Button::new("po-add-row")
                        .ghost()
                        .small()
                        .label(t("erp.purchasing.form.addItem"))
                        .on_click(cx.listener(|this, _, window, cx| this.add_row(window, cx))),
                ),
            )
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
            .into_any_element()
    }

    fn header_row(cx: &App) -> Div {
        let cell = |w: Option<f32>, key: &str, end: bool| {
            let d = div()
                .text_xs()
                .font_semibold()
                .text_color(cx.theme().muted_foreground)
                .child(t(key));
            let d = match w {
                Some(w) => d.w(px(w)).flex_none(),
                None => d.flex_1().min_w_0(),
            };
            if end {
                d.text_end(cx)
            } else {
                d.text_start(cx)
            }
        };
        h_flex()
            .flex_row_dir(cx)
            .gap_3()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(cell(Some(130.), "erp.purchasing.columns.order", false))
            .child(cell(None, "erp.purchasing.columns.supplier", false))
            .child(cell(Some(110.), "erp.purchasing.columns.expected", false))
            .child(cell(Some(60.), "erp.purchasing.columns.items", true))
            .child(cell(Some(120.), "erp.purchasing.columns.total", true))
            .child(cell(Some(100.), "erp.purchasing.columns.status", false))
            .child(cell(Some(240.), "erp.purchasing.columns.actions", false))
    }

    fn render_detail(&self, id: i64, cx: &App) -> AnyElement {
        let products = self.products.ready().map(Vec::as_slice).unwrap_or_default();
        let body = match self.details.get(&id) {
            None => widgets::loading_state(cx).into_any_element(),
            Some(None) => {
                widgets::inline_error(t("erp.purchasing.itemsUnavailable"), cx).into_any_element()
            }
            Some(Some(o)) => {
                let currency = common::currency(cx);
                v_flex()
                    .gap_1()
                    .children(o.items.iter().map(|item| {
                        let line = if item.total_cost != 0.0 {
                            item.total_cost
                        } else {
                            item.quantity_ordered * item.unit_cost
                        };
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_3()
                            .text_sm()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_start(cx)
                                    .child(product_name(products, item.product_id.get())),
                            )
                            .child(div().w(px(150.)).text_end(cx).child(format!(
                                "{} / {}",
                                common::qty(item.quantity_received),
                                common::qty(item.quantity_ordered)
                            )))
                            .child(
                                div()
                                    .w(px(120.))
                                    .text_end(cx)
                                    .child(format::money(item.unit_cost, &currency)),
                            )
                            .child(
                                div()
                                    .w(px(120.))
                                    .text_end(cx)
                                    .child(format::money(line, &currency)),
                            )
                    }))
                    .when(o.items.is_empty(), |c| {
                        c.child(widgets::muted(t("erp.receiving.validation.noItems"), cx))
                    })
                    .child(div().h(px(1.)).bg(cx.theme().border).my_1())
                    .child(widgets::key_value(
                        t("erp.purchasing.print.subtotal"),
                        format::money(o.subtotal, &currency),
                        cx,
                    ))
                    .child(widgets::key_value(
                        t("erp.purchasing.print.tax"),
                        format::money(o.tax_amount, &currency),
                        cx,
                    ))
                    .child(widgets::key_value(
                        t("erpCommon.total"),
                        format::money(o.total, &currency),
                        cx,
                    ))
                    .when(!o.notes.trim().is_empty(), |c| {
                        c.child(widgets::key_value(
                            t("erp.purchasing.print.notes"),
                            o.notes.clone(),
                            cx,
                        ))
                    })
                    .into_any_element()
            }
        };
        div()
            .px_4()
            .pb_3()
            .pt_1()
            .bg(cx.theme().muted)
            .child(body)
            .into_any_element()
    }

    fn render_rows(
        &self,
        orders: &[PurchaseOrder],
        has_more: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if orders.is_empty() {
            return widgets::empty_state(
                IconName::ShoppingCart,
                t("erp.dashboard.noPurchaseOrders"),
                None,
                None,
                cx,
            )
            .into_any_element();
        }
        let suppliers = self
            .suppliers
            .ready()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let currency = common::currency(cx);
        let can_approve = can(cx, "erp:purchasing:approve");
        let rows: Vec<AnyElement> = orders
            .iter()
            .map(|o| {
                let id = o.id.get();
                let status = PoStatus::from_api(&o.status);
                let expanded = self.expanded == Some(id);
                let busy = self.busy == Some(id);
                let items = match self.details.get(&id) {
                    Some(Some(d)) => d.items.len().to_string(),
                    Some(None) => "—".into(),
                    None if !o.items.is_empty() => o.items.len().to_string(),
                    None => "…".into(),
                };
                let printable = matches!(self.details.get(&id), Some(Some(_)));
                let order = o.clone();
                let order2 = o.clone();
                let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
                let chevron = if expanded {
                    IconName::ChevronDown
                } else if rtl {
                    IconName::ChevronLeft
                } else {
                    IconName::ChevronRight
                };
                let row = h_flex()
                    .id(SharedString::from(format!("po-row-{id}")))
                    .flex_row_dir(cx)
                    .gap_3()
                    .px_4()
                    .py_2()
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.expanded = if this.expanded == Some(id) {
                            None
                        } else {
                            Some(id)
                        };
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_1()
                            .w(px(130.))
                            .flex_none()
                            .items_center()
                            .child(
                                Icon::new(chevron)
                                    .size_3()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(div().text_xs().font_medium().truncate().child(po_label(o))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .text_start(cx)
                            .child(supplier_name(suppliers, o.supplier_id.get())),
                    )
                    .child(
                        div()
                            .w(px(110.))
                            .flex_none()
                            .text_xs()
                            .text_start(cx)
                            .child(
                                o.expected_delivery
                                    .as_deref()
                                    .filter(|d| !d.is_empty())
                                    .map(format::date)
                                    .unwrap_or_default(),
                            ),
                    )
                    .child(
                        div()
                            .w(px(60.))
                            .flex_none()
                            .text_xs()
                            .text_end(cx)
                            .child(items),
                    )
                    .child(
                        div()
                            .w(px(120.))
                            .flex_none()
                            .text_sm()
                            .font_semibold()
                            .text_end(cx)
                            .child(format::money(o.total, &currency)),
                    )
                    .child(
                        div()
                            .w(px(100.))
                            .flex_none()
                            .child(widgets::status_tag(status.label(), status.tone())),
                    )
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .w(px(240.))
                            .flex_none()
                            .gap_1()
                            .when(status == PoStatus::Sent && can_approve, |r| {
                                r.child(
                                    Button::new(SharedString::from(format!("po-approve-{id}")))
                                        .outline()
                                        .xsmall()
                                        .label(t("erp.purchasing.approve"))
                                        .loading(busy)
                                        .disabled(busy)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.approve(&order, window, cx)
                                        })),
                                )
                            })
                            .when(status == PoStatus::Draft, |r| {
                                r.child(
                                    Button::new(SharedString::from(format!("po-send-{id}")))
                                        .outline()
                                        .xsmall()
                                        .icon(IconName::Send)
                                        .label(t("erp.purchasing.send"))
                                        .loading(busy)
                                        .disabled(busy)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.send(&order2, window, cx)
                                        })),
                                )
                            })
                            .child(
                                Button::new(SharedString::from(format!("po-print-{id}")))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Printer)
                                    .label(t("erp.purchasing.print.button"))
                                    .tooltip(if printable {
                                        t("desktopErp.purchasing.printHint")
                                    } else {
                                        t("erp.purchasing.print.unavailableHint")
                                    })
                                    .disabled(!printable)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.print(id, window, cx)
                                    })),
                            ),
                    );
                v_flex()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(row)
                    .when(expanded, |c| c.child(self.render_detail(id, cx)))
                    .into_any_element()
            })
            .collect();
        let pager = common::pager(
            self.page,
            has_more,
            orders.len(),
            PAGE_SIZE as usize,
            None,
            {
                let view = cx.entity().downgrade();
                move |page, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.page = page;
                        this.expanded = None;
                        this.load(cx);
                    });
                }
            },
            cx,
        );
        v_flex()
            .gap_2()
            .child(
                widgets::card(cx)
                    .p_0()
                    .gap_0()
                    .overflow_hidden()
                    .child(Self::header_row(cx))
                    .children(rows),
            )
            .child(pager)
            .into_any_element()
    }
}

impl Render for PurchasingPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let actions = vec![
            common::outline_button("po-export", t("desktopErp.purchasing.export"))
                .icon(IconName::Download)
                .on_click(cx.listener(|this, _, window, cx| this.export(window, cx)))
                .into_any_element(),
            common::primary_button("po-new", t("erp.purchasing.newOrder"), IconName::Plus)
                .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                .into_any_element(),
        ];
        let form = self.form.as_ref().map(|f| self.render_form(f, cx));
        let lookup_error = self
            .suppliers
            .error()
            .or(self.products.error())
            .map(|e| widgets::inline_error(error_message(e), cx));
        let ready = self
            .orders
            .ready()
            .cloned()
            .map(|(o, more)| self.render_rows(&o, more, cx));
        let body = common::show(
            &self.orders,
            ready,
            cx.listener(|this, _, _, cx| this.reload(cx)),
            cx,
        );
        let cards = self.render_cards(cx);
        widgets::page(
            "erp-purchasing",
            widgets::page_header(t("erpNav.purchaseOrders"), None, actions, cx),
            v_flex()
                .gap_4()
                .children(form)
                .children(lookup_error)
                .child(cards)
                .child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{build_po, csv_field, escape_html, po_label, status_counts, DraftLine, PoStatus};
    use rtylr_api::contracts::erp::purchase_order::v1::PurchaseOrder;

    fn order(status: &str) -> PurchaseOrder {
        PurchaseOrder {
            status: status.into(),
            ..Default::default()
        }
    }

    fn line(product: &str, qty: &str, cost: &str) -> DraftLine {
        DraftLine {
            product: Some(product.into()).filter(|p: &String| !p.is_empty()),
            qty: qty.into(),
            cost: cost.into(),
        }
    }

    #[test]
    fn counts_statuses_across_the_whole_collection() {
        let orders: Vec<_> = [
            "draft",
            "sent",
            "approved",
            "received",
            "sent",
            "partial",
            "cancelled",
            "weird",
        ]
        .into_iter()
        .map(order)
        .collect();
        // Unknown statuses read as draft, cancelled has no card.
        assert_eq!(status_counts(&orders), [2, 2, 1, 1, 1]);
    }

    #[test]
    fn status_maps_to_the_api_filter() {
        assert_eq!(PoStatus::from_api("approved").api(), "approved");
        assert_eq!(PoStatus::from_api("").api(), "draft");
        assert!(
            PoStatus::Partial.is_open()
                && !PoStatus::Draft.is_open()
                && !PoStatus::Received.is_open()
        );
    }

    #[test]
    fn label_falls_back_to_the_id() {
        let mut o = order("draft");
        o.id = 7.into();
        assert_eq!(po_label(&o), "PO-7");
        o.po_number = " PO-2026-1 ".into();
        assert_eq!(po_label(&o), "PO-2026-1");
    }

    #[test]
    fn draft_needs_supplier_number_and_a_real_line() {
        let lines = [line("5", "2", "1,5")];
        assert_eq!(
            build_po(None, "PO-1", "", "", &lines).unwrap_err(),
            "erp.purchasing.supplierAndPoRequired"
        );
        assert_eq!(
            build_po(Some("3"), "  ", "", "", &lines).unwrap_err(),
            "erp.purchasing.supplierAndPoRequired"
        );
        assert_eq!(
            build_po(
                Some("3"),
                "PO-1",
                "",
                "",
                &[line("", "2", ""), line("5", "0", ""), line("5", "x", "")]
            )
            .unwrap_err(),
            "erp.purchasing.itemRequired"
        );
        assert_eq!(
            build_po(Some("3"), "PO-1", "next week", "", &lines).unwrap_err(),
            "desktopErp.purchasing.invalidDate"
        );
        assert_eq!(
            build_po(Some("3"), "PO-1", "", "", &[line("5", "1", "-2")]).unwrap_err(),
            "desktopErp.purchasing.invalidCost"
        );

        let req = build_po(
            Some("3"),
            " PO-1 ",
            "2026-12-17",
            " note ",
            &[line("", "1", ""), line("5", "2", "1,5"), line("6", "1", "")],
        )
        .unwrap();
        assert_eq!(req.supplier_id.get(), 3);
        assert_eq!(req.po_number, "PO-1");
        assert_eq!(req.notes, "note");
        assert_eq!(req.items.len(), 2);
        assert_eq!(req.items[0].unit_cost, 1.5);
        assert_eq!(req.items[1].unit_cost, 0.0);
    }

    #[test]
    fn printable_and_csv_text_is_escaped() {
        assert_eq!(
            escape_html("<img onerror=\"x\">&"),
            "&lt;img onerror=&quot;x&quot;&gt;&amp;"
        );
        assert_eq!(csv_field("a \"b\""), "\"a \"\"b\"\"\"");
    }
}
