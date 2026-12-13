//! `/erp/products/new` and `/erp/products/:id/edit`: the full product form
//! (web `QuickAddProductModal.tsx`, shown as a page on desktop).

use crate::common::{self, Choice, ChoiceSelect, NumError, LIST_LIMIT};
use contracts::erp::brand::v1::{BrandServiceClient, ListBrandsQuery};
use contracts::erp::category::v1::{CategoryServiceClient, ListCategoriesQuery};
use contracts::erp::product::v1::{
    CreateProductRequest, FullProduct, ProductAttribute, ProductServiceClient, UpdateProductBody,
};
use contracts::erp::supplier::v1::{ListSuppliersQuery, SupplierServiceClient};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    select::Select,
};
use rtylr_ui::prelude::*;

pub fn build_new(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| ProductForm::new(None, window, cx)).into()
}

pub fn build_edit(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    match m.id("id") {
        Some(id) => cx.new(|cx| ProductForm::new(Some(id), window, cx)).into(),
        None => common::redirect("/erp/products".into(), cx),
    }
}

const UNITS: &[&str] = &["kg", "g", "L", "mL", "pcs", "boxes", "bags", "cases"];

/// The form's text as typed, before validation.
#[derive(Clone, Debug, Default)]
pub(crate) struct RawProduct {
    pub name: String,
    pub sku: String,
    pub category_id: Option<i64>,
    pub supplier_id: Option<i64>,
    pub brand_id: Option<i64>,
    pub barcode: String,
    pub image_url: String,
    pub description: String,
    pub unit: String,
    pub cost: String,
    pub sale: String,
    pub compare_at: String,
    pub tax_rate: String,
    pub currency: String,
    pub stock: String,
    pub low_stock: String,
    pub reorder: String,
    pub track_inventory: bool,
    pub active: bool,
    pub weight: String,
    pub length: String,
    pub width: String,
    pub height: String,
    pub country: String,
    pub hs_code: String,
    pub lead_time: String,
    pub allow_backorder: bool,
    pub is_supply: bool,
}

/// Field key → message for the first problem in each field.
pub(crate) type FieldErrors = Vec<(&'static str, String)>;

fn err_text(e: NumError) -> String {
    common::num_error_text(e)
}

/// Validates like the web (name and SKU required, no negative cost or sale
/// price) and additionally rejects text in number fields, which the web
/// would have sent as `NaN`.
pub(crate) fn validate(raw: &RawProduct) -> Result<CreateProductRequest, FieldErrors> {
    let mut errors: FieldErrors = vec![];
    let name = raw.name.trim().to_string();
    let sku = raw.sku.trim().to_string();
    if name.is_empty() {
        errors.push(("name", t("erp.products.validation.requiredFields")));
    }
    if sku.is_empty() {
        errors.push(("sku", t("erp.products.validation.requiredFields")));
    }
    let mut num = |field: &'static str, text: &str| -> f64 {
        match common::parse_num(text) {
            Ok(v) => v.unwrap_or(0.0),
            Err(e) => {
                errors.push((field, err_text(e)));
                0.0
            }
        }
    };
    let cost = num("cost", &raw.cost);
    let sale = num("sale", &raw.sale);
    let compare_at_price = num("compare_at", &raw.compare_at);
    let tax_rate = num("tax_rate", &raw.tax_rate);
    let stock_quantity = num("stock", &raw.stock);
    let low_stock_threshold = num("low_stock", &raw.low_stock);
    let reorder_quantity = num("reorder", &raw.reorder);
    let weight = num("weight", &raw.weight);
    let length = num("length", &raw.length);
    let width = num("width", &raw.width);
    let height = num("height", &raw.height);
    let lead_time = num("lead_time", &raw.lead_time);
    if cost < 0.0 {
        errors.push(("cost", t("erp.products.validation.negativeCost")));
    }
    if sale < 0.0 {
        errors.push(("sale", t("erp.products.validation.negativePrice")));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let unit = raw.unit.trim();
    Ok(CreateProductRequest {
        name,
        sku,
        category_id: Some(Int64(raw.category_id.unwrap_or(0))),
        supplier_id: Some(Int64(raw.supplier_id.unwrap_or(0))),
        brand_id: Int64(raw.brand_id.unwrap_or(0)),
        barcode: raw.barcode.trim().to_string(),
        description: raw.description.trim().to_string(),
        unit: if unit.is_empty() {
            "pcs".into()
        } else {
            unit.to_string()
        },
        cost_price: cost,
        sale_price: sale,
        stock_quantity,
        // The desktop form has no picker yet: the server uses the ERP
        // Settings default warehouse.
        opening_warehouse_id: None,
        low_stock_threshold,
        reorder_quantity,
        is_active: raw.active,
        track_inventory: raw.track_inventory,
        compare_at_price,
        tax_rate,
        currency: raw.currency.trim().to_uppercase().chars().take(3).collect(),
        weight,
        weight_unit: "kg".into(),
        length,
        width,
        height,
        dimension_unit: "cm".into(),
        country_of_origin: raw.country.trim().to_uppercase().chars().take(2).collect(),
        hs_code: raw.hs_code.trim().to_string(),
        allow_backorder: raw.allow_backorder,
        is_supply: Some(raw.is_supply),
        lead_time_days: lead_time.round().clamp(0.0, i32::MAX as f64) as i32,
        image_url: raw.image_url.trim().to_string(),
    })
}

pub(crate) fn to_update(p: CreateProductRequest) -> UpdateProductBody {
    UpdateProductBody {
        allow_backorder: p.allow_backorder,
        is_supply: p.is_supply,
        barcode: p.barcode,
        brand_id: p.brand_id,
        category_id: p.category_id,
        compare_at_price: p.compare_at_price,
        cost_price: p.cost_price,
        country_of_origin: p.country_of_origin,
        currency: p.currency,
        description: p.description,
        dimension_unit: p.dimension_unit,
        height: p.height,
        hs_code: p.hs_code,
        image_url: p.image_url,
        is_active: p.is_active,
        lead_time_days: p.lead_time_days,
        length: p.length,
        low_stock_threshold: p.low_stock_threshold,
        name: p.name,
        reorder_quantity: p.reorder_quantity,
        sale_price: p.sale_price,
        sku: p.sku,
        stock_quantity: p.stock_quantity,
        supplier_id: p.supplier_id,
        tax_rate: p.tax_rate,
        track_inventory: p.track_inventory,
        unit: p.unit,
        weight: p.weight,
        weight_unit: p.weight_unit,
        width: p.width,
    }
}

/// Gross margin on the sale price, rounded, as the web previews it.
pub(crate) fn margin(cost: &str, sale: &str) -> Option<i64> {
    let cost = common::parse_num(cost).ok()??;
    let sale = common::parse_num(sale).ok()??;
    (sale > 0.0).then(|| ((sale - cost) / sale * 100.0).round() as i64)
}

fn unit_label(u: &str) -> String {
    t(&format!("desktopErp.productForm.units.{u}"))
}

struct Inputs {
    name: Entity<InputState>,
    sku: Entity<InputState>,
    barcode: Entity<InputState>,
    image_url: Entity<InputState>,
    description: Entity<TextareaState>,
    cost: Entity<InputState>,
    sale: Entity<InputState>,
    compare_at: Entity<InputState>,
    tax_rate: Entity<InputState>,
    currency: Entity<InputState>,
    stock: Entity<InputState>,
    low_stock: Entity<InputState>,
    reorder: Entity<InputState>,
    weight: Entity<InputState>,
    length: Entity<InputState>,
    width: Entity<InputState>,
    height: Entity<InputState>,
    country: Entity<InputState>,
    hs_code: Entity<InputState>,
    lead_time: Entity<InputState>,
    category: ChoiceSelect,
    supplier: ChoiceSelect,
    brand: ChoiceSelect,
    unit: ChoiceSelect,
}

pub struct ProductForm {
    id: Option<i64>,
    /// Edit mode loads the full product before showing the form.
    product: Loadable<()>,
    inputs: Inputs,
    track_inventory: bool,
    active: bool,
    allow_backorder: bool,
    is_supply: bool,
    attributes: Vec<ProductAttribute>,
    lookups_failed: bool,
    errors: FieldErrors,
    saving: bool,
    _tasks: Vec<Task<()>>,
    _save: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

fn field(label_key: &str, required: bool) -> String {
    let l = t(label_key);
    if required {
        format!("{l} *")
    } else {
        l
    }
}

impl ProductForm {
    fn new(id: Option<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let i = |key: &str, window: &mut Window, cx: &mut Context<Self>| {
            common::input(window, cx, t(key), "")
        };
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(t("erp.products.fields.description"))
                .rows(3)
        });
        let none_choice = |key: &str| vec![Choice::new("", t(key))];
        let default_currency = common::currency(cx);
        let currency = common::input(
            window,
            cx,
            t("erp.products.fields.currency"),
            default_currency,
        );
        let inputs = Inputs {
            name: i("erp.products.fields.name", window, cx),
            sku: i("erp.products.fields.sku", window, cx),
            barcode: i("erp.products.fields.barcode", window, cx),
            image_url: i("desktopErp.productForm.imageUrl", window, cx),
            description,
            cost: i("erp.products.fields.costPrice", window, cx),
            sale: i("erp.products.fields.salePrice", window, cx),
            compare_at: i("erp.products.fields.compareAt", window, cx),
            tax_rate: i("erp.products.fields.taxRate", window, cx),
            currency,
            stock: i("erp.products.fields.stock", window, cx),
            low_stock: i("erp.products.fields.lowStock", window, cx),
            reorder: i("erp.products.fields.reorderPoint", window, cx),
            weight: i("erp.products.fields.weight", window, cx),
            length: i("erp.products.fields.length", window, cx),
            width: i("erp.products.fields.width", window, cx),
            height: i("erp.products.fields.height", window, cx),
            country: i("erp.products.fields.countryOfOrigin", window, cx),
            hs_code: i("erp.products.fields.hsCode", window, cx),
            lead_time: i("erp.products.fields.leadTime", window, cx),
            category: common::select(
                window,
                cx,
                none_choice("erp.products.fields.selectCategory"),
                Some(""),
            ),
            supplier: common::select(
                window,
                cx,
                none_choice("erp.products.fields.selectSupplier"),
                Some(""),
            ),
            brand: common::select(
                window,
                cx,
                none_choice("erp.products.fields.selectBrand"),
                Some(""),
            ),
            unit: common::select(
                window,
                cx,
                UNITS
                    .iter()
                    .map(|u| Choice::new(*u, unit_label(u)))
                    .collect(),
                Some("pcs"),
            ),
        };
        // The margin preview follows the two price fields.
        let subs = [&inputs.cost, &inputs.sale]
            .into_iter()
            .map(|e| {
                cx.subscribe(e, |_, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        cx.notify();
                    }
                })
            })
            .collect();
        let mut form = Self {
            id,
            product: if id.is_some() {
                Loadable::Loading
            } else {
                Loadable::Ready(())
            },
            inputs,
            track_inventory: true,
            active: true,
            allow_backorder: false,
            is_supply: false,
            attributes: vec![],
            lookups_failed: false,
            errors: vec![],
            saving: false,
            _tasks: vec![],
            _save: None,
            _subs: subs,
        };
        form.load_lookups(window, cx);
        form.load_product(window, cx);
        form
    }

    fn load_lookups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        type Lookups = (Vec<(i64, String)>, Vec<(i64, String)>, Vec<(i64, String)>);
        let task = spawn_api_in(
            window,
            cx,
            |c| -> Result<Lookups, ApiError> {
                let cats = common::fetch_all(c, |c, offset| {
                    let r = CategoryServiceClient(c).list_categories(&ListCategoriesQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(offset),
                    })?;
                    Ok((
                        r.categories
                            .into_iter()
                            .map(|x| (x.id.get(), x.name))
                            .collect(),
                        r.has_more,
                    ))
                })?;
                let brands = common::fetch_all(c, |c, offset| {
                    let r = BrandServiceClient(c).list_brands(&ListBrandsQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(offset),
                    })?;
                    Ok((
                        r.brands.into_iter().map(|x| (x.id.get(), x.name)).collect(),
                        r.has_more,
                    ))
                })?;
                let suppliers = common::fetch_all(c, |c, offset| {
                    let page = (offset / LIST_LIMIT) as i32 + 1;
                    let r = SupplierServiceClient(c).list_suppliers(&ListSuppliersQuery {
                        page: Some(page),
                        page_size: Some(LIST_LIMIT as i32),
                    })?;
                    let n = r.suppliers.len() as i64;
                    // Pages are numbered, so step by a full page even when short.
                    let items: Vec<(i64, String)> = r
                        .suppliers
                        .into_iter()
                        .map(|x| (x.id.get(), x.name))
                        .collect();
                    Ok((items, r.has_more && n == LIST_LIMIT))
                })?;
                Ok((cats, brands, suppliers))
            },
            |this, r, window, cx| match r {
                Ok((cats, brands, suppliers)) => {
                    let fill = |s: &ChoiceSelect,
                                key: &str,
                                list: Vec<(i64, String)>,
                                window: &mut Window,
                                cx: &mut App| {
                        let mut items = vec![Choice::new("", t(key))];
                        items.extend(
                            list.into_iter()
                                .map(|(id, n)| Choice::new(id.to_string(), n)),
                        );
                        let keep = common::selected(s, cx).or(Some(String::new()));
                        common::set_choices(s, items, keep, window, cx);
                    };
                    fill(
                        &this.inputs.category,
                        "erp.products.fields.selectCategory",
                        cats,
                        window,
                        cx,
                    );
                    fill(
                        &this.inputs.brand,
                        "erp.products.fields.selectBrand",
                        brands,
                        window,
                        cx,
                    );
                    fill(
                        &this.inputs.supplier,
                        "erp.products.fields.selectSupplier",
                        suppliers,
                        window,
                        cx,
                    );
                }
                Err(e) => {
                    this.lookups_failed = true;
                    notify::api_error(window, &e, cx);
                }
            },
        );
        self._tasks.push(task);
    }

    fn load_product(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.id else { return };
        self.product = Loadable::Loading;
        let task = spawn_api_in(
            window,
            cx,
            move |c| {
                let p = ProductServiceClient(c).get_product_full(id)?.product;
                // Attributes are informational; a failure must not block editing.
                let attrs = ProductServiceClient(c)
                    .list_product_attributes(id)
                    .map(|r| r.attributes)
                    .unwrap_or_default();
                Ok((p, attrs))
            },
            |this, r, window, cx| match r {
                Ok((p, attrs)) => {
                    this.prefill(&p, window, cx);
                    this.attributes = attrs;
                    this.product = Loadable::Ready(());
                }
                Err(e) => this.product = Loadable::Failed(e),
            },
        );
        self._tasks.push(task);
    }

    fn prefill(&mut self, p: &FullProduct, window: &mut Window, cx: &mut Context<Self>) {
        let n = |v: f64| common::num_text(v);
        let i = &self.inputs;
        let pairs: [(&Entity<InputState>, String); 19] = [
            (&i.name, p.name.clone()),
            (&i.sku, p.sku.clone()),
            (&i.barcode, p.barcode.clone()),
            (&i.image_url, p.image_url.clone()),
            (&i.cost, n(p.cost_price)),
            (&i.sale, n(p.sale_price)),
            (&i.compare_at, n(p.compare_at_price)),
            (&i.tax_rate, n(p.tax_rate)),
            (
                &i.currency,
                if p.currency.is_empty() {
                    "USD".into()
                } else {
                    p.currency.clone()
                },
            ),
            (&i.stock, n(p.stock_quantity)),
            (&i.low_stock, n(p.low_stock_threshold)),
            (&i.reorder, n(p.reorder_quantity)),
            (&i.weight, n(p.weight)),
            (&i.length, n(p.length)),
            (&i.width, n(p.width)),
            (&i.height, n(p.height)),
            (&i.country, p.country_of_origin.clone()),
            (&i.hs_code, p.hs_code.clone()),
            (&i.lead_time, n(p.lead_time_days as f64)),
        ];
        for (e, v) in pairs {
            common::set_value(e, v, window, cx);
        }
        let desc = p.description.clone();
        i.description
            .update(cx, |s, cx| s.set_value(desc, window, cx));
        let id_text = |v: Int64| {
            if v.get() == 0 {
                String::new()
            } else {
                v.to_string()
            }
        };
        common::set_selected(&i.category, &id_text(p.category_id), window, cx);
        common::set_selected(&i.supplier, &id_text(p.supplier_id), window, cx);
        common::set_selected(&i.brand, &id_text(p.brand_id), window, cx);
        common::set_selected(
            &i.unit,
            if p.unit.is_empty() { "pcs" } else { &p.unit },
            window,
            cx,
        );
        self.track_inventory = p.track_inventory;
        self.active = p.is_active;
        self.allow_backorder = p.allow_backorder;
        self.is_supply = p.is_supply;
    }

    fn raw(&self, cx: &App) -> RawProduct {
        let i = &self.inputs;
        let v = |e: &Entity<InputState>| common::value(e, cx);
        let id = |s: &ChoiceSelect| common::selected(s, cx).and_then(|v| v.parse().ok());
        RawProduct {
            name: v(&i.name),
            sku: v(&i.sku),
            category_id: id(&i.category),
            supplier_id: id(&i.supplier),
            brand_id: id(&i.brand),
            barcode: v(&i.barcode),
            image_url: v(&i.image_url),
            description: i.description.read(cx).value().to_string(),
            unit: common::selected(&i.unit, cx).unwrap_or_default(),
            cost: v(&i.cost),
            sale: v(&i.sale),
            compare_at: v(&i.compare_at),
            tax_rate: v(&i.tax_rate),
            currency: v(&i.currency),
            stock: v(&i.stock),
            low_stock: v(&i.low_stock),
            reorder: v(&i.reorder),
            track_inventory: self.track_inventory,
            active: self.active,
            weight: v(&i.weight),
            length: v(&i.length),
            width: v(&i.width),
            height: v(&i.height),
            country: v(&i.country),
            hs_code: v(&i.hs_code),
            lead_time: v(&i.lead_time),
            allow_backorder: self.allow_backorder,
            is_supply: self.is_supply,
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let payload = match validate(&self.raw(cx)) {
            Ok(p) => p,
            Err(errors) => {
                if let Some((_, msg)) = errors.first() {
                    notify::error(window, msg.clone(), cx);
                }
                self.errors = errors;
                cx.notify();
                return;
            }
        };
        self.errors.clear();
        self.saving = true;
        let name = payload.name.clone();
        let id = self.id;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| match id {
                Some(id) => ProductServiceClient(c)
                    .update_product(id, &to_update(payload))
                    .map(|_| id),
                None => ProductServiceClient(c)
                    .create_product(&payload)
                    .map(|r| r.product_id.get()),
            },
            move |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(pid) => {
                        let msg = if id.is_some() {
                            t("erp.productUpdated")
                        } else {
                            t_args("erp.products.toast.created", &[("name", &name)])
                        };
                        notify::success(window, msg, cx);
                        router::replace(format!("/erp/products/{pid}"), cx);
                    }
                    Err(e) => {
                        let fallback = t(if id.is_some() {
                            "erp.products.updateFailed"
                        } else {
                            "erp.products.toast.createFailed"
                        });
                        let msg = match &e {
                            ApiError::Http {
                                message: Some(m), ..
                            } => m.clone(),
                            ApiError::Network(_)
                            | ApiError::SessionEnded
                            | ApiError::Forbidden(_) => error_message(&e),
                            _ => fallback,
                        };
                        notify::error(window, msg, cx);
                    }
                }
            },
        ));
    }

    fn error_for(&self, key: &str) -> Option<SharedString> {
        self.errors
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, m)| m.clone().into())
    }

    fn text(
        &self,
        key: &'static str,
        label: String,
        e: &Entity<InputState>,
        cx: &App,
    ) -> AnyElement {
        widgets::field(label, Input::new(e), self.error_for(key), cx).into_any_element()
    }

    fn section(title_key: &str, rows: Vec<AnyElement>, cx: &App) -> Div {
        widgets::card(cx)
            .gap_4()
            .child(widgets::section_title(t(title_key), cx))
            .children(rows)
    }

    fn render_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let i = &self.inputs;
        let c: &App = cx;
        let select = |label: String, s: &ChoiceSelect| {
            widgets::field(
                label.clone(),
                Select::new(s).accessibility_label(label),
                None,
                c,
            )
            .into_any_element()
        };
        let basics = Self::section(
            "erp.products.sections.basics",
            vec![
                common::form_row(
                    vec![
                        self.text("name", field("erp.products.fields.name", true), &i.name, c),
                        self.text("sku", field("erp.products.fields.sku", true), &i.sku, c),
                    ],
                    c,
                )
                .into_any_element(),
                common::form_row(
                    vec![
                        self.text(
                            "barcode",
                            field("erp.products.fields.barcode", false),
                            &i.barcode,
                            c,
                        ),
                        self.text(
                            "image_url",
                            t("desktopErp.productForm.imageUrl"),
                            &i.image_url,
                            c,
                        ),
                    ],
                    c,
                )
                .into_any_element(),
                widgets::field(
                    t("erp.products.fields.description"),
                    Textarea::new(&i.description),
                    None,
                    c,
                )
                .into_any_element(),
            ],
            c,
        );
        let organization = Self::section(
            "erp.products.sections.organization",
            vec![common::form_row(
                vec![
                    select(t("erp.products.fields.category"), &i.category),
                    select(t("erp.products.fields.supplier"), &i.supplier),
                    select(t("erp.products.fields.brand"), &i.brand),
                ],
                c,
            )
            .into_any_element()],
            c,
        )
        .when(self.lookups_failed, |s| {
            s.child(widgets::inline_error(
                t("desktopErp.productForm.lookupsFailed"),
                c,
            ))
        });
        let margin = margin(&common::value(&i.cost, c), &common::value(&i.sale, c));
        let pricing = Self::section(
            "erp.products.sections.pricing",
            vec![
                common::form_row(
                    vec![
                        self.text(
                            "cost",
                            field("erp.products.fields.costPrice", false),
                            &i.cost,
                            c,
                        ),
                        self.text(
                            "sale",
                            field("erp.products.fields.salePrice", false),
                            &i.sale,
                            c,
                        ),
                    ],
                    c,
                )
                .into_any_element(),
                common::form_row(
                    vec![
                        self.text(
                            "compare_at",
                            field("erp.products.fields.compareAt", false),
                            &i.compare_at,
                            c,
                        ),
                        self.text(
                            "tax_rate",
                            field("erp.products.fields.taxRate", false),
                            &i.tax_rate,
                            c,
                        ),
                        self.text(
                            "currency",
                            field("erp.products.fields.currency", false),
                            &i.currency,
                            c,
                        ),
                    ],
                    c,
                )
                .into_any_element(),
            ],
            c,
        )
        .when_some(margin, |s, m| {
            s.child(widgets::muted(
                format!(
                    "{}: {}",
                    t("erp.products.fields.margin"),
                    format::percent(m as f64, 0)
                ),
                c,
            ))
        });
        let inventory = Self::section(
            "erp.products.sections.inventory",
            vec![
                common::form_row(
                    vec![
                        self.text(
                            "stock",
                            field("erp.products.fields.stock", false),
                            &i.stock,
                            c,
                        ),
                        select(t("erp.products.fields.unit"), &i.unit),
                    ],
                    c,
                )
                .into_any_element(),
                common::form_row(
                    vec![
                        self.text(
                            "low_stock",
                            field("erp.products.fields.lowStock", false),
                            &i.low_stock,
                            c,
                        ),
                        self.text(
                            "reorder",
                            field("erp.products.fields.reorderPoint", false),
                            &i.reorder,
                            c,
                        ),
                    ],
                    c,
                )
                .into_any_element(),
                h_flex()
                    .flex_row_dir(c)
                    .gap_6()
                    .child(
                        Checkbox::new("track-inventory")
                            .label(t("erp.products.fields.trackInventory"))
                            .checked(self.track_inventory)
                            .on_click(cx.listener(|v, on: &bool, _, cx| {
                                v.track_inventory = *on;
                                cx.notify();
                            })),
                    )
                    .child(
                        Checkbox::new("active")
                            .label(t("erp.products.fields.statusActive"))
                            .checked(self.active)
                            .on_click(cx.listener(|v, on: &bool, _, cx| {
                                v.active = *on;
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
                // A supply is bought for the business, not sold: it stays off
                // the POS menu and the Register lists it first for purchases.
                v_flex()
                    .gap_1()
                    .child(
                        Checkbox::new("is-supply")
                            .label(t("erp.products.fields.isSupply"))
                            .checked(self.is_supply)
                            .on_click(cx.listener(|v, on: &bool, _, cx| {
                                v.is_supply = *on;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .text_start(cx)
                            .child(t("erp.products.fields.isSupplyHint")),
                    )
                    .into_any_element(),
            ],
            cx,
        );
        let c: &App = cx;
        let logistics = Self::section(
            "erp.products.sections.logistics",
            vec![
                common::form_row(
                    vec![
                        self.text(
                            "weight",
                            field("erp.products.fields.weight", false),
                            &i.weight,
                            c,
                        ),
                        self.text(
                            "length",
                            field("erp.products.fields.length", false),
                            &i.length,
                            c,
                        ),
                        self.text(
                            "width",
                            field("erp.products.fields.width", false),
                            &i.width,
                            c,
                        ),
                        self.text(
                            "height",
                            field("erp.products.fields.height", false),
                            &i.height,
                            c,
                        ),
                    ],
                    c,
                )
                .into_any_element(),
                common::form_row(
                    vec![
                        self.text(
                            "country",
                            field("erp.products.fields.countryOfOrigin", false),
                            &i.country,
                            c,
                        ),
                        self.text(
                            "hs_code",
                            field("erp.products.fields.hsCode", false),
                            &i.hs_code,
                            c,
                        ),
                        self.text(
                            "lead_time",
                            field("erp.products.fields.leadTime", false),
                            &i.lead_time,
                            c,
                        ),
                    ],
                    c,
                )
                .into_any_element(),
                Checkbox::new("allow-backorder")
                    .label(t("erp.products.fields.allowBackorder"))
                    .checked(self.allow_backorder)
                    .on_click(cx.listener(|v, on: &bool, _, cx| {
                        v.allow_backorder = *on;
                        cx.notify();
                    }))
                    .into_any_element(),
            ],
            cx,
        );
        let c: &App = cx;
        let attributes = (!self.attributes.is_empty()).then(|| {
            Self::section(
                "erp.products.sections.attributes",
                self.attributes
                    .iter()
                    .map(|a| {
                        widgets::key_value(a.name.clone(), a.value.clone(), c).into_any_element()
                    })
                    .chain(std::iter::once(
                        widgets::muted(t("desktopErp.productForm.attributesReadOnly"), c)
                            .into_any_element(),
                    ))
                    .collect(),
                c,
            )
        });
        let submit_label = if self.id.is_some() {
            t("erpCommon.save")
        } else {
            t("erp.products.create")
        };
        let id = self.id;
        widgets::readable(860., c)
            .child(basics)
            .child(organization)
            .child(pricing)
            .child(inventory)
            .child(logistics)
            .children(attributes)
            .child(common::form_actions(
                self.saving,
                if self.saving {
                    t("erp.products.creating")
                } else {
                    submit_label
                },
                move |_, _, cx| match id {
                    Some(id) => navigate(format!("/erp/products/{id}"), cx),
                    None => navigate("/erp/products", cx),
                },
                cx.listener(|v, _, window, cx| v.submit(window, cx)),
                cx,
            ))
            .into_any_element()
    }
}

impl Render for ProductForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = window;
        let title = if self.id.is_some() {
            t("desktopErp.productForm.editTitle")
        } else {
            t("erp.products.new")
        };
        let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
        let back = Button::new("back")
            .ghost()
            .small()
            .icon(if rtl {
                IconName::ArrowRight
            } else {
                IconName::ArrowLeft
            })
            .label(t("erpCommon.back"))
            .on_click(|_, _, cx| router::back(cx))
            .into_any_element();
        let ready = self.product.ready().map(|_| self.render_form(cx));
        let body = common::show(
            &self.product,
            ready,
            cx.listener(|v, _, window, cx| v.load_product(window, cx)),
            cx,
        );
        widgets::page(
            "erp-product-form",
            widgets::page_header(title, None, vec![back], cx),
            body,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{margin, to_update, validate, RawProduct};

    fn raw() -> RawProduct {
        RawProduct {
            name: " Tea ".into(),
            sku: "T-1".into(),
            active: true,
            ..Default::default()
        }
    }

    #[test]
    fn requires_name_and_sku() {
        let errs = validate(&RawProduct::default()).unwrap_err();
        let fields: Vec<_> = errs.iter().map(|(f, _)| *f).collect();
        assert_eq!(fields, vec!["name", "sku"]);
    }

    #[test]
    fn rejects_negative_prices_and_text_in_numbers() {
        let mut r = raw();
        r.cost = "-1".into();
        r.sale = "-2".into();
        r.weight = "heavy".into();
        let fields: Vec<_> = validate(&r).unwrap_err().iter().map(|(f, _)| *f).collect();
        assert!(fields.contains(&"cost") && fields.contains(&"sale") && fields.contains(&"weight"));
    }

    #[test]
    fn maps_blanks_to_web_defaults() {
        let mut r = raw();
        r.currency = "usdx".into();
        r.country = "lbn".into();
        r.lead_time = "4.6".into();
        let p = validate(&r).unwrap();
        assert_eq!(p.name, "Tea");
        assert_eq!(p.unit, "pcs");
        assert_eq!(p.currency, "USD");
        assert_eq!(p.country_of_origin, "LB");
        assert_eq!(p.lead_time_days, 5);
        assert_eq!(p.category_id.map(|c| c.0), Some(0));
        assert_eq!(
            (p.weight_unit.as_str(), p.dimension_unit.as_str()),
            ("kg", "cm")
        );
        let u = to_update(p);
        assert_eq!(u.sku, "T-1");
        assert!(u.is_active);
    }

    #[test]
    fn sends_the_supply_flag_both_ways() {
        let mut r = raw();
        r.is_supply = true;
        let p = validate(&r).unwrap();
        assert_eq!(p.is_supply, Some(true));
        assert_eq!(to_update(p).is_supply, Some(true));
        // Unticked is sent as false, so an edit can clear it.
        let p = validate(&raw()).unwrap();
        assert_eq!(to_update(p).is_supply, Some(false));
    }

    #[test]
    fn margin_needs_a_positive_sale_price() {
        assert_eq!(margin("6", "10"), Some(40));
        assert_eq!(margin("6", "0"), None);
        assert_eq!(margin("", "10"), None);
    }
}
