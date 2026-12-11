//! Small widgets the CRM screens share. Candidates for promotion to
//! `rtylr_ui::widgets` (listed in the port report).

use crate::tiers::Tier;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState, Textarea, TextareaState},
    select::{Select, SelectEvent, SelectItem, SelectState},
    Icon, IndexPath, WindowExt as _,
};
use rtylr_ui::prelude::*;

/// One option of a [`Select`]: a value and its label.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub value: String,
    pub title: SharedString,
}

impl Choice {
    pub fn new(value: impl Into<String>, title: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            title: title.into(),
        }
    }
}

impl SelectItem for Choice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.title.clone()
    }
    fn value(&self) -> &String {
        &self.value
    }
}

pub type ChoiceState = Entity<SelectState<Vec<Choice>>>;

pub fn choice_state<V: 'static>(
    choices: Vec<Choice>,
    selected: &str,
    window: &mut Window,
    cx: &mut Context<V>,
) -> ChoiceState {
    let ix = choices
        .iter()
        .position(|c| c.value == selected)
        .map(IndexPath::new);
    cx.new(|cx| SelectState::new(choices, ix, window, cx))
}

/// Calls `f` with the chosen value (empty when cleared).
pub fn on_choice<V: 'static>(
    state: &ChoiceState,
    window: &mut Window,
    cx: &mut Context<V>,
    f: impl Fn(&mut V, String, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    cx.subscribe_in(
        state,
        window,
        move |view, _, ev: &SelectEvent<Vec<Choice>>, window, cx| {
            let SelectEvent::Confirm(value) = ev;
            f(view, value.clone().unwrap_or_default(), window, cx);
        },
    )
}

pub fn choice_value(state: &ChoiceState, cx: &App) -> String {
    state.read(cx).selected_value().cloned().unwrap_or_default()
}

pub fn set_choices(
    state: &ChoiceState,
    choices: Vec<Choice>,
    selected: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let selected = selected.to_string();
    state.update(cx, |s, cx| {
        s.set_items(choices, window, cx);
        s.set_selected_value(&selected, window, cx);
    });
}

pub fn select(state: &ChoiceState, placeholder: impl Into<SharedString>) -> Select<Vec<Choice>> {
    Select::new(state).small().placeholder(placeholder)
}

pub fn input<V: 'static>(
    placeholder: impl Into<SharedString>,
    value: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<InputState> {
    let placeholder = placeholder.into();
    let value = value.into();
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

pub fn textarea<V: 'static>(
    placeholder: impl Into<SharedString>,
    value: impl Into<SharedString>,
    rows: usize,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<TextareaState> {
    let placeholder = placeholder.into();
    let value = value.into();
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .rows(rows)
            .placeholder(placeholder)
            .default_value(value)
    })
}

/// Trimmed text of an input.
pub fn text(state: &Entity<InputState>, cx: &App) -> String {
    state.read(cx).value().trim().to_string()
}

pub fn area_text(state: &Entity<TextareaState>, cx: &App) -> String {
    state.read(cx).value().trim().to_string()
}

pub fn set_text(
    state: &Entity<InputState>,
    value: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    let value: SharedString = value.into();
    state.update(cx, |s, cx| s.set_value(value, window, cx));
}

pub fn text_field(state: &Entity<InputState>) -> Input {
    Input::new(state).small()
}

pub fn area_field(state: &Entity<TextareaState>) -> Textarea {
    Textarea::new(state)
}

/// A row of toggle buttons where one is active, like the web's segmented
/// filters. `on_pick` gets the picked index.
pub fn segmented(
    id: &str,
    labels: Vec<SharedString>,
    active: usize,
    on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let on_pick = std::rc::Rc::new(on_pick);
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_1()
        .children(labels.into_iter().enumerate().map(|(ix, label)| {
            let on_pick = on_pick.clone();
            Button::new(SharedString::from(format!("{id}-{ix}")))
                .small()
                .label(label)
                .when(ix == active, |b| b.primary())
                .when(ix != active, |b| b.ghost())
                .on_click(move |_, window, cx| on_pick(ix, window, cx))
        }))
}

pub fn tier_badge(tier: Tier) -> AnyElement {
    let color = tier.color();
    div()
        .px_1p5()
        .rounded_sm()
        .text_xs()
        .font_medium()
        .bg(color.opacity(0.15))
        .text_color(color)
        .child(tier.name())
        .into_any_element()
}

pub fn initials(name: &str) -> String {
    let s: String = name
        .split_whitespace()
        .take(2)
        .filter_map(|p| p.chars().next())
        .flat_map(char::to_uppercase)
        .collect();
    if s.is_empty() {
        "?".into()
    } else {
        s
    }
}

pub fn avatar(initials: impl Into<SharedString>, color: Hsla, size: f32) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(color.opacity(0.18))
        .text_color(color)
        .text_xs()
        .font_semibold()
        .child(initials.into())
        .into_any_element()
}

pub fn tag_chip(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px_2()
        .py_0p5()
        .rounded_md()
        .text_xs()
        .bg(cx.theme().secondary)
        .text_color(cx.theme().secondary_foreground)
        .child(label.into())
}

/// A stat tile that opens the list it counts.
type ClickHandler = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

pub fn link_tile(
    id: &str,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    hint: Option<SharedString>,
    warning: bool,
    on_click: Option<ClickHandler>,
    cx: &App,
) -> Stateful<Div> {
    let tile = widgets::stat_tile(label, value, hint, cx).id(SharedString::from(id.to_string()));
    let tile = if warning {
        tile.border_color(cx.theme().warning)
    } else {
        tile
    };
    match on_click {
        Some(f) => tile
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().accent))
            .on_click(move |_, window, cx| f(window, cx)),
        None => tile,
    }
}

/// "Showing 50 of 800" with a load-more button.
pub fn list_footer(
    shown: usize,
    total: Option<i64>,
    has_more: bool,
    loading: bool,
    on_more: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let shown_s = format::number(shown as f64, 0);
    let label = match total {
        Some(t) => t_args(
            "crmSales.common.showingOf",
            &[("shown", &shown_s), ("total", &format::number(t as f64, 0))],
        ),
        None => t_args("crmSales.common.showing", &[("shown", &shown_s)]),
    };
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .items_center()
        .py_2()
        .child(widgets::muted(label, cx))
        .when(has_more, |this| {
            this.child(
                Button::new("load-more")
                    .outline()
                    .small()
                    .loading(loading)
                    .label(if loading {
                        t("crmSales.common.loading")
                    } else {
                        t("crmSales.common.loadMore")
                    })
                    .on_click(on_more),
            )
        })
}

/// A dialog whose body is a view entity, so its form state survives the
/// dialog layer rebuilding. The view closes it with `window.close_dialog`.
pub fn open_view_dialog(
    window: &mut Window,
    cx: &mut App,
    title: impl Into<SharedString>,
    width: f32,
    view: AnyView,
) {
    let title: SharedString = title.into();
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.title(title.clone()).w(px(width)).child(view.clone())
    });
}

pub fn close_dialog(window: &mut Window, cx: &mut App) {
    window.close_dialog(cx);
}

/// Footer with cancel and a primary action, for dialog views.
pub fn dialog_actions(
    saving: bool,
    ok_label: impl Into<SharedString>,
    destructive: bool,
    on_ok: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_end()
        .gap_2()
        .pt_2()
        .child(
            Button::new("dialog-cancel")
                .ghost()
                .label(t("common.cancel"))
                .on_click(|_, window, cx| window.close_dialog(cx)),
        )
        .child(
            Button::new("dialog-ok")
                .when(destructive, |b| b.danger())
                .when(!destructive, |b| b.primary())
                .loading(saving)
                .disabled(saving)
                .label(ok_label)
                .on_click(on_ok),
        )
}

/// Back link above a detail page.
pub fn back_link(label: impl Into<SharedString>, to: &'static str, cx: &App) -> Button {
    let rtl = rtylr_core::i18n::language().is_rtl();
    let _ = cx;
    Button::new("back-link")
        .ghost()
        .small()
        .icon(Icon::new(if rtl {
            IconName::ChevronRight
        } else {
            IconName::ChevronLeft
        }))
        .label(label)
        .on_click(move |_, _, cx| navigate(to, cx))
}

/// A page not yet available on desktop; points to the web Portal.
pub struct Placeholder {
    title: SharedString,
}

impl Render for Placeholder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::page(
            "crm-placeholder",
            widgets::page_header(self.title.clone(), None, vec![], cx),
            widgets::empty_state(
                IconName::Globe,
                t("desktop.shell.notOnDesktopTitle"),
                Some(t("desktop.shell.notOnDesktopBody").into()),
                None,
                cx,
            ),
        )
    }
}

pub fn placeholder(title_key: &str, cx: &mut App) -> AnyView {
    let title: SharedString = t(title_key).into();
    cx.new(|_| Placeholder { title }).into()
}

/// Number with the locale's grouping, no decimals.
pub fn count(n: i64) -> String {
    format::number(n as f64, 0)
}

/// Percentage of `part` in `whole`, rounded; `None` when nothing to divide.
pub fn percent_of(part: i64, whole: i64) -> Option<i64> {
    (whole > 0).then(|| ((part as f64 * 100.0) / whole as f64).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::{initials, percent_of};

    #[test]
    fn initials_and_percentages() {
        assert_eq!(initials("ada  lovelace king"), "AL");
        assert_eq!(initials("  "), "?");
        assert_eq!(percent_of(1, 3), Some(33));
        assert_eq!(percent_of(1, 0), None);
    }
}
