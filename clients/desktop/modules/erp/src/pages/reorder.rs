//! `/erp/reorder`: reorder suggestions from sales velocity and lead times
//! (web `Reorder.tsx`).

use super::inventory::{col, col_end, grid_table, row, text, two_line};
use crate::common::{self, LIST_LIMIT};
use contracts::erp::product::v1::{
    ListReorderSuggestionsQuery, ProductServiceClient, ReorderSuggestion,
};
use gpui_kit::component::{button::Button, Icon};
use rtylr_ui::prelude::*;

pub(crate) fn confidence_tone(confidence: &str) -> Tone {
    match confidence {
        "high" => Tone::Success,
        "medium" => Tone::Warning,
        _ => Tone::Neutral,
    }
}

fn confidence_label(confidence: &str) -> String {
    match confidence {
        "high" | "medium" | "low" => t(&format!("desktopErp.reorder.confidence.{confidence}")),
        other => other.to_string(),
    }
}

pub fn build(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    cx.new(ReorderPage::new).into()
}

#[derive(Clone)]
struct Suggestions {
    items: Vec<ReorderSuggestion>,
    truncated: bool,
}

pub struct ReorderPage {
    data: Loadable<Suggestions>,
    _load: Option<Task<()>>,
}

impl ReorderPage {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            data: Loadable::Loading,
            _load: None,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| {
                ProductServiceClient(c).list_reorder_suggestions(&ListReorderSuggestionsQuery {
                    limit: Some(LIST_LIMIT),
                    offset: Some(0),
                })
            },
            |this, r, _| {
                this.data = r
                    .map(|r| Suggestions {
                        items: r.suggestions,
                        truncated: r.has_more,
                    })
                    .into();
            },
        ));
    }

    fn refresh_button(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("reorder-refresh")
            .outline()
            .small()
            .label(t("erp.reorder.refresh"))
            .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
            .into_any_element()
    }

    fn render_table(&self, data: &Suggestions, cx: &mut Context<Self>) -> AnyElement {
        if data.items.is_empty() {
            return widgets::card(cx)
                .child(widgets::empty_state(
                    IconName::CircleCheck,
                    t("erp.reorder.empty.title"),
                    Some(t("erp.reorder.empty.description").into()),
                    Some(self.refresh_button(cx)),
                    cx,
                ))
                .into_any_element();
        }
        let cols = [
            col(t("erpCommon.product"), 2.0),
            col_end(t("erpCommon.stock"), 0.8),
            col_end(t("erp.reorder.avgDaily"), 1.0),
            col_end(t("erp.reorder.suggested"), 1.0),
            col_end(t("erp.reorder.lead"), 0.8),
            col(t("erp.reorder.confidence"), 0.9),
        ];
        let rows = data
            .items
            .iter()
            .map(|s| {
                let suggested = s.suggested_quantity.round() as i64;
                row(vec![
                    two_line(s.name.clone(), Some(s.sku.clone().into()), cx),
                    div()
                        .text_sm()
                        .font_semibold()
                        .when(s.current_stock <= 0.0, |d| d.text_color(cx.theme().danger))
                        .child(common::qty(s.current_stock))
                        .into_any_element(),
                    text(t_args(
                        "desktopErp.reorder.perDay",
                        &[("value", &common::qty(s.avg_daily_sales))],
                    )),
                    div()
                        .text_sm()
                        .font_bold()
                        .text_color(cx.theme().primary)
                        .child(t_count(
                            "erp.products.unitsCount",
                            suggested,
                            &[("count", &common::qty(s.suggested_quantity))],
                        ))
                        .into_any_element(),
                    text(t_args(
                        "desktopErp.reorder.leadDays",
                        &[("count", &s.lead_time_days.to_string())],
                    )),
                    widgets::status_tag(
                        confidence_label(&s.confidence),
                        confidence_tone(&s.confidence),
                    )
                    .into_any_element(),
                ])
                .link(format!("/erp/products/{}", s.product_id))
            })
            .collect();
        v_flex()
            .gap_3()
            .when(data.truncated, |d| {
                d.child(widgets::muted(t("desktopErp.reorder.truncated"), cx))
            })
            .child(grid_table("reorder-row", &cols, rows, cx))
            .into_any_element()
    }
}

impl Render for ReorderPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let banner = h_flex()
            .flex_row_dir(cx)
            .gap_3()
            .items_center()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().primary.opacity(0.2))
            .bg(cx.theme().primary.opacity(0.06))
            .child(
                Icon::new(IconName::Sparkles)
                    .small()
                    .text_color(cx.theme().primary),
            )
            .child(widgets::muted(t("desktopErp.reorder.formula"), cx));
        let body = match &self.data {
            Loadable::Failed(_) => widgets::card(cx)
                .items_center()
                .child(Icon::new(IconName::TriangleAlert).text_color(cx.theme().danger))
                .child(div().font_medium().child(t("erp.reorder.error.title")))
                .child(widgets::muted(t("erp.reorder.error.description"), cx))
                .child(self.refresh_button(cx))
                .into_any_element(),
            _ => {
                let ready = self
                    .data
                    .ready()
                    .cloned()
                    .map(|d| self.render_table(&d, cx));
                common::show(
                    &self.data,
                    ready,
                    cx.listener(|this, _, _, cx| this.load(cx)),
                    cx,
                )
            }
        };
        widgets::page(
            "erp-reorder",
            widgets::page_header(
                t("erpNav.titles.reorder"),
                Some(t("erp.reorder.subtitle").into()),
                vec![],
                cx,
            ),
            v_flex().gap_4().child(banner).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::confidence_tone;
    use rtylr_ui::widgets::Tone;

    #[test]
    fn confidence_colours_follow_the_web() {
        assert_eq!(confidence_tone("high"), Tone::Success);
        assert_eq!(confidence_tone("medium"), Tone::Warning);
        assert_eq!(confidence_tone("low"), Tone::Neutral);
    }
}
