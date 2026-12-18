//! Page-level building blocks shared by every module, so screens look and
//! behave consistently (including in RTL) without each crate restyling them.

use crate::load::{error_message, Loadable};
use gpui_kit::base::{LogicalStyledExt as _, StyledExt as _};
use gpui_kit::component::{
    button::Button, h_flex, spinner::Spinner, tag::Tag, v_flex, ActiveTheme as _, Icon,
    Sizable as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rtylr_api::ApiError;
use rtylr_core::t;

pub use gpui_kit::assets::IconName;

/// Title row with optional subtitle and trailing actions.
pub fn page_header(
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    actions: Vec<AnyElement>,
    cx: &App,
) -> impl IntoElement {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .items_start()
        .justify_between()
        .gap_4()
        .child(
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xl()
                        .font_semibold()
                        .text_start(cx)
                        .child(title.into()),
                )
                .when_some(subtitle, |this, s| {
                    this.child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .text_start(cx)
                            .child(s),
                    )
                }),
        )
        .child(h_flex().flex_row_dir(cx).gap_2().children(actions))
}

/// Scrollable page body with standard padding.
pub fn page(
    id: impl Into<ElementId>,
    header: impl IntoElement,
    body: impl IntoElement,
) -> Stateful<Div> {
    v_flex()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .p_6()
        .gap_5()
        .child(header)
        .child(body)
}

pub fn card(cx: &App) -> Div {
    v_flex()
        .gap_3()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
}

pub fn section_title(text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    div()
        .text_base()
        .font_semibold()
        .text_start(cx)
        .child(text.into())
}

pub fn stat_tile(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    hint: Option<SharedString>,
    cx: &App,
) -> Div {
    card(cx)
        .min_w(px(180.))
        .flex_1()
        .gap_1()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .text_start(cx)
                .child(label.into()),
        )
        .child(
            div()
                .text_2xl()
                .font_semibold()
                .text_start(cx)
                .child(value.into()),
        )
        .when_some(hint, |this, h| {
            this.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .text_start(cx)
                    .child(h),
            )
        })
}

/// A responsive row of tiles that wraps on narrow windows.
pub fn tile_row(tiles: Vec<Div>, cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_3()
        .children(tiles)
}

pub fn key_value(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .gap_4()
        .py_1()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label.into()),
        )
        .child(div().text_sm().text_end(cx).child(value.into()))
}

pub fn loading_state(cx: &App) -> impl IntoElement {
    h_flex()
        .w_full()
        .py_10()
        .justify_center()
        .gap_2()
        .text_color(cx.theme().muted_foreground)
        .child(Spinner::new())
        .child(t("common.loading"))
}

pub fn empty_state(
    icon: IconName,
    title: impl Into<SharedString>,
    body: Option<SharedString>,
    action: Option<AnyElement>,
    cx: &App,
) -> impl IntoElement {
    v_flex()
        .w_full()
        .py_10()
        .items_center()
        .gap_2()
        .child(
            Icon::new(icon)
                .size_8()
                .text_color(cx.theme().muted_foreground),
        )
        .child(div().font_semibold().child(title.into()))
        .when_some(body, |this, b| {
            this.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(b),
            )
        })
        .children(action)
}

/// A failed load, with the server's message and a retry.
pub fn error_state(
    error: &ApiError,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    v_flex()
        .w_full()
        .py_10()
        .items_center()
        .gap_3()
        .child(
            Icon::new(IconName::CircleAlert)
                .size_8()
                .text_color(cx.theme().danger),
        )
        .child(
            div()
                .text_sm()
                .text_center()
                .max_w(px(480.))
                .child(error_message(error)),
        )
        .child(
            Button::new("retry")
                .outline()
                .small()
                .label(t("desktop.actions.retry"))
                .on_click(on_retry),
        )
}

/// Renders a `Loadable`: spinner, error with retry, or `ready`.
pub fn loadable<T>(
    state: &Loadable<T>,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ready: impl FnOnce(&T) -> AnyElement,
    cx: &App,
) -> AnyElement {
    match state {
        Loadable::Idle | Loadable::Loading => loading_state(cx).into_any_element(),
        Loadable::Failed(e) => error_state(e, on_retry, cx).into_any_element(),
        Loadable::Ready(t) => ready(t),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

pub fn status_tag(text: impl Into<SharedString>, tone: Tone) -> Tag {
    let tag = match tone {
        Tone::Neutral => Tag::secondary(),
        Tone::Info => Tag::info(),
        Tone::Success => Tag::success(),
        Tone::Warning => Tag::warning(),
        Tone::Danger => Tag::danger(),
    };
    tag.small().child(text.into())
}

/// Label, control and an optional validation message.
pub fn field(
    label: impl Into<SharedString>,
    control: impl IntoElement,
    error: Option<SharedString>,
    cx: &App,
) -> impl IntoElement {
    v_flex()
        .w_full()
        .gap_1()
        .child(
            div()
                .text_sm()
                .font_medium()
                .text_start(cx)
                .child(label.into()),
        )
        .child(control)
        .when_some(error, |this, e| {
            this.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .text_start(cx)
                    .child(e),
            )
        })
}

/// Like [`field`] with neutral help text under the control.
pub fn field_hint(
    label: impl Into<SharedString>,
    control: impl IntoElement,
    hint: impl Into<SharedString>,
    cx: &App,
) -> impl IntoElement {
    v_flex()
        .w_full()
        .gap_1()
        .child(
            div()
                .text_sm()
                .font_medium()
                .text_start(cx)
                .child(label.into()),
        )
        .child(control)
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .text_start(cx)
                .child(hint.into()),
        )
}

/// A column capped at `max` that hugs the start edge in both directions,
/// for forms and detail cards that shouldn't stretch across wide windows.
pub fn readable(max: f32, cx: &App) -> Div {
    let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
    v_flex()
        .w_full()
        .max_w(px(max))
        .gap_4()
        .when(rtl, |d| d.ml_auto())
}

pub fn toolbar(children: Vec<AnyElement>, cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .flex_wrap()
        .items_center()
        .gap_2()
        .children(children)
}

pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .text_start(cx)
        .child(text.into())
}

pub fn inline_error(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(cx.theme().danger)
        .text_sm()
        .text_color(cx.theme().danger)
        .text_start(cx)
        .child(text.into())
}

pub fn indent(cx: &App) -> Div {
    div().ps(px(16.), cx)
}
