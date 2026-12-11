//! `/erp/barcodes`: pick products and copies, preview Code 128 labels and
//! print them (web `Barcodes.tsx`). GPUI has no print API, so printing writes
//! the labels to an HTML page and opens it in the system browser, which
//! starts its print dialog.

use crate::common;
use contracts::erp::product::v1::{ListProductsQuery, Product, ProductServiceClient};
use gpui_kit::component::{
    button::Button,
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
};
use rtylr_ui::prelude::*;
use std::collections::BTreeSet;

const EXPORT_PAGE: i64 = 100;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| BarcodesPage::new(window, cx)).into()
}

// ------------------------------------------------------------- Code 128

/// Bar/space widths (in modules) for Code 128 values 0..=106.
const PATTERNS: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212",
    "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221",
    "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221",
    "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321",
    "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131",
    "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111",
    "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114",
    "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242",
    "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];
const START_B: usize = 104;
const STOP: usize = 106;

/// Code 128 set B symbol values for `text`, with start, checksum and stop;
/// `None` when a character is outside printable ASCII.
fn code128_values(text: &str) -> Option<Vec<usize>> {
    if text.is_empty() {
        return None;
    }
    let mut values = vec![START_B];
    let mut sum = START_B;
    for (i, ch) in text.chars().enumerate() {
        let code = ch as u32;
        if !(32..=126).contains(&code) {
            return None;
        }
        let v = (code - 32) as usize;
        sum += v * (i + 1);
        values.push(v);
    }
    values.push(sum % 103);
    values.push(STOP);
    Some(values)
}

/// Alternating bar/space widths, starting with a bar.
fn code128_widths(text: &str) -> Option<Vec<u8>> {
    let values = code128_values(text)?;
    Some(
        values
            .iter()
            .flat_map(|v| PATTERNS[*v].bytes().map(|b| b - b'0'))
            .collect(),
    )
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn barcode_svg(value: &str, width: f32, height: f32) -> String {
    let Some(widths) = code128_widths(value) else {
        return String::new();
    };
    let total: u32 = widths.iter().map(|w| *w as u32).sum();
    let unit = width / total as f32;
    let mut x = 0.0;
    let mut rects = String::new();
    for (i, w) in widths.iter().enumerate() {
        let wpx = *w as f32 * unit;
        if i % 2 == 0 {
            rects.push_str(&format!(
                r#"<rect x="{x:.2}" y="0" width="{wpx:.2}" height="{height}" fill="black"/>"#
            ));
        }
        x += wpx;
    }
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">{rects}</svg>"#
    )
}

struct Label {
    name: String,
    code: String,
    price: String,
}

fn labels_html(labels: &[Label], copies: usize, rtl: bool) -> String {
    let mut body = String::new();
    for l in labels {
        for _ in 0..copies {
            body.push_str(&format!(
                r#"<div class="label"><div class="name">{}</div>{}<div class="code">{}</div><div class="price">{}</div></div>"#,
                escape_html(&l.name),
                barcode_svg(&l.code, 200.0, 50.0),
                escape_html(&l.code),
                escape_html(&l.price),
            ));
        }
    }
    format!(
        r#"<!doctype html><html dir="{}"><head><meta charset="utf-8"><title>Labels</title><style>
body{{font-family:sans-serif;margin:8px}}.labels{{display:flex;flex-wrap:wrap;gap:8px}}
.label{{border:1px solid #ccc;padding:8px;width:216px;break-inside:avoid}}
.name{{font-weight:bold;font-size:11px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}
.code{{font-family:monospace;font-size:10px;text-align:center}}.price{{font-size:10px;color:#555}}
</style></head><body onload="window.print()"><div class="labels">{body}</div></body></html>"#,
        if rtl { "rtl" } else { "ltr" }
    )
}

fn parse_copies(raw: &str) -> usize {
    raw.trim()
        .parse::<usize>()
        .ok()
        .filter(|n| *n >= 1)
        .unwrap_or(1)
        .min(500)
}

fn label_code(p: &Product) -> &str {
    if p.barcode.is_empty() {
        &p.sku
    } else {
        &p.barcode
    }
}

// ------------------------------------------------------------------ page

pub struct BarcodesPage {
    products: Loadable<Vec<Product>>,
    selected: BTreeSet<i64>,
    copies: Entity<InputState>,
    copies_n: usize,
    _copies: Subscription,
    _load: Option<Task<()>>,
    _print: Option<Task<()>>,
    _currency: Option<Task<()>>,
}

impl BarcodesPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let copies = common::input(window, cx, "1", "1");
        let sub = cx.subscribe(&copies, |this, input, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                this.copies_n = parse_copies(&input.read(cx).value());
                cx.notify();
            }
        });
        let mut page = Self {
            products: Loadable::Loading,
            selected: BTreeSet::new(),
            copies,
            copies_n: 1,
            _copies: sub,
            _load: None,
            _print: None,
            _currency: None,
        };
        page._currency = common::ensure_currency(cx);
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.products = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| {
                common::fetch_all(c, |c, offset| {
                    let r = ProductServiceClient(c).list_products(&ListProductsQuery {
                        search: Some(String::new()),
                        category_id: Some(Int64(0)),
                        limit: Some(EXPORT_PAGE),
                        offset: Some(offset),
                    })?;
                    Ok((r.products, r.has_more))
                })
            },
            |this, r, _| this.products = r.into(),
        ));
    }

    fn toggle(&mut self, id: i64, cx: &mut Context<Self>) {
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
        cx.notify();
    }

    fn selected_products(&self) -> Vec<Product> {
        self.products
            .ready()
            .map(|ps| {
                ps.iter()
                    .filter(|p| self.selected.contains(&p.id.get()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.selected_products();
        if chosen.is_empty() {
            notify::error(window, t("erp.barcodes.selectFirstToast"), cx);
            return;
        }
        let labels: Vec<Label> = chosen
            .iter()
            .map(|p| Label {
                name: p.name.clone(),
                code: label_code(p).to_string(),
                price: common::money(p.sale_price, cx),
            })
            .collect();
        let copies = self.copies_n;
        let count = (labels.len() * copies) as i64;
        let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
        let html = labels_html(&labels, copies, rtl);
        self._print = Some(spawn_blocking(
            window,
            cx,
            move || {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or_default();
                let path = std::env::temp_dir().join(format!("rtylr-labels-{stamp}.html"));
                std::fs::write(&path, html).map(|_| path)
            },
            move |_, r, window, cx| match r {
                Ok(path) => {
                    notify::success(
                        window,
                        t_count(
                            "erp.barcodes.printing",
                            count,
                            &[("count", &count.to_string())],
                        ),
                        cx,
                    );
                    cx.open_with_system(&path);
                }
                Err(e) => {
                    log::error!("writing labels: {e}");
                    notify::error(window, t("erpErrors.generic"), cx);
                }
            },
        ));
    }

    fn render_picker(&self, products: &[Product], cx: &mut Context<Self>) -> AnyElement {
        if products.is_empty() {
            return widgets::empty_state(
                IconName::Package,
                t("erp.products.empty.title"),
                None,
                None,
                cx,
            )
            .into_any_element();
        }
        v_flex()
            .gap_1()
            .children(products.iter().map(|p| {
                let id = p.id.get();
                let on = self.selected.contains(&id);
                h_flex()
                    .id(SharedString::from(format!("pick-{id}")))
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(on, |r| r.bg(cx.theme().accent))
                    .hover(|s| s.bg(cx.theme().accent))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(id, cx)))
                    .child(
                        Checkbox::new(SharedString::from(format!("chk-{id}")))
                            .checked(on)
                            .accessibility_label(p.name.clone())
                            .on_click(
                                cx.listener(move |this, _: &bool, _, cx| this.toggle(id, cx)),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_xs()
                                    .font_medium()
                                    .truncate()
                                    .text_start(cx)
                                    .child(p.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .text_start(cx)
                                    .child(p.sku.clone()),
                            ),
                    )
            }))
            .into_any_element()
    }

    fn render_bars(code: &str) -> AnyElement {
        let Some(widths) = code128_widths(code) else {
            return div().h(px(40.)).into_any_element();
        };
        let total: u32 = widths.iter().map(|w| *w as u32).sum();
        let unit = 220.0 / total as f32;
        // Bars always run left to right, whatever the UI direction.
        div()
            .flex()
            .flex_row()
            .h(px(40.))
            .bg(gpui_kit::white())
            .children(widths.into_iter().enumerate().map(|(i, w)| {
                div()
                    .h_full()
                    .w(px(w as f32 * unit))
                    .when(i % 2 == 0, |d| d.bg(gpui_kit::black()))
            }))
            .into_any_element()
    }

    fn render_preview(&self, products: &[Product], cx: &mut Context<Self>) -> AnyElement {
        let chosen: Vec<&Product> = products
            .iter()
            .filter(|p| self.selected.contains(&p.id.get()))
            .collect();
        if chosen.is_empty() {
            let action = match products.first() {
                Some(first) => {
                    let id = first.id.get();
                    Button::new("select-first")
                        .outline()
                        .small()
                        .label(t("erp.barcodes.selectFirst"))
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle(id, cx)))
                }
                None => Button::new("go-products")
                    .outline()
                    .small()
                    .label(t("erp.barcodes.goToProducts"))
                    .on_click(|_, _, cx| navigate("/erp/products", cx)),
            };
            return widgets::card(cx)
                .child(widgets::empty_state(
                    IconName::Printer,
                    t("erp.barcodes.previewEmpty.title"),
                    Some(t("erp.barcodes.previewEmpty.description").into()),
                    Some(action.into_any_element()),
                    cx,
                ))
                .into_any_element();
        }
        let black = gpui_kit::black();
        let mut labels = vec![];
        for p in chosen {
            let code = label_code(p).to_string();
            let price = common::money(p.sale_price, cx);
            for _ in 0..self.copies_n {
                labels.push(
                    v_flex()
                        .w(px(240.))
                        .p_2()
                        .gap_1()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(gpui_kit::white())
                        .text_color(black)
                        .child(
                            div()
                                .text_xs()
                                .font_bold()
                                .truncate()
                                .text_start(cx)
                                .child(p.name.clone()),
                        )
                        .child(Self::render_bars(&code))
                        .child(div().text_xs().text_center().child(code.clone()))
                        .child(div().text_xs().text_start(cx).child(price.clone())),
                );
            }
        }
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_3()
            .items_start()
            .children(labels)
            .into_any_element()
    }
}

impl Render for BarcodesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.selected.len() * self.copies_n;
        let print_label = if total > 0 {
            format!("{} ({total})", t("erp.purchasing.print.button"))
        } else {
            t("erp.purchasing.print.button")
        };
        let actions = vec![
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .child(widgets::muted(t("erp.barcodes.copies"), cx))
                .child(common::sized(64., Input::new(&self.copies).small()))
                .into_any_element(),
            common::primary_button("print-labels", print_label, IconName::Printer)
                .on_click(cx.listener(|this, _, window, cx| this.print(window, cx)))
                .into_any_element(),
        ];
        let picker = self
            .products
            .ready()
            .cloned()
            .map(|p| self.render_picker(&p, cx));
        let picker = common::show(
            &self.products,
            picker,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        let preview = self
            .products
            .ready()
            .cloned()
            .map(|p| self.render_preview(&p, cx));
        widgets::page(
            "erp-barcodes",
            widgets::page_header(
                t("erpNav.titles.barcodes"),
                Some(t("erp.barcodes.subtitle").into()),
                actions,
                cx,
            ),
            h_flex()
                .flex_row_dir(cx)
                .items_start()
                .gap_4()
                .child(
                    widgets::card(cx)
                        .w(px(300.))
                        .flex_none()
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(cx.theme().muted_foreground)
                                .text_start(cx)
                                .child(t("erp.barcodes.products")),
                        )
                        .child(picker),
                )
                .child(div().flex_1().min_w_0().children(preview)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        code128_values, code128_widths, escape_html, labels_html, parse_copies, Label, PATTERNS,
    };

    #[test]
    fn encodes_start_data_checksum_and_stop() {
        // "A" = 33; checksum (104 + 33) % 103 = 34.
        assert_eq!(code128_values("A"), Some(vec![104, 33, 34, 106]));
        // Weighted by position: (104 + 17*1 + 18*2) % 103 = 54.
        assert_eq!(code128_values("12"), Some(vec![104, 17, 18, 54, 106]));
        assert_eq!(code128_values(""), None);
        assert_eq!(code128_values("é"), None);
    }

    #[test]
    fn every_symbol_is_eleven_modules_and_the_stop_thirteen() {
        assert!(PATTERNS[..106]
            .iter()
            .all(|p| p.bytes().map(|b| (b - b'0') as u32).sum::<u32>() == 11));
        let widths = code128_widths("SKU-1").unwrap();
        // start + 5 chars + checksum = 7 symbols of 11, plus a 13-module stop.
        assert_eq!(widths.iter().map(|w| *w as u32).sum::<u32>(), 7 * 11 + 13);
    }

    #[test]
    fn copies_default_to_one() {
        assert_eq!(parse_copies(""), 1);
        assert_eq!(parse_copies("0"), 1);
        assert_eq!(parse_copies("3"), 3);
    }

    #[test]
    fn printed_labels_are_escaped_and_repeated() {
        let html = labels_html(
            &[Label {
                name: "<b>".into(),
                code: "X1".into(),
                price: "$1".into(),
            }],
            2,
            false,
        );
        assert_eq!(html.matches(r#"class="label""#).count(), 2);
        assert!(html.contains(&escape_html("<b>")));
        assert!(!html.contains("<b>"));
    }
}
