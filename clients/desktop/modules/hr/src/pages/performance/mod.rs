//! Reviews, 1-on-1s, review cycles, the self-review and goals, plus small
//! form widgets the lifecycle screens reuse.

mod cycles;
mod reviews;

use crate::config::gated;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{
    calendar::Date,
    date_picker::{DatePicker, DatePickerState},
};
use rtylr_ui::prelude::*;

pub fn reviews(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| reviews::Reviews::new(window, cx)).into()
    })
}

pub fn review_new(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| reviews::ReviewNew::new(window, cx)).into()
    })
}

pub fn one_on_ones(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| reviews::OneOnOnes::new(window, cx)).into()
    })
}

pub fn performance(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| cycles::Cycles::new(window, cx)).into()
    })
}

pub fn cycle_detail(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |m, window, cx| {
        let id = m.id("id").unwrap_or(0);
        cx.new(|cx| cycles::CycleDetail::new(id, window, cx)).into()
    })
}

pub fn my_review(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| cycles::MyReview::new(window, cx)).into()
    })
}

pub fn goals(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| cycles::Goals::new(window, cx)).into()
    })
}

// ---- Shared form widgets ------------------------------------------------------

pub(crate) fn date_picker(window: &mut Window, cx: &mut App) -> Entity<DatePickerState> {
    cx.new(|cx| DatePickerState::new(window, cx))
}

/// `YYYY-MM-DD` of a single-date picker, if one is chosen.
pub(crate) fn picked_date(state: &Entity<DatePickerState>, cx: &App) -> Option<String> {
    match state.read(cx).date() {
        Date::Single(Some(d)) => Some(d.to_string()),
        _ => None,
    }
}

pub(crate) fn date_field(
    label: impl Into<SharedString>,
    state: &Entity<DatePickerState>,
    error: Option<SharedString>,
    cx: &App,
) -> AnyElement {
    widgets::field(label, DatePicker::new(state).cleanable(true), error, cx).into_any_element()
}

/// Five read-only stars, `value` of them filled.
pub(crate) fn stars(value: f64, cx: &App) -> AnyElement {
    let filled = value.round().clamp(0.0, 5.0) as usize;
    h_flex()
        .flex_row_dir(cx)
        .gap_0p5()
        .children((0..5).map(|i| {
            let on = i < filled;
            gpui_kit::component::Icon::new(IconName::Star)
                .size_4()
                .text_color(if on {
                    cx.theme().warning
                } else {
                    cx.theme().muted_foreground
                })
        }))
        .into_any_element()
}

/// Clickable 1–5 star rating.
pub(crate) fn star_input<V: 'static>(
    id: &'static str,
    value: u8,
    cx: &mut Context<V>,
    set: impl Fn(&mut V, u8) + Clone + 'static,
) -> AnyElement {
    use gpui_kit::component::button::Button;
    h_flex()
        .flex_row_dir(cx)
        .gap_0p5()
        .children((1..=5u8).map(|n| {
            let set = set.clone();
            let on = n <= value;
            Button::new(SharedString::from(format!("{id}-{n}")))
                .ghost()
                .xsmall()
                .icon(
                    gpui_kit::component::Icon::new(IconName::Star).text_color(if on {
                        cx.theme().warning
                    } else {
                        cx.theme().muted_foreground
                    }),
                )
                .accessibility_label(format!("{n}/5"))
                .on_click(cx.listener(move |v, _, _, cx| {
                    set(v, n);
                    cx.notify();
                }))
        }))
        .into_any_element()
}

/// A responsive grid of fixed-width cards.
pub(crate) fn card_grid(cards: Vec<AnyElement>, cx: &App) -> AnyElement {
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .items_start()
        .gap_3()
        .children(cards)
        .into_any_element()
}
