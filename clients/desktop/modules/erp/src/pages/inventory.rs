//! `/erp/inventory`: searchable, paged stock table (web `Inventory.tsx`).
//! Also holds the light grid table the stock report screens share.

use crate::common::{self, StockStatus};
use contracts::erp::product::v1::{
    ListProductsQuery, ListProductsResponse, Product, ProductServiceClient,
};
use gpui_kit::component::{
    button::Button,
    input::{Input, InputState},
    Icon,
};
use rtylr_ui::prelude::*;
use std::rc::Rc;

const PAGE_SIZE: usize = 50;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| InventoryPage::new(window, cx)).into()
}

// ------------------------------------------------------------ grid table

pub(crate) struct Col {
    label: String,
    weight: f32,
    end: bool,
}

pub(crate) fn col(label: impl Into<String>, weight: f32) -> Col {
    Col {
        label: label.into(),
        weight,
        end: false,
    }
}

pub(crate) fn col_end(label: impl Into<String>, weight: f32) -> Col {
    Col {
        label: label.into(),
        weight,
        end: true,
    }
}

type RowClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(crate) struct Row {
    cells: Vec<AnyElement>,
    on_click: Option<RowClick>,
}

pub(crate) fn row(cells: Vec<AnyElement>) -> Row {
    Row {
        cells,
        on_click: None,
    }
}

impl Row {
    pub(crate) fn link(mut self, path: String) -> Self {
        self.on_click = Some(Rc::new(move |_, _, cx| navigate(path.clone(), cx)));
        self
    }
}

/// A bordered table of weighted columns that lays out right-to-left in RTL;
/// for report lists that need no sorting or selection.
pub(crate) fn grid_table(id: &'static str, cols: &[Col], rows: Vec<Row>, cx: &App) -> Div {
    let total: f32 = cols.iter().map(|c| c.weight).sum::<f32>().max(0.001);
    let cell = |c: &Col, child: AnyElement| {
        let d = div()
            .w(relative(c.weight / total))
            .min_w_0()
            .px_2()
            .overflow_hidden();
        if c.end {
            d.flex().justify_end().text_end(cx).child(child)
        } else {
            d.text_start(cx).child(child)
        }
    };
    let header = h_flex()
        .flex_row_dir(cx)
        .w_full()
        .px_2()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .children(cols.iter().map(|c| {
            cell(
                c,
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child(c.label.to_uppercase())
                    .into_any_element(),
            )
        }));
    let body = rows.into_iter().enumerate().map(|(ix, r)| {
        let line = h_flex()
            .id((id, ix))
            .flex_row_dir(cx)
            .w_full()
            .items_center()
            .px_2()
            .py_2()
            .when(ix > 0, |d| d.border_t_1().border_color(cx.theme().border))
            .children(cols.iter().zip(r.cells).map(|(c, child)| cell(c, child)));
        match r.on_click {
            Some(f) => line
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().accent))
                .on_click(move |e, w, cx| f(e, w, cx)),
            None => line,
        }
    });
    v_flex()
        .w_full()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .overflow_hidden()
        .child(header)
        .children(body)
}

pub(crate) fn text(s: impl Into<SharedString>) -> AnyElement {
    div()
        .text_sm()
        .truncate()
        .child(s.into())
        .into_any_element()
}

pub(crate) fn mono(s: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .text_xs()
        .font_family("monospace")
        .text_color(cx.theme().muted_foreground)
        .truncate()
        .child(s.into())
        .into_any_element()
}

/// Name over a muted second line (SKU, unit).
pub(crate) fn two_line(
    top: impl Into<SharedString>,
    bottom: Option<SharedString>,
    cx: &App,
) -> AnyElement {
    v_flex()
        .min_w_0()
        .child(div().text_sm().font_medium().truncate().child(top.into()))
        .when_some(bottom.filter(|b| !b.is_empty()), |d, b| {
            d.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(b),
            )
        })
        .into_any_element()
}

// ------------------------------------------------------------- the page

pub struct InventoryPage {
    search: Entity<InputState>,
    page: usize,
    products: Loadable<ListProductsResponse>,
    _search: Option<Task<()>>,
    _load: Option<Task<()>>,
    _currency: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl InventoryPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = common::input(window, cx, t("erp.products.searchPlaceholder"), "");
        let sub = common::debounced(
            &search,
            cx,
            |v| &mut v._search,
            |v, cx| {
                v.page = 1;
                v.load(cx);
            },
        );
        let mut page = Self {
            search,
            page: 1,
            products: Loadable::Loading,
            _search: None,
            _load: None,
            _currency: common::ensure_currency(cx),
            _subs: vec![sub],
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.products = Loadable::Loading;
        let query = ListProductsQuery {
            search: Some(common::value(&self.search, cx)),
            category_id: Some(Int64(0)),
            limit: Some(PAGE_SIZE as i64),
            offset: Some(((self.page - 1) * PAGE_SIZE) as i64),
        };
        self._load = Some(spawn_api(
            cx,
            move |c| ProductServiceClient(c).list_products(&query),
            |this, r, _| this.products = r.into(),
        ));
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        common::set_value(&self.search, "", window, cx);
        self.page = 1;
        self.load(cx);
    }

    fn render_table(&self, products: &[Product], cx: &mut Context<Self>) -> AnyElement {
        if products.is_empty() {
            return widgets::card(cx)
                .child(widgets::empty_state(
                    IconName::SearchX,
                    t("erp.inventory.empty"),
                    None,
                    Some(
                        Button::new("clear-search")
                            .outline()
                            .small()
                            .label(t("erp.inventory.clearSearch"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.clear_search(window, cx)),
                            )
                            .into_any_element(),
                    ),
                    cx,
                ))
                .into_any_element();
        }
        let cols = [
            col(t("erpCommon.product"), 2.2),
            col(t("erp.products.fields.sku"), 1.0),
            col_end(t("erpCommon.stock"), 0.7),
            col_end(t("erp.products.fields.lowStock"), 0.8),
            col_end(t("erp.products.costPrice"), 0.9),
            col_end(t("erp.products.salePrice"), 0.9),
            col(t("erpCommon.status"), 0.9),
        ];
        let rows = products
            .iter()
            .map(|p| {
                let status = StockStatus::of(p.stock_quantity, p.low_stock_threshold);
                let stock_color = match status {
                    StockStatus::OutOfStock => cx.theme().danger,
                    StockStatus::LowStock if p.stock_quantity < p.low_stock_threshold => {
                        cx.theme().warning
                    }
                    _ => cx.theme().foreground,
                };
                let unit = (!p.unit.is_empty()).then(|| {
                    SharedString::from(t_args("desktopErp.inventory.unit", &[("unit", &p.unit)]))
                });
                row(vec![
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_3()
                        .items_center()
                        .min_w_0()
                        .child(
                            div()
                                .size_9()
                                .flex_none()
                                .rounded_lg()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(cx.theme().muted)
                                .child(
                                    Icon::new(IconName::Package)
                                        .text_color(cx.theme().muted_foreground),
                                ),
                        )
                        .child(two_line(p.name.clone(), unit, cx))
                        .into_any_element(),
                    mono(p.sku.clone(), cx),
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(stock_color)
                        .child(common::qty(p.stock_quantity))
                        .into_any_element(),
                    text(common::qty(p.low_stock_threshold)),
                    text(common::money(p.cost_price, cx)),
                    text(common::money(p.sale_price, cx)),
                    common::stock_tag(p.stock_quantity, p.low_stock_threshold),
                ])
                .link(format!("/erp/products/{}", p.id))
            })
            .collect();
        grid_table("inventory-row", &cols, rows, cx).into_any_element()
    }
}

impl Render for InventoryPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = vec![];
        if can(cx, "erp:products:create") {
            actions.push(
                common::primary_button(
                    "inventory-add",
                    t("erp.inventory.addProduct"),
                    IconName::Plus,
                )
                .on_click(|_, _, cx| navigate("/erp/products/new", cx))
                .into_any_element(),
            );
        }
        let ready = self
            .products
            .ready()
            .map(|r| r.products.clone())
            .map(|p| self.render_table(&p, cx));
        let body = common::show(
            &self.products,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        let pager = self.products.ready().map(|r| {
            common::pager(
                self.page,
                r.has_more,
                r.products.len(),
                PAGE_SIZE,
                Some(r.total),
                {
                    let view = cx.entity().downgrade();
                    move |page, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.page = page;
                            this.load(cx);
                        });
                    }
                },
                cx,
            )
        });
        widgets::page(
            "erp-inventory",
            widgets::page_header(t("erp.inventory.title"), None, actions, cx),
            v_flex()
                .gap_4()
                .child(common::sized(
                    360.,
                    Input::new(&self.search)
                        .cleanable(true)
                        .prefix(Icon::new(IconName::Search).small()),
                ))
                .child(body)
                .children(pager),
        )
    }
}
