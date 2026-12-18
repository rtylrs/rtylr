//! `/erp/valuation`: stock value, cost basis and value by category (web
//! `Valuation.tsx`).

use crate::common::{self, LIST_LIMIT};
use contracts::erp::inventory::v1::{GetValuationQuery, InventoryServiceClient, ValuationItem};
use gpui_kit::component::{button::Button, Icon};
use rtylr_api::ApiError;
use rtylr_ui::prelude::*;

/// Follow-up page size once the first bounded page says there is more.
const NEXT_PAGE_LIMIT: i64 = 500;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Summary {
    pub stock_value: f64,
    pub total_cost: f64,
    pub total_items: i64,
    /// Value per category, largest first.
    pub categories: Vec<(String, f64)>,
}

fn finite(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// Totals and the category breakdown; blank categories group under
/// `uncategorized`.
pub(crate) fn summarize(stock_value: f64, items: &[ValuationItem], uncategorized: &str) -> Summary {
    let mut categories: Vec<(String, f64)> = Vec::new();
    for item in items {
        let name = match item.category_name.trim() {
            "" => uncategorized.to_string(),
            n => n.to_string(),
        };
        match categories.iter_mut().find(|(n, _)| *n == name) {
            Some((_, v)) => *v += finite(item.total_value),
            None => categories.push((name, finite(item.total_value))),
        }
    }
    categories.sort_by(|a, b| b.1.total_cmp(&a.1));
    Summary {
        stock_value: finite(stock_value),
        total_cost: items.iter().map(|i| finite(i.total_cost)).sum(),
        total_items: items.iter().map(|i| i.total_items.get()).sum(),
        categories,
    }
}

/// Share of the largest category, for the bar width.
pub(crate) fn ratio(value: f64, max: f64) -> f32 {
    if max > 0.0 && value.is_finite() {
        (value / max).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// Reads every valuation page, refusing a cursor that does not advance so a
/// broken server can't loop forever (as the web does).
fn load_all(c: &rtylr_api::Client) -> Result<(f64, Vec<ValuationItem>), ApiError> {
    let api = InventoryServiceClient(c);
    let first = api.get_valuation(&GetValuationQuery {
        limit: Some(LIST_LIMIT),
        offset: Some(0),
    })?;
    let stock_value = first.total_value;
    let mut offset = first.offset + first.items.len() as i64;
    let mut more = first.has_more;
    let mut items = first.items;
    while more {
        let page = api.get_valuation(&GetValuationQuery {
            limit: Some(NEXT_PAGE_LIMIT),
            offset: Some(offset),
        })?;
        if page.has_more && page.items.is_empty() {
            return Err(ApiError::Decode(
                "valuation pagination returned no rows".into(),
            ));
        }
        let next = page.offset.max(offset) + page.items.len() as i64;
        if page.has_more && next <= offset {
            return Err(ApiError::Decode(
                "valuation pagination did not advance".into(),
            ));
        }
        more = page.has_more;
        offset = next;
        items.extend(page.items);
    }
    Ok((stock_value, items))
}

pub fn build(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    cx.new(ValuationPage::new).into()
}

pub struct ValuationPage {
    data: Loadable<Summary>,
    _load: Option<Task<()>>,
    _currency: Option<Task<()>>,
}

impl ValuationPage {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            data: Loadable::Loading,
            _load: None,
            _currency: common::ensure_currency(cx),
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._load = Some(spawn_api(cx, load_all, |this, r, _| {
            let uncategorized = t("desktopErp.valuation.uncategorized");
            this.data = r
                .map(|(v, items)| summarize(v, &items, &uncategorized))
                .into();
        }));
    }

    fn tile(icon: IconName, label: String, value: String, color: Option<Hsla>, cx: &App) -> Div {
        widgets::card(cx)
            .flex_1()
            .min_w(px(220.))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .items_center()
                    .child(
                        Icon::new(icon)
                            .small()
                            .text_color(color.unwrap_or(cx.theme().primary)),
                    )
                    .child(widgets::muted(label, cx)),
            )
            .child(
                div()
                    .text_3xl()
                    .font_bold()
                    .text_start(cx)
                    .text_color(color.unwrap_or(cx.theme().foreground))
                    .child(value),
            )
    }

    fn render_summary(&self, s: &Summary, cx: &mut Context<Self>) -> AnyElement {
        let tiles = widgets::tile_row(
            vec![
                Self::tile(
                    IconName::DollarSign,
                    t("desktopErp.valuation.stockValue"),
                    common::money(s.stock_value, cx),
                    None,
                    cx,
                ),
                Self::tile(
                    IconName::DollarSign,
                    t("desktopErp.valuation.costBasis"),
                    common::money(s.total_cost, cx),
                    Some(cx.theme().success),
                    cx,
                ),
                Self::tile(
                    IconName::ChartColumn,
                    t("desktopErp.valuation.totalItems"),
                    format::number(s.total_items as f64, 0),
                    None,
                    cx,
                ),
            ],
            cx,
        );
        let max = s.categories.first().map(|c| c.1).unwrap_or(1.0);
        let breakdown = if s.categories.is_empty() {
            widgets::empty_state(
                IconName::Boxes,
                t("erp.valuation.empty.title"),
                Some(t("erp.valuation.empty.description").into()),
                Some(
                    Button::new("valuation-refresh")
                        .outline()
                        .small()
                        .label(t("erp.valuation.refresh"))
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element()
        } else {
            v_flex()
                .gap_3()
                .children(s.categories.iter().map(|(name, value)| {
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(name.clone()),
                                )
                                .child(div().child(common::money(*value, cx))),
                        )
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .w_full()
                                .h(px(6.))
                                .rounded_full()
                                .bg(cx.theme().muted)
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .bg(cx.theme().primary)
                                        .w(relative(ratio(*value, max))),
                                ),
                        )
                }))
                .into_any_element()
        };
        v_flex()
            .gap_4()
            .child(tiles)
            .child(
                widgets::card(cx)
                    .child(widgets::section_title(
                        t("desktopErp.valuation.byCategory"),
                        cx,
                    ))
                    .child(breakdown),
            )
            .into_any_element()
    }
}

impl Render for ValuationPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self
            .data
            .ready()
            .cloned()
            .map(|s| self.render_summary(&s, cx));
        let body = common::show(
            &self.data,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-valuation",
            widgets::page_header(
                t("erpNav.titles.valuation"),
                Some(t("desktopErp.valuation.subtitle").into()),
                vec![],
                cx,
            ),
            body,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{ratio, summarize};
    use rtylr_api::contracts::erp::inventory::v1::ValuationItem;
    use rtylr_api::Int64;

    fn item(cat: &str, value: f64, cost: f64, n: i64) -> ValuationItem {
        ValuationItem {
            category_name: cat.into(),
            total_value: value,
            total_cost: cost,
            total_items: Int64(n),
            ..Default::default()
        }
    }

    #[test]
    fn groups_categories_and_totals_cost_and_items() {
        let items = [
            item("Food", 10.0, 6.0, 3),
            item(" ", 50.0, 20.0, 1),
            item("Food", 45.0, f64::NAN, 2),
            item("", 1.0, 1.0, 0),
        ];
        let s = summarize(106.0, &items, "Other");
        assert_eq!(s.total_cost, 27.0);
        assert_eq!(s.total_items, 6);
        assert_eq!(
            s.categories,
            vec![("Food".to_string(), 55.0), ("Other".to_string(), 51.0)]
        );
    }

    #[test]
    fn bar_ratio_is_bounded() {
        assert_eq!(ratio(5.0, 10.0), 0.5);
        assert_eq!(ratio(5.0, 0.0), 0.0);
        assert_eq!(ratio(20.0, 10.0), 1.0);
    }
}
