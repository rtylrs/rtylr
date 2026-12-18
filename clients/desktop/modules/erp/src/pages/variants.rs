//! `/erp/variants`: every product variant, with a create form (web
//! `Variants.tsx`; the web offers no edit or delete here).

use super::product_detail::{fetch_variants, parse_attributes};
use crate::common::{self, Choice, LIST_LIMIT};
use contracts::erp::product::v1::{ListProductsQuery, Product, ProductServiceClient};
use contracts::erp::variant::v1::{CreateVariantRequest, Variant, VariantServiceClient};
use gpui_kit::component::{
    button::Button,
    input::{Input, InputState},
    select::{Select, SelectState},
};
use rtylr_ui::prelude::*;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| VariantsPage::new(window, cx)).into()
}

/// The web's `StockBadge` levels with its defaults (low under 10, excess
/// over 500).
fn stock_level(stock: f64) -> (&'static str, Tone) {
    if stock <= 0.0 {
        ("erp.products.status.outOfStock", Tone::Danger)
    } else if stock < 10.0 {
        ("erp.products.status.lowStock", Tone::Warning)
    } else if stock > 500.0 {
        ("desktopErp.variants.excess", Tone::Info)
    } else {
        ("erp.products.status.inStock", Tone::Success)
    }
}

#[derive(Debug, PartialEq)]
enum FormError {
    Product,
    Name,
    Price,
}

/// Validates the create form in the web's order; the price may be blank (0).
fn validate(product: Option<&str>, name: &str, price: &str) -> Result<(i64, f64), FormError> {
    let id = product
        .and_then(|p| p.trim().parse::<i64>().ok())
        .filter(|id| *id > 0)
        .ok_or(FormError::Product)?;
    if name.trim().is_empty() {
        return Err(FormError::Name);
    }
    let price = common::parse_non_negative(price)
        .map_err(|_| FormError::Price)?
        .unwrap_or(0.0);
    Ok((id, price))
}

struct CreateForm {
    products: Loadable<()>,
    product: Entity<SelectState<Vec<Choice>>>,
    name: Entity<InputState>,
    sku: Entity<InputState>,
    price: Entity<InputState>,
    error: Option<String>,
}

pub struct VariantsPage {
    variants: Loadable<Vec<Variant>>,
    table: Entity<gpui_kit::component::table::TableState<RecordTable<Variant>>>,
    form: Option<CreateForm>,
    saving: bool,
    _currency: Option<Task<()>>,
    _load: Option<Task<()>>,
    _products: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl VariantsPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let columns =
            vec![
                ColumnDef::new("name", t("erp.products.variants.variant"), |v: &Variant| {
                    v.name.clone().into()
                })
                .width(220.),
                ColumnDef::new("sku", t("erp.products.variants.sku"), |v: &Variant| {
                    v.sku.clone().into()
                })
                .width(140.),
                ColumnDef::new("attributes", t("erp.variants.attributes"), |v: &Variant| {
                    parse_attributes(&v.attributes)
                        .iter()
                        .map(|(k, val)| format!("{k}: {val}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                        .into()
                })
                .width(240.)
                .view(|v, _, _| {
                    h_flex()
                        .gap_1()
                        .overflow_hidden()
                        .children(parse_attributes(&v.attributes).into_iter().map(|(k, val)| {
                            widgets::status_tag(format!("{k}: {val}"), Tone::Neutral)
                        }))
                        .into_any_element()
                }),
                ColumnDef::new("stock", t("erp.products.variants.stock"), |v: &Variant| {
                    common::qty(v.stock_quantity).into()
                })
                .width(100.)
                .end()
                .sortable(|a, b| a.stock_quantity.total_cmp(&b.stock_quantity)),
                ColumnDef::new("price", t("erpCommon.price"), |v: &Variant| {
                    common::num_text(v.sale_price).into()
                })
                .width(130.)
                .end()
                .view(|v, _, cx| {
                    div()
                        .child(common::money(v.sale_price, cx))
                        .into_any_element()
                })
                .sortable(|a, b| a.sale_price.total_cmp(&b.sale_price)),
                ColumnDef::new("status", t("erpCommon.status"), |v: &Variant| {
                    t(stock_level(v.stock_quantity).0).into()
                })
                .width(130.)
                .view(|v, _, _| {
                    let (k, tone) = stock_level(v.stock_quantity);
                    widgets::status_tag(t(k), tone).into_any_element()
                }),
            ];
        let table = record_table(columns, vec![], t("erp.variants.empty.title"), window, cx);
        let mut page = Self {
            variants: Loadable::Loading,
            table,
            form: None,
            saving: false,
            _currency: common::ensure_currency(cx),
            _load: None,
            _products: None,
            _save: None,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.variants = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| fetch_variants(c, None),
            |this, r, cx| {
                if let Ok(rows) = &r {
                    set_rows(&this.table, rows.clone(), cx);
                }
                this.variants = r.into();
            },
        ));
    }

    fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let product =
            cx.new(|cx| SelectState::new(Vec::<Choice>::new(), None, window, cx).searchable(true));
        self.form = Some(CreateForm {
            products: Loadable::Loading,
            product,
            name: common::input(window, cx, t("erp.variants.namePlaceholder"), ""),
            sku: common::input(window, cx, t("erp.variants.skuPlaceholder"), ""),
            price: common::input(window, cx, t("erpCommon.price"), ""),
            error: None,
        });
        self.load_products(window, cx);
        cx.notify();
    }

    fn load_products(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.form.as_mut() {
            f.products = Loadable::Loading;
        }
        self._products = Some(spawn_api_in(
            window,
            cx,
            |c| {
                common::fetch_all(c, |c, offset| {
                    let r = ProductServiceClient(c).list_products(&ListProductsQuery {
                        search: Some(String::new()),
                        category_id: Some(0.into()),
                        limit: Some(LIST_LIMIT),
                        offset: Some(offset),
                    })?;
                    Ok((r.products, r.has_more))
                })
            },
            |this, r: Result<Vec<Product>, ApiError>, window, cx| {
                let Some(form) = this.form.as_mut() else {
                    return;
                };
                match r {
                    Ok(products) => {
                        let items = products
                            .iter()
                            .map(|p| {
                                let title = if p.sku.is_empty() {
                                    p.name.clone()
                                } else {
                                    format!("{} ({})", p.name, p.sku)
                                };
                                Choice::new(p.id.to_string(), title)
                            })
                            .collect();
                        common::set_choices(&form.product, items, None, window, cx);
                        form.products = Loadable::Ready(());
                    }
                    Err(e) => form.products = Loadable::Failed(e),
                }
            },
        ));
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let product = common::selected(&form.product, cx);
        let name = common::value(&form.name, cx);
        let (product_id, price) =
            match validate(product.as_deref(), &name, &common::value(&form.price, cx)) {
                Ok(v) => v,
                Err(e) => {
                    form.error = Some(t(match e {
                        FormError::Product => "erp.variants.productIdRequired",
                        FormError::Name => "erp.variants.nameRequired",
                        FormError::Price => "erp.variants.priceNegative",
                    }));
                    cx.notify();
                    return;
                }
            };
        form.error = None;
        let body = CreateVariantRequest {
            product_id: product_id.into(),
            name,
            sku: common::value(&form.sku, cx),
            barcode: String::new(),
            cost_price: 0.0,
            sale_price: price,
            stock_quantity: 0.0,
            attributes: "{}".into(),
            is_active: true,
        };
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| VariantServiceClient(c).create_variant(&body),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("erp.variants.created"), cx);
                        this.form = None;
                        this.load(cx);
                    }
                    Err(e) => {
                        log::warn!("create variant: {e:?}");
                        notify::error(window, t("erp.variants.createFailed"), cx);
                    }
                }
            },
        ));
        cx.notify();
    }

    fn render_form(&self, form: &CreateForm, cx: &mut Context<Self>) -> AnyElement {
        let (placeholder, disabled) = match &form.products {
            Loadable::Idle | Loadable::Loading => (t("erp.variants.loadingProducts"), true),
            Loadable::Failed(_) => (t("erp.variants.productsUnavailable"), true),
            Loadable::Ready(()) => (t("erp.variants.selectProduct"), false),
        };
        let picker = Select::new(&form.product)
            .placeholder(placeholder)
            .search_placeholder(t("erp.variants.productSearch"))
            .accessibility_label(t("erp.variants.selectProduct"))
            .disabled(disabled);
        widgets::card(cx)
            .max_w(px(560.))
            .child(widgets::section_title(t("erp.variants.newVariant"), cx))
            .child(widgets::field(t("erpCommon.product"), picker, None, cx))
            .when(form.products.error().is_some(), |c| {
                c.child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .child(widgets::inline_error(
                            form.products.error().map(error_message).unwrap_or_default(),
                            cx,
                        ))
                        .child(
                            common::outline_button("retry-products", t("desktop.actions.retry"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.load_products(window, cx)
                                })),
                        ),
                )
            })
            .child(widgets::field(
                t("erpCommon.name"),
                Input::new(&form.name),
                None,
                cx,
            ))
            .child(common::form_row(
                vec![
                    widgets::field(
                        t("erp.products.variants.sku"),
                        Input::new(&form.sku),
                        None,
                        cx,
                    )
                    .into_any_element(),
                    widgets::field(t("erpCommon.price"), Input::new(&form.price), None, cx)
                        .into_any_element(),
                ],
                cx,
            ))
            .when_some(form.error.clone(), |c, e| {
                c.child(widgets::inline_error(e, cx))
            })
            .child(common::form_actions(
                self.saving,
                t("erp.common.create"),
                cx.listener(|this, _, _, cx| {
                    this.form = None;
                    cx.notify();
                }),
                cx.listener(|this, _, window, cx| this.submit(window, cx)),
                cx,
            ))
            .into_any_element()
    }
}

impl Render for VariantsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = vec![];
        if can(cx, "erp:products:create") {
            actions.push(
                common::primary_button("new-variant", t("erp.variants.newVariant"), IconName::Plus)
                    .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                    .into_any_element(),
            );
        }
        let form = self.form.as_ref().map(|f| self.render_form(f, cx));
        let ready = match &self.variants {
            Loadable::Ready(v) if v.is_empty() => Some(
                widgets::empty_state(
                    IconName::Layers,
                    t("erp.variants.empty.title"),
                    Some(t("erp.variants.empty.description").into()),
                    can(cx, "erp:products:create").then(|| {
                        Button::new("empty-add")
                            .outline()
                            .small()
                            .label(t("erp.variants.addVariant"))
                            .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                            .into_any_element()
                    }),
                    cx,
                )
                .into_any_element(),
            ),
            Loadable::Ready(_) => Some(
                div()
                    .h(px(520.))
                    .child(table_view(&self.table))
                    .into_any_element(),
            ),
            _ => None,
        };
        let body = common::show(
            &self.variants,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-variants",
            widgets::page_header(
                t("erpNav.titles.variants"),
                Some(t("erp.variants.subtitle").into()),
                actions,
                cx,
            ),
            v_flex().gap_4().children(form).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{stock_level, validate, FormError};

    #[test]
    fn create_form_validates_in_the_web_order() {
        assert_eq!(validate(None, "", "-1"), Err(FormError::Product));
        assert_eq!(validate(Some("0"), "x", ""), Err(FormError::Product));
        assert_eq!(validate(Some("4"), "  ", ""), Err(FormError::Name));
        assert_eq!(validate(Some("4"), "L", "-2"), Err(FormError::Price));
        assert_eq!(validate(Some("4"), "L", "abc"), Err(FormError::Price));
        assert_eq!(validate(Some("4"), "L", ""), Ok((4, 0.0)));
        assert_eq!(validate(Some("4"), "L", "9,5"), Ok((4, 9.5)));
    }

    #[test]
    fn badge_levels_match_the_web_defaults() {
        assert_eq!(stock_level(0.0).0, "erp.products.status.outOfStock");
        assert_eq!(stock_level(9.0).0, "erp.products.status.lowStock");
        assert_eq!(stock_level(10.0).0, "erp.products.status.inStock");
        assert_eq!(stock_level(501.0).0, "desktopErp.variants.excess");
    }
}
