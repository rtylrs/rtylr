//! `/erp/products`: the catalog list with search, category and stock-status
//! filters, name sort, pagination, CSV export and bulk delete (web
//! `Products.tsx` + `useProducts.ts`).

use crate::common::{self, Choice, ChoiceSelect, StockStatus, LIST_LIMIT};
use contracts::erp::category::v1::{CategoryServiceClient, ListCategoriesQuery};
use contracts::erp::product::v1::{ListProductsQuery, Product, ProductServiceClient};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputState},
    select::{Select, SelectEvent},
    table::{TableEvent, TableState},
};
use rtylr_api::Client;
use rtylr_ui::prelude::*;
use std::collections::BTreeSet;

const PAGE_SIZE: usize = 50;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| ProductsPage::new(window, cx)).into()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Filters {
    pub search: String,
    pub category_id: Option<i64>,
    pub status: Option<StockStatus>,
    /// `Some(true)` ascending by name, `Some(false)` descending.
    pub sort_asc: Option<bool>,
}

impl Filters {
    /// Status and sort run on the client over the whole catalog, as the web does.
    fn needs_client_filtering(&self) -> bool {
        self.status.is_some() || self.sort_asc.is_some()
    }

    fn query(&self, limit: i64, offset: i64) -> ListProductsQuery {
        ListProductsQuery {
            search: Some(self.search.trim().to_string()).filter(|s| !s.is_empty()),
            category_id: self.category_id.map(Int64),
            limit: Some(limit),
            offset: Some(offset),
        }
    }
}

/// The web's `filterAndSortProducts`.
pub(crate) fn filter_and_sort(mut products: Vec<Product>, f: &Filters) -> Vec<Product> {
    if let Some(status) = f.status {
        products.retain(|p| StockStatus::of(p.stock_quantity, p.low_stock_threshold) == status);
    }
    if let Some(asc) = f.sort_asc {
        products.sort_by(|a, b| {
            let o = a.name.to_lowercase().cmp(&b.name.to_lowercase());
            if asc {
                o
            } else {
                o.reverse()
            }
        });
    }
    products
}

#[derive(Clone, Default)]
struct ProductPage {
    products: Vec<Product>,
    total: i64,
    has_more: bool,
}

fn fetch_all_products(c: &Client, f: &Filters) -> Result<Vec<Product>, ApiError> {
    let all = common::fetch_all(c, |c, offset| {
        let r = ProductServiceClient(c).list_products(&f.query(LIST_LIMIT, offset))?;
        Ok((r.products, r.has_more))
    })?;
    Ok(filter_and_sort(all, f))
}

fn fetch_page(c: &Client, f: &Filters, page: usize) -> Result<ProductPage, ApiError> {
    let offset = (page.max(1) - 1) * PAGE_SIZE;
    if f.needs_client_filtering() {
        let all = fetch_all_products(c, f)?;
        let products: Vec<Product> = all.iter().skip(offset).take(PAGE_SIZE).cloned().collect();
        let has_more = offset + products.len() < all.len();
        return Ok(ProductPage {
            total: all.len() as i64,
            has_more,
            products,
        });
    }
    let r = ProductServiceClient(c).list_products(&f.query(PAGE_SIZE as i64, offset as i64))?;
    Ok(ProductPage {
        total: r.total,
        has_more: r.has_more,
        products: r.products,
    })
}

fn csv_cell(v: &str) -> String {
    format!("\"{}\"", v.replace('"', "\"\""))
}

/// Same columns as the web's export.
pub(crate) fn products_csv(products: &[Product], categories: &[(i64, String)]) -> String {
    let mut out = String::from("id,name,sku,category,brand,stock,costPrice,salePrice,status\n");
    for p in products {
        let status = match StockStatus::of(p.stock_quantity, p.low_stock_threshold) {
            StockStatus::InStock => "In Stock",
            StockStatus::LowStock => "Low Stock",
            StockStatus::OutOfStock => "Out of Stock",
        };
        let cells = [
            p.id.to_string(),
            p.name.clone(),
            p.sku.clone(),
            common::name_of(categories, p.category_id.get())
                .unwrap_or("-")
                .to_string(),
            String::new(),
            p.stock_quantity.to_string(),
            p.cost_price.to_string(),
            p.sale_price.to_string(),
            status.to_string(),
        ];
        out.push_str(
            &cells
                .iter()
                .map(|c| csv_cell(c))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

type ProductTable = Entity<TableState<RecordTable<Product>>>;

pub struct ProductsPage {
    search: Entity<InputState>,
    category: ChoiceSelect,
    status: ChoiceSelect,
    filters: Filters,
    page: usize,
    data: Loadable<ProductPage>,
    categories: Vec<(i64, String)>,
    selected: BTreeSet<i64>,
    table: ProductTable,
    busy: bool,
    search_task: Option<Task<()>>,
    _load: Option<Task<()>>,
    _categories: Option<Task<()>>,
    _currency: Option<Task<()>>,
    _action: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

fn status_choices() -> Vec<Choice> {
    let mut v = vec![Choice::new("", t("erp.products.allStatuses"))];
    v.extend(
        StockStatus::ALL
            .iter()
            .map(|s| Choice::new(s.key(), s.label())),
    );
    v
}

fn category_choices(categories: &[(i64, String)]) -> Vec<Choice> {
    let mut v = vec![Choice::new("", t("erp.products.allCategories"))];
    v.extend(
        categories
            .iter()
            .map(|(id, n)| Choice::new(id.to_string(), n.clone())),
    );
    v
}

impl ProductsPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = common::input(window, cx, t("erp.products.searchPlaceholder"), "");
        let category = common::select(window, cx, category_choices(&[]), Some(""));
        let status = common::select(window, cx, status_choices(), Some(""));
        let table = Self::make_table(window, cx);
        let mut subs = vec![common::debounced(
            &search,
            cx,
            |v| &mut v.search_task,
            |v, cx| {
                v.filters.search = common::value(&v.search, cx);
                v.reset_and_load(cx);
            },
        )];
        subs.push(
            cx.subscribe(&category, |this, s, _: &SelectEvent<Vec<Choice>>, cx| {
                this.filters.category_id = common::selected(&s, cx).and_then(|v| v.parse().ok());
                this.reset_and_load(cx);
            }),
        );
        subs.push(
            cx.subscribe(&status, |this, s, _: &SelectEvent<Vec<Choice>>, cx| {
                let key = common::selected(&s, cx);
                this.filters.status = StockStatus::ALL
                    .into_iter()
                    .find(|st| Some(st.key()) == key.as_deref());
                this.reset_and_load(cx);
            }),
        );
        subs.push(
            cx.subscribe_in(&table, window, |this, table, e: &TableEvent, _, cx| {
                if let TableEvent::SelectRow(ix) | TableEvent::DoubleClickedRow(ix) = e {
                    if let Some(p) = table.read(cx).delegate().row(*ix) {
                        let path = format!("/erp/products/{}", p.id);
                        navigate(path, cx);
                    }
                }
                let _ = this;
            }),
        );
        let mut page = Self {
            search,
            category,
            status,
            filters: Filters::default(),
            page: 1,
            data: Loadable::Loading,
            categories: vec![],
            selected: BTreeSet::new(),
            table,
            busy: false,
            search_task: None,
            _load: None,
            _categories: None,
            _currency: common::ensure_currency(cx),
            _action: None,
            _subs: subs,
        };
        page.load(cx);
        page.load_categories(window, cx);
        page
    }

    fn make_table(window: &mut Window, cx: &mut Context<Self>) -> ProductTable {
        let page = cx.entity().downgrade();
        let page_for_cat = page.clone();
        let columns = vec![
            ColumnDef::new("select", "", |_: &Product| SharedString::default())
                .width(48.)
                .view(move |p, _, cx| {
                    let id = p.id.get();
                    let checked = page
                        .upgrade()
                        .is_some_and(|v| v.read(cx).selected.contains(&id));
                    let page = page.clone();
                    Checkbox::new(SharedString::from(format!("sel-{id}")))
                        .checked(checked)
                        .accessibility_label(p.name.clone())
                        .on_click(move |on, _, cx| {
                            cx.stop_propagation();
                            let on = *on;
                            let _ = page.update(cx, |v, cx| {
                                if on {
                                    v.selected.insert(id);
                                } else {
                                    v.selected.remove(&id);
                                }
                                cx.notify();
                            });
                        })
                        .into_any_element()
                }),
            ColumnDef::new("name", t("erpCommon.name"), |p: &Product| {
                p.name.clone().into()
            })
            .width(260.),
            ColumnDef::new("sku", t("erp.products.variants.sku"), |p: &Product| {
                p.sku.clone().into()
            })
            .width(140.),
            ColumnDef::new("category", t("erp.products.category"), |_: &Product| {
                SharedString::default()
            })
            .width(170.)
            .view(move |p, _, cx| {
                let name = page_for_cat
                    .upgrade()
                    .and_then(|v| {
                        common::name_of(&v.read(cx).categories, p.category_id.get())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| "-".into());
                div().truncate().child(name).into_any_element()
            }),
            ColumnDef::new("stock", t("erpCommon.stock"), |p: &Product| {
                common::qty(p.stock_quantity).into()
            })
            .width(100.)
            .end(),
            ColumnDef::new("price", t("erpCommon.price"), |_: &Product| {
                SharedString::default()
            })
            .width(140.)
            .end()
            .view(|p, _, cx| {
                div()
                    .w_full()
                    .text_end(cx)
                    .child(common::money(p.sale_price, cx))
                    .into_any_element()
            }),
            ColumnDef::new("status", t("erpCommon.status"), |p: &Product| {
                StockStatus::of(p.stock_quantity, p.low_stock_threshold)
                    .label()
                    .into()
            })
            .width(140.)
            .view(|p, _, _| common::stock_tag(p.stock_quantity, p.low_stock_threshold)),
        ];
        record_table(columns, vec![], t("erp.products.empty.title"), window, cx)
    }

    fn reset_and_load(&mut self, cx: &mut Context<Self>) {
        self.page = 1;
        self.selected.clear();
        self.load(cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        let f = self.filters.clone();
        let page = self.page;
        self._load = Some(spawn_api(
            cx,
            move |c| fetch_page(c, &f, page),
            |this, r, cx| {
                if let Ok(p) = &r {
                    set_rows(&this.table, p.products.clone(), cx);
                }
                this.data = r.into();
            },
        ));
    }

    fn load_categories(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._categories = Some(spawn_api_in(
            window,
            cx,
            |c| {
                common::fetch_all(c, |c, offset| {
                    let r = CategoryServiceClient(c).list_categories(&ListCategoriesQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(offset),
                    })?;
                    Ok((r.categories, r.has_more))
                })
            },
            |this, r, window, cx| match r {
                Ok(cats) => {
                    this.categories = cats.into_iter().map(|c| (c.id.get(), c.name)).collect();
                    let keep = common::selected(&this.category, cx).or(Some(String::new()));
                    common::set_choices(
                        &this.category,
                        category_choices(&this.categories),
                        keep,
                        window,
                        cx,
                    );
                    this.table.update(cx, |_, cx| cx.notify());
                }
                // The filter stays usable with "All categories"; names show as "-".
                Err(e) => log::warn!("erp categories: {e:?}"),
            },
        ));
    }

    fn toggle_sort(&mut self, cx: &mut Context<Self>) {
        self.filters.sort_asc = Some(self.filters.sort_asc != Some(true));
        self.reset_and_load(cx);
    }

    fn change_page(&mut self, page: usize, cx: &mut Context<Self>) {
        self.page = page;
        self.selected.clear();
        self.load(cx);
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let f = self.filters.clone();
        let categories = self.categories.clone();
        let client = client(cx);
        let dir = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        let rx = cx.prompt_for_new_path(&dir, Some("products.csv"));
        self.busy = true;
        self._action = Some(cx.spawn_in(window, async move |this, cx| {
            let path = match rx.await {
                Ok(Ok(Some(path))) => path,
                other => {
                    let failed = !matches!(other, Ok(Ok(None)));
                    let _ = this.update_in(cx, |v, window, cx| {
                        v.busy = false;
                        if failed {
                            notify::error(window, t("desktopErp.products.exportFailed"), cx);
                        }
                        cx.notify();
                    });
                    return;
                }
            };
            let result = cx
                .background_spawn(async move {
                    let products =
                        fetch_all_products(&client, &f).map_err(|e| error_message(&e))?;
                    std::fs::write(&path, products_csv(&products, &categories))
                        .map_err(|e| e.to_string())?;
                    Ok::<usize, String>(products.len())
                })
                .await;
            let _ = this.update_in(cx, |v, window, cx| {
                v.busy = false;
                match result {
                    Ok(n) => notify::success(
                        window,
                        t_count(
                            "desktopErp.products.exported",
                            n as i64,
                            &[("count", &n.to_string())],
                        ),
                        cx,
                    ),
                    Err(e) => notify::error(
                        window,
                        format!("{} {e}", t("desktopErp.products.exportFailed")),
                        cx,
                    ),
                }
                cx.notify();
            });
        }));
    }

    fn confirm_bulk_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.selected.len() as i64;
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            t_count(
                "desktopErp.products.bulkDeleteTitle",
                n,
                &[("count", &n.to_string())],
            ),
            t("desktopErp.products.bulkDeleteBody"),
            true,
            move |window, cx| {
                let _ = view.update(cx, |v, cx| v.bulk_delete(window, cx));
            },
        );
    }

    fn bulk_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self.selected.iter().copied().collect();
        self.busy = true;
        self._action = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                let mut failed = Vec::new();
                for id in ids {
                    if let Err(e) = ProductServiceClient(c).delete_product(id) {
                        failed.push((id, e));
                    }
                }
                Ok::<_, ApiError>(failed)
            },
            |this, r, window, cx| {
                this.busy = false;
                let failed = r.unwrap_or_default();
                match failed.first() {
                    None => notify::success(window, t("erp.products.toast.deleted"), cx),
                    Some((_, e)) => notify::error(
                        window,
                        format!("{} {}", t("erp.products.deleteFailed"), error_message(e)),
                        cx,
                    ),
                }
                this.selected = failed.into_iter().map(|(id, _)| id).collect();
                this.load(cx);
            },
        ));
    }

    fn render_body(&self, page: &ProductPage, cx: &mut Context<Self>) -> AnyElement {
        if page.products.is_empty() {
            return widgets::empty_state(
                IconName::Package,
                t("erp.products.empty.title"),
                Some(t("erp.products.empty.description").into()),
                can(cx, "erp:products:create").then(|| {
                    Button::new("empty-create")
                        .outline()
                        .small()
                        .label(t("erp.products.create"))
                        .on_click(|_, _, cx| navigate("/erp/products/new", cx))
                        .into_any_element()
                }),
                cx,
            )
            .into_any_element();
        }
        let rows = page.products.len();
        let view = cx.entity().downgrade();
        v_flex()
            .gap_2()
            .child(
                div()
                    .h(px((rows.min(15) as f32) * 36. + 44.))
                    .child(table_view(&self.table)),
            )
            .child(common::pager(
                self.page,
                page.has_more,
                rows,
                PAGE_SIZE,
                Some(page.total),
                move |p, _, cx| {
                    let _ = view.update(cx, |v, cx| v.change_page(p, cx));
                },
                cx,
            ))
            .into_any_element()
    }

    fn render_selection(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.selected.is_empty() {
            return None;
        }
        let n = self.selected.len() as i64;
        Some(
            h_flex()
                .flex_row_dir(cx)
                .gap_3()
                .items_center()
                .p_2()
                .rounded_md()
                .bg(cx.theme().secondary)
                .child(div().text_sm().child(t_count(
                    "desktopErp.products.selected",
                    n,
                    &[("count", &n.to_string())],
                )))
                .child(
                    Button::new("clear-selection")
                        .ghost()
                        .small()
                        .label(t("desktopErp.products.clearSelection"))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.selected.clear();
                            cx.notify();
                        })),
                )
                .when(can(cx, "erp:products:delete"), |row| {
                    row.child(
                        Button::new("bulk-delete")
                            .danger()
                            .small()
                            .icon(IconName::Trash)
                            .label(t("erpCommon.delete"))
                            .disabled(self.busy)
                            .on_click(
                                cx.listener(|v, _, window, cx| v.confirm_bulk_delete(window, cx)),
                            ),
                    )
                })
                .into_any_element(),
        )
    }
}

impl Render for ProductsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subtitle = self.data.ready().map(|p| {
            SharedString::from(t_args(
                "erp.products.catalogCount",
                &[("count", &p.total.to_string())],
            ))
        });
        let mut actions = vec![Button::new("export")
            .outline()
            .small()
            .icon(IconName::Download)
            .label(t("desktopErp.products.export"))
            .loading(self.busy)
            .disabled(self.busy)
            .on_click(cx.listener(|v, _, window, cx| v.export(window, cx)))
            .into_any_element()];
        if can(cx, "erp:products:create") {
            actions.push(
                common::primary_button("new-product", t("erp.products.new"), IconName::Plus)
                    .on_click(|_, _, cx| navigate("/erp/products/new", cx))
                    .into_any_element(),
            );
        }
        let sort_icon = match self.filters.sort_asc {
            Some(true) => IconName::ArrowDownAZ,
            Some(false) => IconName::ArrowUpZA,
            None => IconName::ArrowUpDown,
        };
        let toolbar = widgets::toolbar(
            vec![
                common::sized(320., Input::new(&self.search).small().cleanable(true))
                    .into_any_element(),
                common::sized(
                    200.,
                    Select::new(&self.category)
                        .small()
                        .accessibility_label(t("erp.products.category")),
                )
                .into_any_element(),
                common::sized(
                    180.,
                    Select::new(&self.status)
                        .small()
                        .accessibility_label(t("erpCommon.status")),
                )
                .into_any_element(),
                Button::new("sort-name")
                    .outline()
                    .small()
                    .icon(sort_icon)
                    .label(t("desktopErp.products.sortByName"))
                    .selected(self.filters.sort_asc.is_some())
                    .on_click(cx.listener(|v, _, _, cx| v.toggle_sort(cx)))
                    .into_any_element(),
            ],
            cx,
        );
        let ready = self.data.ready().cloned().map(|p| self.render_body(&p, cx));
        let body = common::show(&self.data, ready, cx.listener(|v, _, _, cx| v.load(cx)), cx);
        let selection = self.render_selection(cx);
        widgets::page(
            "erp-products",
            widgets::page_header(t("erp.products.title"), subtitle, actions, cx),
            v_flex()
                .gap_4()
                .child(toolbar)
                .children(selection)
                .child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{filter_and_sort, products_csv, Filters};
    use crate::common::StockStatus;
    use rtylr_api::contracts::erp::product::v1::Product;
    use rtylr_api::Int64;

    fn product(id: i64, name: &str, stock: f64, low: f64) -> Product {
        Product {
            id: Int64(id),
            name: name.into(),
            stock_quantity: stock,
            low_stock_threshold: low,
            category_id: Int64(7),
            ..Default::default()
        }
    }

    #[test]
    fn status_filter_and_name_sort_run_over_the_whole_list() {
        let all = vec![
            product(1, "banana", 0.0, 5.0),
            product(2, "Apple", 3.0, 5.0),
            product(3, "cherry", 50.0, 5.0),
        ];
        let low = filter_and_sort(
            all.clone(),
            &Filters {
                status: Some(StockStatus::LowStock),
                ..Default::default()
            },
        );
        assert_eq!(low.iter().map(|p| p.id.0).collect::<Vec<_>>(), vec![2]);
        let desc = filter_and_sort(
            all,
            &Filters {
                sort_asc: Some(false),
                ..Default::default()
            },
        );
        assert_eq!(
            desc.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            vec!["cherry", "banana", "Apple"]
        );
    }

    #[test]
    fn csv_quotes_cells_and_names_categories() {
        let csv = products_csv(
            &[product(4, "Say \"hi\"", 2.0, 5.0)],
            &[(7, "Snacks".into())],
        );
        let row = csv.lines().nth(1).unwrap_or_default();
        assert!(row.starts_with("\"4\",\"Say \"\"hi\"\"\",\"\",\"Snacks\",\"\",\"2\""));
        assert!(row.ends_with("\"Low Stock\""));
    }
}
