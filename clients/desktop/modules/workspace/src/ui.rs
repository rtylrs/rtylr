//! Small building blocks this crate needs that `rtylr_ui::widgets` does not
//! have yet (segmented choices, pagination, redirects, web hand-off).

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{InputState, TextareaState},
    Icon,
};
use rtylr_ui::prelude::*;

pub const PORTAL_URL: &str = "https://portal.rtylr.com";

/// The web Portal URL for `path`, for flows that stay in the browser.
pub fn portal_url(path: &str) -> String {
    format!("{PORTAL_URL}{path}")
}

pub fn input(
    window: &mut Window,
    cx: &mut App,
    placeholder: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> Entity<InputState> {
    let placeholder = placeholder.into();
    let value = value.into();
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

pub fn secret_input(
    window: &mut Window,
    cx: &mut App,
    placeholder: impl Into<SharedString>,
) -> Entity<InputState> {
    let placeholder = placeholder.into();
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .masked(true)
    })
}

pub fn textarea(
    window: &mut Window,
    cx: &mut App,
    placeholder: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> Entity<TextareaState> {
    let placeholder = placeholder.into();
    let value = value.into();
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(3, 12)
            .placeholder(placeholder)
            .default_value(value)
    })
}

pub fn area_value(input: &Entity<TextareaState>, cx: &App) -> String {
    input.read(cx).value().trim().to_string()
}

pub fn value(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().trim().to_string()
}

pub fn set_value(
    input: &Entity<InputState>,
    text: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    let text: SharedString = text.into();
    input.update(cx, |s, cx| s.set_value(text, window, cx));
}

/// A row of toggle buttons for a small set of exclusive options.
pub fn choices<T: Clone + PartialEq + 'static>(
    id: &str,
    options: Vec<(T, String)>,
    selected: &T,
    on_select: impl Fn(T, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let on_select = std::rc::Rc::new(on_select);
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_1()
        .children(options.into_iter().enumerate().map(|(ix, (value, label))| {
            let active = &value == selected;
            let on_select = on_select.clone();
            Button::new(SharedString::from(format!("{id}-{ix}")))
                .small()
                .label(label)
                .selected(active)
                .when(active, |b| b.primary())
                .when(!active, |b| b.outline())
                .on_click(move |_, window, cx| on_select(value.clone(), window, cx))
        }))
}

/// Previous / next for client-side paging; `page` is zero-based.
pub fn pager(
    id: &str,
    summary: String,
    page: usize,
    pages: usize,
    on_page: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let on_page = std::rc::Rc::new(on_page);
    let prev = on_page.clone();
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .items_center()
        .gap_2()
        .child(widgets::muted(summary, cx))
        .child(
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .child(
                    Button::new(SharedString::from(format!("{id}-prev")))
                        .outline()
                        .small()
                        .label(t("common.pagination.previous"))
                        .disabled(page == 0)
                        .on_click(move |_, w, cx| prev(page.saturating_sub(1), w, cx)),
                )
                .child(
                    Button::new(SharedString::from(format!("{id}-next")))
                        .outline()
                        .small()
                        .label(t("common.pagination.next"))
                        .disabled(page + 1 >= pages)
                        .on_click(move |_, w, cx| on_page(page + 1, w, cx)),
                ),
        )
}

/// The capped-width column most forms and detail screens use.
pub fn column(cx: &App) -> Div {
    widgets::readable(880., cx)
}

pub fn page_count(len: usize, per_page: usize) -> usize {
    len.div_ceil(per_page.max(1)).max(1)
}

pub fn initial(name: &str) -> String {
    name.trim()
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

pub fn avatar(name: &str, cx: &App) -> Div {
    div()
        .flex_none()
        .size_8()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(cx.theme().secondary)
        .text_sm()
        .font_semibold()
        .child(initial(name))
}

/// Back button whose chevron follows the reading direction.
pub fn back_button(id: &str, label: String, path: &'static str) -> Button {
    let rtl = rtylr_core::i18n::language().is_rtl();
    Button::new(SharedString::from(id.to_string()))
        .ghost()
        .small()
        .icon(Icon::new(if rtl {
            IconName::ChevronRight
        } else {
            IconName::ChevronLeft
        }))
        .label(label)
        .on_click(move |_, _, cx| navigate(path, cx))
}

pub fn open_web_button(id: &str, label: String, path: String) -> Button {
    Button::new(SharedString::from(id.to_string()))
        .outline()
        .icon(Icon::new(IconName::ExternalLink))
        .label(label)
        .on_click(move |_, _, cx| cx.open_url(&portal_url(&path)))
}

/// Replaces the current route, as the web's `<Navigate replace>` does.
pub struct Redirect;

impl Redirect {
    pub fn build(to: &'static str, cx: &mut App) -> AnyView {
        cx.defer(move |cx| router::replace(to, cx));
        cx.new(|_| Redirect).into()
    }
}

impl Render for Redirect {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// A screen that stays in the web Portal (browser-only flows).
pub struct WebHandoff {
    title: String,
    body: String,
    path: String,
}

impl WebHandoff {
    pub fn build(title: String, body: String, path: &str, cx: &mut App) -> AnyView {
        let path = path.to_string();
        cx.new(|_| WebHandoff { title, body, path }).into()
    }
}

impl Render for WebHandoff {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::page(
            "web-handoff",
            widgets::page_header(self.title.clone(), None, vec![], cx),
            widgets::empty_state(
                IconName::ExternalLink,
                t("desktop.shell.notOnDesktopTitle"),
                Some(self.body.clone().into()),
                Some(
                    open_web_button(
                        "open-web",
                        t("desktop.actions.openInBrowser"),
                        self.path.clone(),
                    )
                    .into_any_element(),
                ),
                cx,
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{initial, page_count};

    #[test]
    fn paging_and_initials() {
        assert_eq!(page_count(0, 10), 1);
        assert_eq!(page_count(21, 10), 3);
        assert_eq!(initial("  émile"), "É");
        assert_eq!(initial(""), "?");
    }
}
