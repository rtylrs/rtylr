//! `/erp/products/:id`: one product with pricing, stock, quick adjust and
//! its variant matrix (web `ProductDetail.tsx`, `VariantMatrix.tsx`,
//! `QuickStockAdjust.tsx`).

use super::recipe::RecipeCard;
use crate::common::{self, LIST_LIMIT};
use contracts::erp::brand::v1::{BrandServiceClient, ListBrandsQuery};
use contracts::erp::category::v1::{CategoryServiceClient, ListCategoriesQuery};
use contracts::erp::inventory::v1::{AdjustInventoryRequest, InventoryServiceClient};
use contracts::erp::product::v1::{FullProduct, ProductServiceClient};
use contracts::erp::variant::v1::{
    CreateVariantRequest, ListVariantsQuery, UpdateVariantBody, Variant, VariantServiceClient,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
};
use rtylr_api::Client;
use rtylr_ui::prelude::*;

pub fn build(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    let id = m.id("id").unwrap_or_default();
    cx.new(|cx| ProductDetailPage::new(id, window, cx)).into()
}

// ------------------------------------------------------------ pure logic

pub(crate) type Attrs = Vec<(String, String)>;

/// The web's `parseVariantAttributes`: a JSON object of strings, anything
/// else reads as no attributes.
pub(crate) fn parse_attributes(raw: &str) -> Attrs {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(raw) else {
        return vec![];
    };
    map.into_iter()
        .map(|(k, v)| {
            let v = match v {
                serde_json::Value::String(s) => s,
                other => other.to_string(),
            };
            (k, v)
        })
        .collect()
}

/// Order-independent identity of an attribute set, to skip combinations
/// that already exist.
pub(crate) fn signature(attrs: &[(String, String)]) -> String {
    let mut pairs: Vec<String> = attrs.iter().map(|(k, v)| format!("{k}={v}")).collect();
    pairs.sort();
    pairs.join("|")
}

/// Every combination of the named, non-empty option groups, in group order.
pub(crate) fn cartesian(groups: &[(String, Vec<String>)]) -> Vec<Attrs> {
    let valid: Vec<_> = groups
        .iter()
        .filter(|(n, v)| !n.trim().is_empty() && !v.is_empty())
        .collect();
    if valid.is_empty() {
        return vec![];
    }
    valid.into_iter().fold(vec![vec![]], |acc, (name, values)| {
        acc.into_iter()
            .flat_map(|combo: Attrs| {
                values.iter().map(move |v| {
                    let mut c = combo.clone();
                    let key = name.trim().to_string();
                    c.retain(|(k, _)| *k != key);
                    c.push((key, v.clone()));
                    c
                })
            })
            .collect()
    })
}

/// Combinations not yet present among `existing` variants' attributes.
pub(crate) fn new_combinations(groups: &[(String, Vec<String>)], existing: &[Attrs]) -> Vec<Attrs> {
    let seen: std::collections::HashSet<String> = existing.iter().map(|a| signature(a)).collect();
    cartesian(groups)
        .into_iter()
        .filter(|c| !seen.contains(&signature(c)))
        .collect()
}

pub(crate) fn sku_suffix(attrs: &[(String, String)]) -> String {
    attrs
        .iter()
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>()
        .join("-")
        .to_uppercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

pub(crate) fn variant_name(attrs: &[(String, String)]) -> String {
    attrs
        .iter()
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>()
        .join(" / ")
}

/// Attributes as the JSON object the API stores, keeping their order.
pub(crate) fn attributes_json(attrs: &[(String, String)]) -> String {
    let body: Vec<String> = attrs
        .iter()
        .map(|(k, v)| {
            format!(
                "{}:{}",
                serde_json::Value::String(k.clone()),
                serde_json::Value::String(v.clone())
            )
        })
        .collect();
    format!("{{{}}}", body.join(","))
}

/// Comma-separated value entry, deduplicated against what the group has.
fn add_values(existing: &mut Vec<String>, raw: &str) {
    for v in raw.split(',').map(str::trim).filter(|v| !v.is_empty()) {
        if !existing.iter().any(|e| e == v) {
            existing.push(v.to_string());
        }
    }
}

/// Gross margin as a whole percentage; `None` without a sale price.
fn margin_percent(sale: f64, cost: f64) -> Option<i64> {
    (sale > 0.0).then(|| (((sale - cost) / sale) * 100.0).round() as i64)
}

/// Bar widths (in units) of the web's preview barcode; even indices are bars.
pub(crate) fn barcode_bars(value: &str) -> Vec<u32> {
    value
        .encode_utf16()
        .flat_map(|code| {
            let bit = |n: u32| ((code as u32) >> n) & 1;
            [
                1 + bit(0),
                1 + bit(1),
                2 + bit(2),
                1 + bit(3),
                1 + bit(4),
                2 + bit(5),
            ]
        })
        .collect()
}

pub(crate) fn barcode_view(value: &str, width: f32, height: f32) -> AnyElement {
    let bars = barcode_bars(value);
    let total: u32 = bars.iter().sum();
    let unit = if total == 0 {
        0.0
    } else {
        width / total as f32
    };
    v_flex()
        .w(px(width + 16.))
        .p_2()
        .gap_1()
        .bg(gpui_kit::white())
        .rounded_md()
        .child(
            h_flex()
                .h(px(height))
                .children(bars.into_iter().enumerate().map(move |(i, b)| {
                    div()
                        .h_full()
                        .w(px(b as f32 * unit))
                        .when(i % 2 == 0, |d| d.bg(gpui_kit::black()))
                })),
        )
        .child(
            div()
                .w_full()
                .text_center()
                .text_xs()
                .font_family("monospace")
                .text_color(gpui_kit::black())
                .child(value.to_string()),
        )
        .into_any_element()
}

// ------------------------------------------------------------------ view

struct VariantRow {
    variant: Variant,
    attrs: Attrs,
    sku: Entity<InputState>,
    price: Entity<InputState>,
    stock: Entity<InputState>,
    confirming: bool,
}

struct OptionGroup {
    name: Entity<InputState>,
    values: Vec<String>,
    draft: Entity<InputState>,
}

struct DraftRow {
    attrs: Attrs,
    name: String,
    sku: Entity<InputState>,
    price: Entity<InputState>,
    stock: Entity<InputState>,
}

struct Detail {
    product: FullProduct,
    category: Option<String>,
    brand: Option<String>,
}

pub struct ProductDetailPage {
    id: i64,
    product: Loadable<Detail>,
    stock: f64,
    variants: Loadable<()>,
    recipe: Entity<RecipeCard>,
    rows: Vec<VariantRow>,
    groups: Vec<OptionGroup>,
    drafts: Vec<DraftRow>,
    creating: bool,
    deleting: bool,
    subs: Vec<Subscription>,
    _currency: Option<Task<()>>,
    _load: Option<Task<()>>,
    _variants: Option<Task<()>>,
    _action: Option<Task<()>>,
    _variant_action: Option<Task<()>>,
}

fn load_detail(c: &Client, id: i64) -> Result<Detail, ApiError> {
    let product = ProductServiceClient(c).get_product_full(id)?.product;
    // Names are a nicety; the web falls back to "#id" when lookups fail.
    let category = (product.category_id.get() != 0)
        .then(|| {
            common::fetch_all(c, |c, offset| {
                let r = CategoryServiceClient(c).list_categories(&ListCategoriesQuery {
                    limit: Some(LIST_LIMIT),
                    offset: Some(offset),
                })?;
                Ok((r.categories, r.has_more))
            })
            .ok()
            .and_then(|all| {
                all.into_iter()
                    .find(|x| x.id == product.category_id)
                    .map(|x| x.name)
            })
        })
        .flatten();
    let brand = (product.brand_id.get() != 0)
        .then(|| {
            common::fetch_all(c, |c, offset| {
                let r = BrandServiceClient(c).list_brands(&ListBrandsQuery {
                    limit: Some(LIST_LIMIT),
                    offset: Some(offset),
                })?;
                Ok((r.brands, r.has_more))
            })
            .ok()
            .and_then(|all| {
                all.into_iter()
                    .find(|x| x.id == product.brand_id)
                    .map(|x| x.name)
            })
        })
        .flatten();
    Ok(Detail {
        product,
        category,
        brand,
    })
}

impl ProductDetailPage {
    fn new(id: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            id,
            product: Loadable::Loading,
            stock: 0.0,
            variants: Loadable::Loading,
            recipe: cx.new(|cx| RecipeCard::new(id, window, cx)),
            rows: vec![],
            groups: vec![],
            drafts: vec![],
            creating: false,
            deleting: false,
            subs: vec![],
            _currency: common::ensure_currency(cx),
            _load: None,
            _variants: None,
            _action: None,
            _variant_action: None,
        };
        page.load(cx);
        page.load_variants(window, cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.product = Loadable::Loading;
        let id = self.id;
        self._load = Some(spawn_api(
            cx,
            move |c| load_detail(c, id),
            |this, r, cx| {
                if let Ok(d) = &r {
                    this.stock = d.product.stock_quantity;
                    let unit = d.product.unit.clone();
                    this.recipe.update(cx, |card, cx| card.set_unit(&unit, cx));
                }
                this.product = r.into();
            },
        ));
    }

    fn load_variants(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.variants = Loadable::Loading;
        let id = self.id;
        self._variants = Some(spawn_api_in(
            window,
            cx,
            move |c| fetch_variants(c, Some(id)),
            |this, r, window, cx| match r {
                Ok(vs) => {
                    this.set_rows(vs, window, cx);
                    this.variants = Loadable::Ready(());
                }
                Err(e) => this.variants = Loadable::Failed(e),
            },
        ));
    }

    fn watch(&mut self, input: &Entity<InputState>, cx: &mut Context<Self>) {
        self.subs
            .push(cx.subscribe(input, |_, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            }));
    }

    fn set_rows(&mut self, variants: Vec<Variant>, window: &mut Window, cx: &mut Context<Self>) {
        self.rows = variants
            .into_iter()
            .map(|v| {
                let sku = common::input(window, cx, t("erp.products.variants.sku"), v.sku.clone());
                let price = common::input(
                    window,
                    cx,
                    t("erp.products.variants.price"),
                    v.sale_price.to_string(),
                );
                let stock = common::input(
                    window,
                    cx,
                    t("erp.products.variants.stock"),
                    v.stock_quantity.to_string(),
                );
                for i in [&sku, &price, &stock] {
                    self.watch(i, cx);
                }
                VariantRow {
                    attrs: parse_attributes(&v.attributes),
                    variant: v,
                    sku,
                    price,
                    stock,
                    confirming: false,
                }
            })
            .collect();
    }

    // -- product actions

    fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            t("erp.products.detail.delete"),
            self.product
                .ready()
                .map(|d| d.product.name.clone())
                .unwrap_or_default(),
            true,
            move |window, cx| {
                let _ = view.update(cx, |this, cx| this.delete(window, cx));
            },
        );
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id;
        self.deleting = true;
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| ProductServiceClient(c).delete_product(id),
            |this, r, window, cx| {
                this.deleting = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("erp.products.toast.deleted"), cx);
                        router::replace("/erp/inventory", cx);
                    }
                    Err(e) => {
                        log::warn!("delete product: {e:?}");
                        notify::error(window, t("erp.products.toast.deleteFailed"), cx);
                    }
                }
            },
        ));
    }

    /// Optimistic +1, rolled back when the server refuses. No warehouse is
    /// sent: the server uses the business's only warehouse and refuses when
    /// there are several, so the change never lands outside a warehouse.
    fn bump_stock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prev = self.stock;
        self.stock = (self.stock + 1.0).max(0.0);
        let body = AdjustInventoryRequest {
            change: 1.0,
            notes: "Quick stock adjustment".into(),
            product_id: self.id.into(),
            r#type: "adjustment".into(),
            warehouse_id: None,
        };
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| InventoryServiceClient(c).adjust_inventory(&body),
            move |this, r, window, cx| match r {
                Ok(_) => notify::success(
                    window,
                    t_args("desktopErp.productDetail.stockAdjusted", &[("delta", "+1")]),
                    cx,
                ),
                Err(e) => {
                    log::warn!("adjust stock: {e:?}");
                    this.stock = prev;
                    notify::error(window, t("erp.inventory.adjustFailed"), cx);
                }
            },
        ));
        cx.notify();
    }

    // -- variant rows

    fn save_row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(ix) else { return };
        let (price, stock) = match (
            common::parse_non_negative(&common::value(&row.price, cx)),
            common::parse_non_negative(&common::value(&row.stock, cx)),
        ) {
            (Ok(p), Ok(s)) => (p.unwrap_or(0.0), s.unwrap_or(0.0)),
            (Err(e), _) | (_, Err(e)) => {
                notify::error(window, common::num_error_text(e), cx);
                return;
            }
        };
        let v = &row.variant;
        let body = UpdateVariantBody {
            product_id: v.product_id,
            name: v.name.clone(),
            sku: common::value(&row.sku, cx),
            barcode: v.barcode.clone(),
            cost_price: v.cost_price,
            sale_price: price,
            stock_quantity: stock,
            attributes: v.attributes.clone(),
            is_active: v.is_active,
        };
        let id = v.id.get();
        self._variant_action = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                let json =
                    serde_json::to_value(&body).map_err(|e| ApiError::Encode(e.to_string()))?;
                VariantServiceClient(c).update_variant(id, &json)
            },
            |this, r, window, cx| match r {
                Ok(_) => {
                    notify::success(window, t("erp.products.variants.saved"), cx);
                    this.load_variants(window, cx);
                }
                Err(e) => {
                    log::warn!("update variant: {e:?}");
                    notify::error(window, t("erp.products.variants.updateFailed"), cx);
                }
            },
        ));
    }

    fn delete_row(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self._variant_action = Some(spawn_api_in(
            window,
            cx,
            move |c| VariantServiceClient(c).delete_variant(id),
            |this, r, window, cx| match r {
                Ok(_) => {
                    notify::success(window, t("erp.products.variants.deleted"), cx);
                    this.load_variants(window, cx);
                }
                Err(e) => {
                    log::warn!("delete variant: {e:?}");
                    notify::error(window, t("erp.products.variants.deleteFailed"), cx);
                }
            },
        ));
    }

    // -- option builder

    fn add_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = common::input(window, cx, t("erp.products.variants.optionName"), "");
        let draft = common::input(
            window,
            cx,
            t("erp.products.variants.addValuePlaceholder"),
            "",
        );
        self.watch(&name, cx);
        let ix_draft = draft.clone();
        self.subs.push(cx.subscribe_in(
            &draft,
            window,
            move |this, input, e: &InputEvent, window, cx| {
                let commit = match e {
                    InputEvent::PressEnter { .. } | InputEvent::Blur => true,
                    InputEvent::Change => input.read(cx).value().contains(','),
                    InputEvent::Focus => false,
                };
                if commit {
                    this.commit_value(&ix_draft, window, cx);
                }
            },
        ));
        self.groups.push(OptionGroup {
            name,
            values: vec![],
            draft,
        });
        cx.notify();
    }

    fn commit_value(
        &mut self,
        draft: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = draft.read(cx).value().to_string();
        if raw.trim().trim_matches(',').trim().is_empty() {
            if raw.contains(',') {
                common::set_value(draft, "", window, cx);
            }
            return;
        }
        if let Some(g) = self.groups.iter_mut().find(|g| g.draft == *draft) {
            add_values(&mut g.values, &raw);
        }
        common::set_value(draft, "", window, cx);
        cx.notify();
    }

    fn group_values(&self, cx: &App) -> Vec<(String, Vec<String>)> {
        self.groups
            .iter()
            .map(|g| (common::value(&g.name, cx), g.values.clone()))
            .collect()
    }

    fn existing_attrs(&self) -> Vec<Attrs> {
        self.rows.iter().map(|r| r.attrs.clone()).collect()
    }

    fn generate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let combos = new_combinations(&self.group_values(cx), &self.existing_attrs());
        if combos.is_empty() {
            notify::error(window, t("erp.products.variants.allExist"), cx);
            return;
        }
        let (base_sku, base_price) = self
            .product
            .ready()
            .map(|d| (d.product.sku.clone(), d.product.sale_price))
            .unwrap_or_default();
        self.drafts = combos
            .into_iter()
            .map(|attrs| {
                let sku = common::input(
                    window,
                    cx,
                    t("erp.products.variants.sku"),
                    format!("{base_sku}-{}", sku_suffix(&attrs)),
                );
                let price = common::input(
                    window,
                    cx,
                    t("erp.products.variants.price"),
                    common::num_text(base_price),
                );
                let stock = common::input(window, cx, t("erp.products.variants.stock"), "0");
                DraftRow {
                    name: variant_name(&attrs),
                    attrs,
                    sku,
                    price,
                    stock,
                }
            })
            .collect();
        cx.notify();
    }

    fn create_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drafts.is_empty() || self.creating {
            return;
        }
        let mut batch = vec![];
        for d in &self.drafts {
            let parsed = (
                common::parse_non_negative(&common::value(&d.price, cx)),
                common::parse_non_negative(&common::value(&d.stock, cx)),
            );
            let (price, stock) = match parsed {
                (Ok(p), Ok(s)) => (p.unwrap_or(0.0), s.unwrap_or(0.0)),
                (Err(e), _) | (_, Err(e)) => {
                    notify::error(window, common::num_error_text(e), cx);
                    return;
                }
            };
            let name = if d.name.trim().is_empty() {
                variant_name(&d.attrs)
            } else {
                d.name.trim().to_string()
            };
            batch.push((
                signature(&d.attrs),
                CreateVariantRequest {
                    product_id: self.id.into(),
                    name,
                    sku: common::value(&d.sku, cx),
                    barcode: String::new(),
                    cost_price: 0.0,
                    sale_price: price,
                    stock_quantity: stock,
                    attributes: attributes_json(&d.attrs),
                    is_active: true,
                },
            ));
        }
        let total = batch.len();
        self.creating = true;
        // Sequential, stopping at the first failure; rows already created are
        // dropped so a retry cannot create them twice.
        self._variant_action = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                let mut created = vec![];
                for (sig, body) in batch {
                    if let Err(e) = VariantServiceClient(c).create_variant(&body) {
                        return Ok::<_, ApiError>((created, Some(e)));
                    }
                    created.push(sig);
                }
                Ok((created, None))
            },
            move |this, r, window, cx| {
                this.creating = false;
                let Ok((created, failure)) = r else { return };
                this.drafts
                    .retain(|d| !created.contains(&signature(&d.attrs)));
                let n = created.len().to_string();
                match failure {
                    None => {
                        notify::success(
                            window,
                            t_count(
                                "erp.products.variants.created",
                                created.len() as i64,
                                &[("count", &n)],
                            ),
                            cx,
                        );
                        this.drafts.clear();
                        this.groups.clear();
                    }
                    Some(e) => {
                        log::warn!("create variant: {e:?}");
                        let msg = if created.is_empty() {
                            t("erp.products.variants.createFailed")
                        } else {
                            t_args(
                                "erp.products.variants.createPartial",
                                &[("count", &n), ("total", &total.to_string())],
                            )
                        };
                        notify::error(window, msg, cx);
                    }
                }
                if !created.is_empty() {
                    this.load_variants(window, cx);
                }
            },
        ));
        cx.notify();
    }

    // -- rendering

    fn header(&self, d: &Detail, cx: &mut Context<Self>) -> AnyElement {
        let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
        let mut actions = vec![];
        if can(cx, "erp:products:edit") {
            let id = self.id;
            actions.push(
                Button::new("edit-product")
                    .outline()
                    .small()
                    .icon(IconName::Pencil)
                    .label(t("erp.products.detail.edit"))
                    .on_click(move |_, _, cx| navigate(format!("/erp/products/{id}/edit"), cx))
                    .into_any_element(),
            );
        }
        if can(cx, "erp:products:delete") {
            actions.push(
                Button::new("delete-product")
                    .danger()
                    .small()
                    .icon(IconName::Trash)
                    .label(t("erp.products.detail.delete"))
                    .loading(self.deleting)
                    .disabled(self.deleting)
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_delete(window, cx)))
                    .into_any_element(),
            );
        }
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_1()
                    .text_sm()
                    .child(
                        div()
                            .id("crumb-inventory")
                            .cursor_pointer()
                            .text_color(cx.theme().muted_foreground)
                            .hover(|s| s.underline())
                            .child(t("erpNav.inventory"))
                            .on_click(|_, _, cx| navigate("/erp/inventory", cx)),
                    )
                    .child(div().text_color(cx.theme().muted_foreground).child(if rtl {
                        "‹"
                    } else {
                        "›"
                    }))
                    .child(div().child(d.product.name.clone())),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .w_full()
                    .items_start()
                    .justify_between()
                    .gap_4()
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_3()
                            .items_center()
                            .child(
                                Button::new("back")
                                    .ghost()
                                    .small()
                                    .icon(if rtl {
                                        IconName::ArrowRight
                                    } else {
                                        IconName::ArrowLeft
                                    })
                                    .accessibility_label(t("common.back"))
                                    .on_click(|_, _, cx| navigate("/erp/inventory", cx)),
                            )
                            .child(
                                v_flex()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_semibold()
                                            .text_start(cx)
                                            .child(d.product.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family("monospace")
                                            .text_color(cx.theme().muted_foreground)
                                            .text_start(cx)
                                            .child(d.product.sku.clone()),
                                    ),
                            ),
                    )
                    .child(h_flex().flex_row_dir(cx).gap_2().children(actions)),
            )
            .into_any_element()
    }

    fn summary(&self, d: &Detail, cx: &mut Context<Self>) -> AnyElement {
        let p = &d.product;
        let mut chips = vec![common::stock_tag(self.stock, p.low_stock_threshold)];
        if p.category_id.get() != 0 {
            let name = d.category.clone().unwrap_or_else(|| {
                t_args(
                    "desktopErp.productDetail.categoryFallback",
                    &[("id", &p.category_id.to_string())],
                )
            });
            chips.push(widgets::status_tag(name, Tone::Neutral).into_any_element());
        }
        if p.brand_id.get() != 0 {
            let name = d.brand.clone().unwrap_or_else(|| {
                t_args(
                    "desktopErp.productDetail.brandFallback",
                    &[("id", &p.brand_id.to_string())],
                )
            });
            chips.push(widgets::status_tag(name, Tone::Info).into_any_element());
        }
        let label = |k: &str, cx: &App| {
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .text_start(cx)
                .child(t(k))
        };
        let tile = |k: &str, value: AnyElement, cx: &App| {
            v_flex()
                .flex_1()
                .min_w(px(120.))
                .gap_1()
                .child(label(k, cx))
                .child(value)
        };
        let big = |s: String, color: Option<Hsla>, cx: &App| {
            div()
                .text_lg()
                .font_bold()
                .text_start(cx)
                .when_some(color, |d, c| d.text_color(c))
                .child(s)
                .into_any_element()
        };
        let margin = margin_percent(p.sale_price, p.cost_price)
            .map(|m| format!("{m}%"))
            .unwrap_or_else(|| "—".into());
        let stock_el = if can(cx, "erp:inventory:adjust") {
            h_flex()
                .flex_row_dir(cx)
                .items_center()
                .gap_1()
                .rounded_lg()
                .p_0p5()
                .bg(cx.theme().muted)
                .child(
                    Button::new("stock-dec")
                        .ghost()
                        .small()
                        .icon(IconName::Minus)
                        .disabled(true)
                        .tooltip(t("erp.inventory.decreaseUnsupported"))
                        .accessibility_label(t("desktopErp.productDetail.decreaseStock")),
                )
                .child(
                    div()
                        .min_w(px(32.))
                        .text_center()
                        .text_sm()
                        .font_semibold()
                        .child(common::qty(self.stock)),
                )
                .child(
                    Button::new("stock-inc")
                        .ghost()
                        .small()
                        .icon(IconName::Plus)
                        .accessibility_label(t("desktopErp.productDetail.increaseStock"))
                        .on_click(cx.listener(|this, _, window, cx| this.bump_stock(window, cx))),
                )
                .into_any_element()
        } else {
            big(common::qty(self.stock), None, cx)
        };
        widgets::card(cx)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_4()
                    .child(
                        div()
                            .size(px(96.))
                            .flex_none()
                            .rounded_lg()
                            .bg(cx.theme().muted)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                gpui_kit::component::Icon::new(IconName::Package)
                                    .size_8()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_2()
                            .child(
                                h_flex()
                                    .flex_row_dir(cx)
                                    .flex_wrap()
                                    .gap_2()
                                    .children(chips),
                            )
                            .when(!p.description.is_empty(), |c| {
                                c.child(widgets::muted(p.description.clone(), cx))
                            }),
                    ),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_4()
                    .pt_4()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(tile(
                        "erp.products.costPrice",
                        big(common::money(p.cost_price, cx), None, cx),
                        cx,
                    ))
                    .child(tile(
                        "erp.products.salePrice",
                        big(
                            common::money(p.sale_price, cx),
                            Some(cx.theme().primary),
                            cx,
                        ),
                        cx,
                    ))
                    .child(tile(
                        "erp.products.margin",
                        big(margin, Some(cx.theme().success), cx),
                        cx,
                    ))
                    .child(tile("erpCommon.stock", stock_el, cx)),
            )
            .into_any_element()
    }

    fn history_card(&self, title_key: &str, empty_key: &str, cx: &App) -> AnyElement {
        widgets::card(cx)
            .child(widgets::section_title(t(title_key), cx))
            .child(
                div()
                    .py_4()
                    .w_full()
                    .text_center()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(t(empty_key)),
            )
            .into_any_element()
    }

    fn sidebar(&self, d: &Detail, cx: &App) -> AnyElement {
        let p = &d.product;
        let code = if p.barcode.is_empty() {
            p.sku.clone()
        } else {
            p.barcode.clone()
        };
        let lead = if p.lead_time_days != 0 {
            p.lead_time_days
        } else {
            7
        };
        let reorder = if p.reorder_quantity != 0.0 {
            p.reorder_quantity
        } else {
            p.low_stock_threshold
        };
        let unit = if p.unit.is_empty() {
            "pcs".to_string()
        } else {
            p.unit.clone()
        };
        v_flex()
            .w(px(300.))
            .flex_none()
            .gap_4()
            .child(
                widgets::card(cx)
                    .child(widgets::section_title(t("erp.products.barcode"), cx))
                    .child(barcode_view(&code, 240., 60.)),
            )
            .child(
                widgets::card(cx)
                    .child(widgets::section_title(
                        t("desktopErp.productDetail.supplierInfo"),
                        cx,
                    ))
                    .child(widgets::key_value(
                        t("erp.products.leadTime"),
                        t_count(
                            "desktopErp.productDetail.days",
                            lead as i64,
                            &[("count", &lead.to_string())],
                        ),
                        cx,
                    ))
                    .child(widgets::key_value(
                        t("erp.products.reorderPoint"),
                        t_count(
                            "erp.products.unitsCount",
                            reorder.round() as i64,
                            &[("count", &common::qty(reorder))],
                        ),
                        cx,
                    ))
                    .child(widgets::key_value(t("erp.products.unit"), unit, cx)),
            )
            .child(
                widgets::card(cx)
                    .child(widgets::section_title(
                        t("desktopErp.productDetail.activity"),
                        cx,
                    ))
                    .child(
                        div()
                            .py_2()
                            .text_center()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(t("erp.products.detail.noActivity")),
                    ),
            )
            .into_any_element()
    }

    fn grid_row(cells: Vec<AnyElement>, cx: &App) -> Div {
        let widths = [1.6, 1.4, 0.9, 0.9];
        h_flex()
            .flex_row_dir(cx)
            .w_full()
            .items_center()
            .gap_2()
            .py_2()
            .children(cells.into_iter().enumerate().map(|(i, c)| {
                match widths.get(i) {
                    Some(w) => div()
                        .flex_grow(*w)
                        .flex_shrink_0()
                        .flex_basis(px(0.))
                        .min_w_0()
                        .child(c),
                    None => div().flex_none().child(c),
                }
            }))
    }

    fn matrix(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let head = |k: &str| {
            div()
                .text_xs()
                .font_semibold()
                .text_color(muted)
                .child(t(k))
                .into_any_element()
        };
        let mut card = widgets::card(cx).child(
            v_flex()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .child(gpui_kit::component::Icon::new(IconName::Tag).size_4())
                        .child(widgets::section_title(t("erp.products.variants.title"), cx)),
                )
                .child(widgets::muted(t("erp.products.variants.subtitle"), cx)),
        );

        match &self.variants {
            Loadable::Failed(e) => {
                card = card.child(widgets::error_state(
                    e,
                    cx.listener(|this, _, window, cx| this.load_variants(window, cx)),
                    cx,
                ));
            }
            Loadable::Idle | Loadable::Loading => card = card.child(widgets::loading_state(cx)),
            Loadable::Ready(()) if !self.rows.is_empty() => {
                let mut table = v_flex().child(Self::grid_row(
                    vec![
                        head("erp.products.variants.variant"),
                        head("erp.products.variants.sku"),
                        head("erp.products.variants.price"),
                        head("erp.products.variants.stock"),
                        div().w(px(120.)).into_any_element(),
                    ],
                    cx,
                ));
                for (ix, row) in self.rows.iter().enumerate() {
                    let v = &row.variant;
                    let dirty = common::value(&row.sku, cx) != v.sku.trim()
                        || common::parse_num(&common::value(&row.price, cx))
                            .ok()
                            .flatten()
                            .unwrap_or(f64::NAN)
                            != v.sale_price
                        || common::parse_num(&common::value(&row.stock, cx))
                            .ok()
                            .flatten()
                            .unwrap_or(f64::NAN)
                            != v.stock_quantity;
                    let id = v.id.get();
                    let mut actions = h_flex().flex_row_dir(cx).w(px(120.)).gap_1().justify_end();
                    if dirty {
                        actions = actions.child(
                            Button::new(("save-variant", ix))
                                .primary()
                                .xsmall()
                                .icon(IconName::Check)
                                .label(t("erp.products.variants.save"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.save_row(ix, window, cx)
                                })),
                        );
                    }
                    actions = if row.confirming {
                        actions
                            .child(
                                Button::new(("confirm-del-variant", ix))
                                    .danger()
                                    .xsmall()
                                    .label(t("erpCommon.delete"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.delete_row(id, window, cx)
                                    })),
                            )
                            .child(
                                Button::new(("cancel-del-variant", ix))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::X)
                                    .accessibility_label(t("erpCommon.cancel"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(r) = this.rows.get_mut(ix) {
                                            r.confirming = false;
                                        }
                                        cx.notify();
                                    })),
                            )
                    } else {
                        actions.child(
                            Button::new(("del-variant", ix))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Trash)
                                .accessibility_label(t("erpCommon.delete"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(r) = this.rows.get_mut(ix) {
                                        r.confirming = true;
                                    }
                                    cx.notify();
                                })),
                        )
                    };
                    let name = v_flex()
                        .child(
                            div()
                                .text_sm()
                                .font_medium()
                                .truncate()
                                .text_start(cx)
                                .child(v.name.clone()),
                        )
                        .child(h_flex().flex_row_dir(cx).flex_wrap().gap_1().children(
                            row.attrs.iter().map(|(k, val)| {
                                widgets::status_tag(format!("{k}: {val}"), Tone::Neutral)
                            }),
                        ));
                    table = table.child(
                        Self::grid_row(
                            vec![
                                name.into_any_element(),
                                Input::new(&row.sku).small().into_any_element(),
                                Input::new(&row.price).small().into_any_element(),
                                Input::new(&row.stock).small().into_any_element(),
                                actions.into_any_element(),
                            ],
                            cx,
                        )
                        .border_t_1()
                        .border_color(cx.theme().border),
                    );
                }
                card = card.child(table);
            }
            Loadable::Ready(()) => {}
        }

        // Option groups.
        for (gx, g) in self.groups.iter().enumerate() {
            let chips = g.values.iter().map(|v| {
                let value = v.clone();
                h_flex()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_1()
                    .ps(px(8.), cx)
                    .rounded_full()
                    .bg(cx.theme().muted)
                    .text_xs()
                    .child(v.clone())
                    .child(
                        Button::new(SharedString::from(format!("rm-val-{gx}-{v}")))
                            .ghost()
                            .xsmall()
                            .icon(IconName::X)
                            .accessibility_label(t("erpCommon.remove"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(g) = this.groups.get_mut(gx) {
                                    g.values.retain(|x| *x != value);
                                }
                                cx.notify();
                            })),
                    )
            });
            card = card.child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_2()
                            .child(div().flex_1().child(Input::new(&g.name).small()))
                            .child(
                                Button::new(("rm-group", gx))
                                    .ghost()
                                    .small()
                                    .icon(IconName::X)
                                    .accessibility_label(t("erpCommon.remove"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if gx < this.groups.len() {
                                            this.groups.remove(gx);
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .children(chips)
                            .child(div().w(px(220.)).child(Input::new(&g.draft).small())),
                    ),
            );
        }

        let combos = cartesian(&self.group_values(cx));
        let new_count = new_combinations(&self.group_values(cx), &self.existing_attrs()).len();
        let builder_actions = h_flex()
            .flex_row_dir(cx)
            .gap_2()
            .child(
                Button::new("add-option")
                    .outline()
                    .small()
                    .icon(IconName::Plus)
                    .label(t("erp.products.variants.addOption"))
                    .on_click(cx.listener(|this, _, window, cx| this.add_group(window, cx))),
            )
            .when(!combos.is_empty(), |row| {
                row.child(
                    Button::new("generate")
                        .primary()
                        .small()
                        .icon(IconName::WandSparkles)
                        .label(t_count(
                            "erp.products.variants.generateBtn",
                            new_count as i64,
                            &[("count", &new_count.to_string())],
                        ))
                        .on_click(cx.listener(|this, _, window, cx| this.generate(window, cx))),
                )
            });

        let empty = matches!(self.variants, Loadable::Ready(()))
            && self.rows.is_empty()
            && self.groups.is_empty()
            && self.drafts.is_empty();
        if empty {
            card = card.child(widgets::muted(t("erp.products.variants.empty"), cx));
        }
        card = card.child(builder_actions);

        if !self.drafts.is_empty() {
            let mut table = v_flex().gap_1().child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(muted)
                    .child(t("erp.products.variants.preview")),
            );
            for (ix, d) in self.drafts.iter().enumerate() {
                table = table.child(Self::grid_row(
                    vec![
                        div()
                            .text_sm()
                            .truncate()
                            .text_start(cx)
                            .child(d.name.clone())
                            .into_any_element(),
                        Input::new(&d.sku).small().into_any_element(),
                        Input::new(&d.price).small().into_any_element(),
                        Input::new(&d.stock).small().into_any_element(),
                        Button::new(("rm-draft", ix))
                            .ghost()
                            .xsmall()
                            .icon(IconName::X)
                            .accessibility_label(t("erpCommon.remove"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if ix < this.drafts.len() {
                                    this.drafts.remove(ix);
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    ],
                    cx,
                ));
            }
            let n = self.drafts.len();
            card = card.child(table).child(
                h_flex().flex_row_dir(cx).child(
                    Button::new("create-all")
                        .primary()
                        .small()
                        .loading(self.creating)
                        .disabled(self.creating)
                        .label(if self.creating {
                            t("erp.products.variants.creating")
                        } else {
                            t_count(
                                "erp.products.variants.createAll",
                                n as i64,
                                &[("count", &n.to_string())],
                            )
                        })
                        .on_click(cx.listener(|this, _, window, cx| this.create_all(window, cx))),
                ),
            );
        }
        card.into_any_element()
    }
}

/// Every variant, or one product's (`product_id` 0 lists all, as the web
/// sends it).
pub(crate) fn fetch_variants(
    c: &Client,
    product_id: Option<i64>,
) -> Result<Vec<Variant>, ApiError> {
    common::fetch_all(c, |c, offset| {
        let r = VariantServiceClient(c).list_variants(&ListVariantsQuery {
            product_id: Some(product_id.unwrap_or(0).into()),
            limit: Some(LIST_LIMIT),
            offset: Some(offset),
        })?;
        Ok((r.variants, r.has_more))
    })
}

impl Render for ProductDetailPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.product {
            Loadable::Failed(ApiError::NotFound(_)) => widgets::empty_state(
                IconName::PackageX,
                t("erp.products.detail.notFound"),
                Some(t("erp.products.detail.notFoundDescription").into()),
                Some(
                    Button::new("back-inventory")
                        .outline()
                        .small()
                        .label(t("erp.products.detail.backToInventory"))
                        .on_click(|_, _, cx| navigate("/erp/inventory", cx))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element(),
            Loadable::Ready(d) => {
                // Rendering borrows `self` immutably while listeners need `cx`.
                let d = Detail {
                    product: d.product.clone(),
                    category: d.category.clone(),
                    brand: d.brand.clone(),
                };
                let main = v_flex()
                    .flex_1()
                    .min_w(px(420.))
                    .gap_4()
                    .child(self.summary(&d, cx))
                    .child(self.history_card(
                        "desktopErp.productDetail.stockHistory",
                        "erp.products.noStockHistory",
                        cx,
                    ))
                    .child(self.history_card(
                        "desktopErp.productDetail.salesHistory",
                        "erp.products.noSalesHistory",
                        cx,
                    ))
                    .child(self.matrix(cx))
                    .child(self.recipe.clone());
                v_flex()
                    .gap_5()
                    .child(self.header(&d, cx))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .items_start()
                            .gap_4()
                            .child(main)
                            .child(self.sidebar(&d, cx)),
                    )
                    .into_any_element()
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        v_flex()
            .id("erp-product-detail")
            .size_full()
            .overflow_y_scroll()
            .p_6()
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        add_values, attributes_json, barcode_bars, cartesian, margin_percent, new_combinations,
        parse_attributes, signature, sku_suffix, variant_name,
    };

    fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
        p.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn group(name: &str, values: &[&str]) -> (String, Vec<String>) {
        (
            name.to_string(),
            values.iter().map(|v| v.to_string()).collect(),
        )
    }

    #[test]
    fn combinations_cover_every_named_group_in_order() {
        let combos = cartesian(&[
            group("Size", &["S", "M"]),
            group("Color", &["Red", "Blue"]),
            group(" ", &["x"]),
            group("Fit", &[]),
        ]);
        assert_eq!(combos.len(), 4);
        assert_eq!(combos[0], pairs(&[("Size", "S"), ("Color", "Red")]));
        assert_eq!(combos[3], pairs(&[("Size", "M"), ("Color", "Blue")]));
        assert!(cartesian(&[group("", &["a"])]).is_empty());
    }

    #[test]
    fn existing_variants_are_skipped_regardless_of_attribute_order() {
        let existing = vec![parse_attributes(r#"{"Color":"Red","Size":"S"}"#)];
        let fresh = new_combinations(
            &[group("Size", &["S", "M"]), group("Color", &["Red"])],
            &existing,
        );
        assert_eq!(fresh, vec![pairs(&[("Size", "M"), ("Color", "Red")])]);
        assert_eq!(signature(&pairs(&[("b", "1"), ("a", "2")])), "a=2|b=1");
    }

    #[test]
    fn attributes_round_trip_and_tolerate_bad_json() {
        let attrs = pairs(&[("Size", "Extra Large"), ("Color", "Navy \"blue\"")]);
        let back = parse_attributes(&attributes_json(&attrs));
        assert_eq!(signature(&back), signature(&attrs));
        assert!(parse_attributes("not json").is_empty());
        assert!(parse_attributes("[1,2]").is_empty());
        assert_eq!(parse_attributes(r#"{"n":3}"#), pairs(&[("n", "3")]));
    }

    #[test]
    fn generated_names_and_skus_follow_the_web() {
        let attrs = pairs(&[("Size", "x large"), ("Color", "red")]);
        assert_eq!(sku_suffix(&attrs), "XLARGE-RED");
        assert_eq!(variant_name(&attrs), "x large / red");
    }

    #[test]
    fn value_entry_splits_commas_and_dedupes() {
        let mut values = vec!["S".to_string()];
        add_values(&mut values, "S, M,, L ");
        assert_eq!(values, vec!["S", "M", "L"]);
    }

    #[test]
    fn margin_needs_a_sale_price() {
        assert_eq!(margin_percent(0.0, 5.0), None);
        assert_eq!(margin_percent(10.0, 7.5), Some(25));
        assert_eq!(margin_percent(10.0, 12.0), Some(-20));
    }

    #[test]
    fn barcode_has_six_bars_per_character() {
        assert_eq!(barcode_bars("AB").len(), 12);
        assert!(barcode_bars("").is_empty());
        assert!(barcode_bars("A").iter().all(|b| (1..=3).contains(b)));
    }
}
