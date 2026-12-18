//! Insights building blocks: KPI cards with their deltas, section cards that
//! render a `Loadable`, list rows and progress bars.

use crate::data;
use gpui_kit::component::{button::Button, Icon};
use rtylr_api::contracts::insights::setting::v1::SettingServiceClient;
use rtylr_ui::prelude::*;

type Retry = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A KPI card: label and icon, the figure, then optional detail and delta.
pub fn kpi(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    icon: IconName,
    detail: Option<String>,
    delta: Option<f64>,
    cx: &App,
) -> Div {
    widgets::card(cx)
        .min_w(px(200.))
        .flex_1()
        .gap_1()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_medium()
                        .text_color(cx.theme().muted_foreground)
                        .text_start(cx)
                        .child(label.into()),
                )
                .child(
                    div()
                        .size_7()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .bg(cx.theme().accent)
                        .child(
                            Icon::new(icon)
                                .size_3p5()
                                .text_color(cx.theme().accent_foreground),
                        ),
                ),
        )
        .child(
            div()
                .text_2xl()
                .font_bold()
                .truncate()
                .text_start(cx)
                .child(value.into()),
        )
        .when_some(detail, |this, d| {
            this.child(widgets::muted(d, cx).text_xs())
        })
        .when_some(delta, |this, d| {
            this.child(delta_line(d, "insights.dashboard.vsPrior", cx))
        })
}

/// `↗ +5.0% vs prior`, green up, red down, muted when flat.
pub fn delta_line(delta: f64, suffix_key: &str, cx: &App) -> impl IntoElement {
    let color = if delta > 0.0 {
        cx.theme().success
    } else if delta < 0.0 {
        cx.theme().danger
    } else {
        cx.theme().muted_foreground
    };
    h_flex()
        .flex_row_dir(cx)
        .gap_1()
        .text_xs()
        .text_color(color)
        .when(delta > 0.0, |d| {
            d.child(Icon::new(IconName::ArrowUpRight).size_3())
        })
        .when(delta < 0.0, |d| {
            d.child(Icon::new(IconName::ArrowDownRight).size_3())
        })
        .child(format!("{} {}", data::signed_percent(delta), t(suffix_key)))
}

/// A responsive grid of KPI cards.
pub fn grid(cards: Vec<Div>, cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_4()
        .w_full()
        .children(cards)
}

pub fn section(title: impl Into<SharedString>, body: impl IntoElement, cx: &App) -> Div {
    widgets::card(cx)
        .w_full()
        .child(widgets::section_title(title, cx))
        .child(body)
}

/// One `label … value` row inside a section.
pub fn row(label: impl Into<SharedString>, value: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .gap_3()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(cx.theme().muted)
        .text_sm()
        .child(div().flex_1().truncate().text_start(cx).child(label.into()))
        .child(value)
}

pub fn progress_bar(pct: u32, cx: &App) -> Div {
    div()
        .w_full()
        .h(px(6.))
        .rounded_full()
        .bg(cx.theme().border)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(cx.theme().primary)
                .w(relative(pct as f32 / 100.)),
        )
}

/// An empty section with the web's refresh action.
pub fn empty(
    icon: IconName,
    title_key: &str,
    desc_key: &str,
    retry: Retry,
    cx: &App,
) -> AnyElement {
    widgets::empty_state(
        icon,
        t(title_key),
        Some(t(desc_key).into()),
        Some(
            Button::new(SharedString::from(format!("refresh-{title_key}")))
                .outline()
                .small()
                .icon(IconName::RefreshCw)
                .label(t("common.refresh"))
                .on_click(retry)
                .into_any_element(),
        ),
        cx,
    )
    .into_any_element()
}

/// A section's state: spinner, error with retry, the empty state when
/// `is_empty`, otherwise `ready`.
pub fn list_state<T>(
    state: &Loadable<T>,
    retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    is_empty: impl FnOnce(&T) -> bool,
    empty_state: (IconName, &str, &str),
    ready: impl FnOnce(&T) -> AnyElement,
    cx: &App,
) -> AnyElement {
    let retry = std::rc::Rc::new(retry);
    match state {
        Loadable::Ready(v) if is_empty(v) => empty(
            empty_state.0,
            empty_state.1,
            empty_state.2,
            Box::new(move |e, w, cx| retry(e, w, cx)),
            cx,
        ),
        _ => widgets::loadable(state, move |e, w, cx| retry(e, w, cx), ready, cx),
    }
}

/// Fetches the Insights default currency; the web falls back to USD too.
pub fn load_currency<V: 'static>(
    cx: &mut Context<V>,
    set: impl FnOnce(&mut V, String) + 'static,
) -> Task<()> {
    spawn_api(
        cx,
        |c| SettingServiceClient(c).get_insights_settings(),
        move |view, res, _| {
            let currency = res
                .ok()
                .map(|r| r.settings.currency)
                .filter(|c| !c.trim().is_empty())
                .unwrap_or_else(|| "USD".into());
            set(view, currency);
        },
    )
}
