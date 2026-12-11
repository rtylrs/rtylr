//! `/erp/stock-takes`: inventory counts per warehouse, with counting,
//! progress, variance and completion (web `StockTakes.tsx`).

use crate::common::{self, Choice, ChoiceSelect, LIST_LIMIT};
use contracts::erp::inventory::v1::{
    GetInventoryReportQuery, InventoryReportItem, InventoryServiceClient,
};
use contracts::erp::stock_take::v1::{
    CreateStockTakeItemRequest, CreateStockTakeRequest, ListStockTakesQuery, StockTake,
    StockTakeItem, StockTakeServiceClient, UpdateStockTakeBody, UpdateStockTakeItemBody,
};
use contracts::erp::warehouse::v1::{ListWarehousesQuery, WarehouseServiceClient};
use gpui_kit::component::{
    button::Button,
    input::{Input, InputEvent, InputState},
    select::Select,
    Icon,
};
use rtylr_ui::prelude::*;
use std::collections::HashMap;

const PAGE_SIZE: usize = 50;
const PERM_CREATE: &str = "erp:inventory:adjust";
const PERM_COMPLETE: &str = "erp:inventory:approve";

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| StockTakesPage::new(window, cx)).into()
}

// ------------------------------------------------------------ pure logic

/// The web's `buildStockTakeItems`: one uncounted line per real product,
/// expecting its current stock (never negative).
pub fn build_stock_take_items(inventory: &[(i64, f64)]) -> Vec<CreateStockTakeItemRequest> {
    inventory
        .iter()
        .filter(|(id, _)| *id > 0)
        .map(|(id, stock)| CreateStockTakeItemRequest {
            product_id: (*id).into(),
            expected_qty: stock.max(0.0),
            counted_qty: 0.0,
        })
        .collect()
}

/// A typed count: blank, invalid or negative is "not counted".
pub fn parse_counted(raw: &str) -> Option<f64> {
    common::parse_num(raw).ok().flatten().filter(|v| *v >= 0.0)
}

/// The count of one line. `input` is the text being edited on an open
/// stock take; a completed one reports the server's count. A server zero on
/// an open take means "not counted yet", as on the web.
pub fn count_value(completed: bool, server_counted: f64, input: Option<&str>) -> Option<f64> {
    match input {
        Some(raw) if !completed => parse_counted(raw),
        _ if completed || server_counted != 0.0 => {
            (server_counted >= 0.0).then_some(server_counted)
        }
        _ => None,
    }
}

/// The web's `stockTakeProgress`: (counted, total, rounded percent).
pub fn progress(counted: &[bool]) -> (usize, usize, u32) {
    let total = counted.len();
    let done = counted.iter().filter(|c| **c).count();
    let pct = if total > 0 {
        ((done as f64 / total as f64) * 100.0).round() as u32
    } else {
        0
    };
    (done, total, pct)
}

/// Net variance once every line is counted, else `None`.
pub fn variance(lines: &[(f64, Option<f64>)]) -> Option<f64> {
    if lines.is_empty() || lines.iter().any(|(_, c)| c.is_none()) {
        return None;
    }
    Some(
        lines
            .iter()
            .map(|(expected, counted)| counted.unwrap_or(0.0) - expected)
            .sum(),
    )
}

/// Lines for the completion request; `None` while any line is uncounted.
pub fn completion_items(lines: &[(i64, f64, Option<f64>)]) -> Option<Vec<UpdateStockTakeItemBody>> {
    if lines.is_empty() {
        return None;
    }
    lines
        .iter()
        .map(|(product, expected, counted)| {
            let counted = (*counted)?;
            (*product > 0).then(|| UpdateStockTakeItemBody {
                product_id: (*product).into(),
                expected_qty: *expected,
                counted_qty: counted,
            })
        })
        .collect()
}

fn status_label(status: &str) -> String {
    match status {
        "draft" => t("desktopErp.stockTakes.status.draft"),
        "in_progress" => t("desktopErp.stockTakes.status.inProgress"),
        "completed" => t("desktopErp.stockTakes.status.completed"),
        other => other.to_string(),
    }
}

fn status_tone(status: &str) -> Tone {
    match status {
        "completed" => Tone::Success,
        "in_progress" => Tone::Info,
        _ => Tone::Neutral,
    }
}

// ------------------------------------------------------------------ view

struct CreateForm {
    warehouse: ChoiceSelect,
    notes: Entity<InputState>,
    error: Option<String>,
}

type Named = Vec<(i64, String)>;

pub struct StockTakesPage {
    page: usize,
    takes: Loadable<(Vec<StockTake>, bool)>,
    warehouses: Loadable<Named>,
    inventory: Loadable<Vec<InventoryReportItem>>,
    /// Count inputs of open stock takes, keyed by (stock take, product).
    counts: HashMap<(i64, i64), Entity<InputState>>,
    form: Option<CreateForm>,
    saving: bool,
    completing: Option<i64>,
    _subs: Vec<Subscription>,
    _load: Option<Task<()>>,
    _warehouses: Option<Task<()>>,
    _inventory: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl StockTakesPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            page: 1,
            takes: Loadable::Loading,
            warehouses: Loadable::Loading,
            inventory: Loadable::Loading,
            counts: HashMap::new(),
            form: None,
            saving: false,
            completing: None,
            _subs: vec![],
            _load: None,
            _warehouses: None,
            _inventory: None,
            _save: None,
        };
        page.load(window, cx);
        page.load_warehouses(cx);
        page.load_inventory(cx);
        page
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.takes = Loadable::Loading;
        let page = self.page as i64;
        self._load = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                StockTakeServiceClient(c)
                    .list_stock_takes(&ListStockTakesQuery {
                        page: Some(page),
                        page_size: Some(PAGE_SIZE as i64),
                    })
                    .map(|r| (r.stock_takes, r.has_more))
            },
            |this, r, window, cx| {
                if let Ok((takes, _)) = &r {
                    this.sync_count_inputs(takes, window, cx);
                }
                this.takes = r.into();
            },
        ));
    }

    /// Keeps what the person typed across reloads and seeds new lines with
    /// the server's count.
    fn sync_count_inputs(
        &mut self,
        takes: &[StockTake],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut next = HashMap::new();
        let mut subs = vec![];
        for st in takes.iter().filter(|s| s.status != "completed") {
            for item in &st.items {
                let key = (st.id.get(), item.product_id.get());
                let input = match self.counts.remove(&key) {
                    Some(existing) => existing,
                    None => {
                        let seed = if item.counted_qty != 0.0 {
                            common::num_text(item.counted_qty)
                        } else {
                            String::new()
                        };
                        common::input(window, cx, "0", seed)
                    }
                };
                subs.push(cx.subscribe(&input, |_, _, e: &InputEvent, cx| {
                    if matches!(e, InputEvent::Change) {
                        cx.notify();
                    }
                }));
                next.insert(key, input);
            }
        }
        self.counts = next;
        self._subs = subs;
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

    fn load_inventory(&mut self, cx: &mut Context<Self>) {
        self.inventory = Loadable::Loading;
        self._inventory = Some(spawn_api(
            cx,
            |c| {
                common::fetch_all(c, |c, offset| {
                    let r = InventoryServiceClient(c).get_inventory_report(
                        &GetInventoryReportQuery {
                            limit: Some(LIST_LIMIT),
                            offset: Some(offset),
                        },
                    )?;
                    Ok((r.items, r.has_more))
                })
            },
            |this, r, _| this.inventory = r.into(),
        ));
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

    fn product_name(&self, id: i64) -> String {
        self.inventory
            .ready()
            .and_then(|items| items.iter().find(|i| i.product_id.get() == id))
            .map(|i| i.product_name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| t_args("erp.purchasing.productFallback", &[("id", &id.to_string())]))
    }

    fn line_count(&self, st: &StockTake, item: &StockTakeItem, cx: &App) -> Option<f64> {
        let completed = st.status == "completed";
        let typed = self
            .counts
            .get(&(st.id.get(), item.product_id.get()))
            .map(|i| i.read(cx).value());
        count_value(completed, item.counted_qty, typed.as_deref())
    }

    fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = self
            .warehouses
            .ready()
            .map(|ws| {
                ws.iter()
                    .map(|(id, n)| Choice::new(id.to_string(), n.clone()))
                    .collect()
            })
            .unwrap_or_default();
        self.form = Some(CreateForm {
            warehouse: common::select(window, cx, choices, None),
            notes: common::input(window, cx, t("erpCommon.notesOptional"), ""),
            error: None,
        });
        if self.warehouses.error().is_some() {
            self.load_warehouses(cx);
        }
        if self.inventory.error().is_some() {
            self.load_inventory(cx);
        }
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inventory = self.inventory.clone();
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let fail = |form: &mut CreateForm, key: &str, cx: &mut Context<Self>| {
            form.error = Some(t(key));
            cx.notify();
        };
        let Some(warehouse) =
            common::selected(&form.warehouse, cx).and_then(|v| v.parse::<i64>().ok())
        else {
            return fail(form, "erp.stockTakes.warehouseRequired", cx);
        };
        let items = match &inventory {
            Loadable::Idle | Loadable::Loading => {
                return fail(form, "erp.stockTakes.stillLoading", cx)
            }
            Loadable::Failed(_) => {
                return fail(form, "erp.stockTakes.inventoryRequiredForCreate", cx)
            }
            Loadable::Ready(rows) => build_stock_take_items(
                &rows
                    .iter()
                    .map(|r| (r.product_id.get(), r.stock_quantity))
                    .collect::<Vec<_>>(),
            ),
        };
        if items.is_empty() {
            return fail(form, "erp.stockTakes.noInventoryToCount", cx);
        }
        form.error = None;
        let body = CreateStockTakeRequest {
            warehouse_id: warehouse.into(),
            notes: common::value(&form.notes, cx),
            items,
        };
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| StockTakeServiceClient(c).create_stock_take(&body),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("erp.stockTakes.created"), cx);
                        this.form = None;
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
                this.load(window, cx);
            },
        ));
        cx.notify();
    }

    fn complete(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(st) = self
            .takes
            .ready()
            .and_then(|(l, _)| l.iter().find(|s| s.id.get() == id))
            .cloned()
        else {
            return;
        };
        let lines: Vec<(i64, f64, Option<f64>)> = st
            .items
            .iter()
            .map(|i| {
                (
                    i.product_id.get(),
                    i.expected_qty,
                    self.line_count(&st, i, cx),
                )
            })
            .collect();
        let Some(items) = completion_items(&lines) else {
            notify::error(window, t("erp.stockTakes.completeFailed"), cx);
            return;
        };
        let body = UpdateStockTakeBody {
            status: "completed".into(),
            notes: st.notes.clone(),
            items,
        };
        let Ok(json) = serde_json::to_value(&body) else {
            notify::error(window, t("erp.stockTakes.completeFailed"), cx);
            return;
        };
        self.completing = Some(id);
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| StockTakeServiceClient(c).update_stock_take(id, &json),
            |this, r, window, cx| {
                this.completing = None;
                match r {
                    Ok(_) => notify::success(window, t("erp.stockTakes.completed"), cx),
                    Err(e) => notify::error(
                        window,
                        format!(
                            "{} {}",
                            t("erp.stockTakes.completeFailed"),
                            error_message(&e)
                        ),
                        cx,
                    ),
                }
                this.load(window, cx);
            },
        ));
        cx.notify();
    }

    fn render_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.form.as_ref()?;
        let hint = match &self.inventory {
            Loadable::Failed(_) => t("erp.stockTakes.inventoryLoadFailed"),
            Loadable::Ready(_) => t("erp.stockTakes.itemsWillBeIncluded"),
            _ => t("erp.stockTakes.loadingInventory"),
        };
        Some(
            widgets::card(cx)
                .max_w(px(520.))
                .child(widgets::section_title(t("erp.stockTakes.newStockTake"), cx))
                .child(widgets::field(
                    t("erpCommon.warehouse"),
                    Select::new(&form.warehouse)
                        .small()
                        .placeholder(match &self.warehouses {
                            Loadable::Failed(_) => t("erp.stockTransfers.warehousesUnavailable"),
                            Loadable::Ready(_) => t("erp.stockTakes.selectWarehouse"),
                            _ => t("erp.stockTransfers.loadingWarehouses"),
                        })
                        .disabled(self.warehouses.ready().is_none()),
                    None,
                    cx,
                ))
                .child(widgets::field(
                    t("erpCommon.notesOptional"),
                    Input::new(&form.notes).small(),
                    None,
                    cx,
                ))
                .child(widgets::muted(hint, cx))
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
                .into_any_element(),
        )
    }

    fn render_take(
        &self,
        st: &StockTake,
        can_complete: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = st.id.get();
        let open = st.status != "completed";
        let counts: Vec<Option<f64>> = st
            .items
            .iter()
            .map(|i| self.line_count(st, i, cx))
            .collect();
        let (done, total, pct) = progress(&counts.iter().map(Option::is_some).collect::<Vec<_>>());
        let net = variance(
            &st.items
                .iter()
                .zip(&counts)
                .map(|(i, c)| (i.expected_qty, *c))
                .collect::<Vec<_>>(),
        );
        let ready_to_complete =
            st.items.iter().zip(&counts).all(|(_, c)| c.is_some()) && !st.items.is_empty();
        let theme = cx.theme().clone();
        let header = h_flex()
            .flex_row_dir(cx)
            .justify_between()
            .items_center()
            .gap_3()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .size_10()
                            .flex_none()
                            .rounded_lg()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(theme.accent)
                            .child(Icon::new(IconName::ClipboardList).small()),
                    )
                    .child(
                        v_flex()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_start(cx)
                                    .child(self.warehouse_name(st.warehouse_id.get())),
                            )
                            .child(widgets::muted(
                                format!(
                                    "#{id} / {}",
                                    t_args(
                                        "desktopErp.stockTakes.createdOn",
                                        &[("date", &format::date(&st.created_at))]
                                    )
                                ),
                                cx,
                            )),
                    ),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .items_center()
                    .when(open && can_complete, |row| {
                        row.child(
                            Button::new(("complete", id as u64))
                                .outline()
                                .small()
                                .icon(IconName::CircleCheck)
                                .label(t("erp.stockTakes.complete"))
                                .accessibility_label(t("erp.stockTakes.completeAria"))
                                .when(!ready_to_complete, |b| {
                                    b.tooltip(t("desktopErp.stockTakes.countEveryItem"))
                                })
                                .loading(self.completing == Some(id))
                                .disabled(self.completing.is_some() || !ready_to_complete)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.complete(id, window, cx)
                                })),
                        )
                    })
                    .child(widgets::status_tag(
                        status_label(&st.status),
                        status_tone(&st.status),
                    )),
            );
        let lines = (open && !st.items.is_empty()).then(|| {
            v_flex()
                .gap_2()
                .children(st.items.iter().filter_map(|item| {
                    let input = self.counts.get(&(id, item.product_id.get()))?;
                    let name = self.product_name(item.product_id.get());
                    Some(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_3()
                            .items_center()
                            .text_sm()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_start(cx)
                                    .child(name.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(t_args(
                                        "erp.receiving.expected",
                                        &[("count", &common::qty(item.expected_qty))],
                                    )),
                            )
                            .child(common::sized(
                                110.,
                                Input::new(input)
                                    .small()
                                    .aria_label(t_args(
                                        "desktopErp.stockTakes.countedFor",
                                        &[("name", &name)],
                                    ))
                                    .disabled(!can_complete),
                            )),
                    )
                }))
        });
        let variance_text = match net {
            None => "—".to_string(),
            Some(v) if v == 0.0 => t("desktopErp.stockTakes.noVariance"),
            Some(v) => t_args(
                "desktopErp.stockTakes.varianceItems",
                &[("count", &common::qty(v))],
            ),
        };
        let variance_color = match net {
            None => theme.muted_foreground,
            Some(v) if v == 0.0 => theme.success,
            Some(_) => theme.danger,
        };
        let footer = h_flex()
            .flex_row_dir(cx)
            .gap_4()
            .items_center()
            .text_xs()
            .child(
                v_flex()
                    .flex_1()
                    .gap_1()
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .justify_between()
                            .child(div().text_color(theme.muted_foreground).child(t_args(
                                "desktopErp.stockTakes.progress",
                                &[
                                    ("counted", &done.to_string()),
                                    ("total", &total.to_string()),
                                ],
                            )))
                            .child(div().child(format!("{pct}%"))),
                    )
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .h(px(6.))
                            .w_full()
                            .rounded_full()
                            .bg(theme.muted)
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(theme.primary)
                                    .w(relative(pct as f32 / 100.)),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .items_end()
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(t("erp.stockTakes.variance")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_bold()
                            .text_color(variance_color)
                            .child(variance_text),
                    ),
            );
        widgets::card(cx)
            .child(header)
            .children(lines)
            .child(footer)
            .into_any_element()
    }

    fn render_list(
        &self,
        takes: &[StockTake],
        has_more: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if takes.is_empty() && self.page == 1 {
            let action = if can(cx, PERM_CREATE) {
                Button::new("empty-new")
                    .outline()
                    .small()
                    .label(t("erp.stockTakes.newStockTake"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
            } else {
                Button::new("empty-refresh")
                    .outline()
                    .small()
                    .label(t("erp.stockTakes.refresh"))
                    .on_click(cx.listener(|this, _, window, cx| this.load(window, cx)))
            };
            return widgets::empty_state(
                IconName::ClipboardList,
                t("erp.stockTakes.empty.title"),
                Some(t("erp.stockTakes.empty.description").into()),
                Some(action.into_any_element()),
                cx,
            )
            .into_any_element();
        }
        let can_complete = can(cx, PERM_COMPLETE);
        let cards: Vec<AnyElement> = takes
            .iter()
            .map(|st| self.render_take(st, can_complete, cx))
            .collect();
        let view = cx.entity().downgrade();
        v_flex()
            .gap_3()
            .children(cards)
            .child(common::pager(
                self.page,
                has_more,
                takes.len(),
                PAGE_SIZE,
                None,
                move |p, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.page = p;
                        this.load(window, cx);
                    });
                },
                cx,
            ))
            .into_any_element()
    }
}

impl Render for StockTakesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = vec![Button::new("refresh")
            .outline()
            .small()
            .icon(IconName::RefreshCw)
            .label(t("erp.stockTakes.refresh"))
            .on_click(cx.listener(|this, _, window, cx| this.load(window, cx)))
            .into_any_element()];
        if can(cx, PERM_CREATE) && self.takes.error().is_none() {
            actions.push(
                common::primary_button(
                    "new-stock-take",
                    t("erp.stockTakes.newStockTake"),
                    IconName::Plus,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                .into_any_element(),
            );
        }
        let form = self.render_form(cx);
        let ready = self
            .takes
            .ready()
            .cloned()
            .map(|(list, more)| self.render_list(&list, more, cx));
        let body = common::show(
            &self.takes,
            ready,
            cx.listener(|this, _, window, cx| this.load(window, cx)),
            cx,
        );
        widgets::page(
            "erp-stock-takes",
            widgets::page_header(
                t("erpNav.stockTakes"),
                Some(t("erp.stockTakes.subtitle").into()),
                actions,
                cx,
            ),
            v_flex().gap_4().children(form).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_stock_take_items, completion_items, count_value, parse_counted, progress, variance,
    };

    #[test]
    fn new_lines_expect_current_stock_and_start_uncounted() {
        let items = build_stock_take_items(&[(12, 7.0), (34, 0.0), (0, 4.0), (56, -3.0)]);
        let got: Vec<(i64, f64, f64)> = items
            .iter()
            .map(|i| (i.product_id.get(), i.expected_qty, i.counted_qty))
            .collect();
        assert_eq!(got, vec![(12, 7.0, 0.0), (34, 0.0, 0.0), (56, 0.0, 0.0)]);
    }

    #[test]
    fn a_zero_count_is_counted_and_an_empty_list_has_no_progress() {
        assert_eq!(progress(&[true]), (1, 1, 100));
        assert_eq!(progress(&[]), (0, 0, 0));
        assert_eq!(progress(&[true, false, false]), (1, 3, 33));
    }

    #[test]
    fn counts_come_from_the_input_on_open_takes_and_the_server_once_completed() {
        assert_eq!(parse_counted("0"), Some(0.0));
        assert_eq!(parse_counted("-1"), None);
        assert_eq!(parse_counted(""), None);
        assert_eq!(count_value(false, 0.0, Some("")), None);
        assert_eq!(count_value(false, 5.0, Some("0")), Some(0.0));
        assert_eq!(count_value(false, 0.0, None), None);
        assert_eq!(count_value(false, 3.0, None), Some(3.0));
        assert_eq!(count_value(true, 0.0, Some("9")), Some(0.0));
    }

    #[test]
    fn variance_and_completion_wait_for_every_count() {
        assert_eq!(variance(&[(5.0, Some(4.0)), (2.0, None)]), None);
        assert_eq!(variance(&[(5.0, Some(4.0)), (2.0, Some(4.0))]), Some(1.0));
        assert_eq!(variance(&[]), None);
        assert!(completion_items(&[(1, 5.0, Some(5.0)), (2, 1.0, None)]).is_none());
        assert!(completion_items(&[]).is_none());
        let items = completion_items(&[(1, 5.0, Some(4.0))]).unwrap();
        assert_eq!(
            (
                items[0].product_id.get(),
                items[0].expected_qty,
                items[0].counted_qty
            ),
            (1, 5.0, 4.0)
        );
    }
}
