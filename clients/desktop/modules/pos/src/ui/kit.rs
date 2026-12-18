//! Register-sized building blocks: big touch targets, a keypad, segmented
//! choices, inputs and the permission notice. Candidates for `crates/ui`.

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
};
use rtylr_ui::prelude::*;

pub fn input(window: &mut Window, cx: &mut App, placeholder: impl Into<SharedString>) -> Entity<InputState> {
    let p = placeholder.into();
    cx.new(|cx| InputState::new(window, cx).placeholder(p))
}

pub fn input_with(window: &mut Window, cx: &mut App, value: impl Into<SharedString>) -> Entity<InputState> {
    let v = value.into();
    cx.new(|cx| InputState::new(window, cx).default_value(v))
}

pub fn text(state: &Entity<InputState>, cx: &App) -> String {
    state.read(cx).value().trim().to_string()
}

pub fn set_text(state: &Entity<InputState>, value: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    let v: SharedString = value.into();
    state.update(cx, |s, cx| s.set_value(v, window, cx));
}

/// Decimal separator for typed amounts in the current language.
pub fn decimal_sep() -> char {
    if rtylr_core::i18n::language() == rtylr_core::Language::Fr {
        ','
    } else {
        '.'
    }
}

pub fn amount(state: &Entity<InputState>, cx: &App) -> Option<f64> {
    crate::model::parse_amount(&text(state, cx), decimal_sep())
}

pub fn amount_text(v: f64) -> String {
    let s = format!("{v:.2}");
    if decimal_sep() == ',' {
        s.replace('.', ",")
    } else {
        s
    }
}

/// Runs `f` on every edit.
pub fn on_change<V: 'static>(
    state: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<V>,
    f: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    cx.subscribe_in(state, window, move |v, _, e: &InputEvent, w, cx| {
        if matches!(e, InputEvent::Change) {
            f(v, w, cx);
            cx.notify();
        }
    })
}

/// Runs `f` when Enter is pressed in the input.
pub fn on_enter<V: 'static>(
    state: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<V>,
    f: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    cx.subscribe_in(state, window, move |v, _, e: &InputEvent, w, cx| {
        if matches!(e, InputEvent::PressEnter { .. }) {
            f(v, w, cx);
        }
    })
}

pub fn field(label: impl Into<SharedString>, state: &Entity<InputState>, cx: &App) -> AnyElement {
    widgets::field(label, Input::new(state).large(), None, cx).into_any_element()
}

/// A full-width primary action sized for a finger.
pub fn big_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).primary().large().w_full().h(px(56.)).label(label.into())
}

pub fn action_button(id: impl Into<ElementId>, label: impl Into<SharedString>, icon: IconName) -> Button {
    Button::new(id).outline().large().h(px(48.)).icon(icon).label(label.into())
}

/// A row of toggle buttons; `on_pick` gets the chosen value.
pub fn segmented<V: 'static, T: Clone + PartialEq + 'static>(
    id: &str,
    options: Vec<(T, SharedString)>,
    selected: &T,
    cx: &mut Context<V>,
    on_pick: impl Fn(&mut V, T, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_2()
        .children(options.into_iter().enumerate().map(|(ix, (value, label))| {
            let active = value == *selected;
            let cb = on_pick.clone();
            Button::new(SharedString::from(format!("{id}-{ix}")))
                .large()
                .h(px(44.))
                .label(label)
                .selected(active)
                .when(active, |b| b.primary())
                .when(!active, |b| b.outline())
                .on_click(cx.listener(move |v, _, w, cx| cb(v, value.clone(), w, cx)))
        }))
        .into_any_element()
}

/// 3×4 digit keypad (`⌫` deletes; `.` optional for amounts).
pub fn keypad<V: 'static>(
    id: &str,
    with_decimal: bool,
    cx: &mut Context<V>,
    on_key: impl Fn(&mut V, KeypadKey, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let rows: [[&str; 3]; 4] = [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"], [if with_decimal { "." } else { "C" }, "0", "⌫"]];
    v_flex()
        .gap_2()
        .children(rows.iter().enumerate().map(|(r, row)| {
            h_flex().gap_2().children(row.iter().enumerate().map(|(c, k)| {
                let key = match *k {
                    "⌫" => KeypadKey::Back,
                    "C" => KeypadKey::Clear,
                    "." => KeypadKey::Decimal,
                    d => KeypadKey::Digit(d.chars().next().unwrap_or('0')),
                };
                let cb = on_key.clone();
                Button::new(SharedString::from(format!("{id}-{r}-{c}")))
                    .outline()
                    .large()
                    .w(px(84.))
                    .h(px(64.))
                    .text_xl()
                    .label(if *k == "." { decimal_sep().to_string() } else { k.to_string() })
                    .on_click(cx.listener(move |v, _, w, cx| cb(v, key, w, cx)))
            }))
        }))
        .into_any_element()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeypadKey {
    Digit(char),
    Decimal,
    Back,
    Clear,
}

/// Applies a keypad key to an input's text.
pub fn apply_key(state: &Entity<InputState>, key: KeypadKey, window: &mut Window, cx: &mut App) {
    let mut s = state.read(cx).value().to_string();
    match key {
        KeypadKey::Digit(d) => s.push(d),
        KeypadKey::Decimal => {
            if !s.contains(decimal_sep()) {
                s.push(decimal_sep())
            }
        }
        KeypadKey::Back => {
            s.pop();
        }
        KeypadKey::Clear => s.clear(),
    }
    set_text(state, s, window, cx);
}

/// A clickable card, for tiles and list rows.
pub fn tile(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    v_flex()
        .id(id)
        .p_3()
        .gap_1()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .cursor_pointer()
        .hover(|s| s.bg(cx.theme().accent))
}

pub fn row(cx: &App) -> Div {
    h_flex().flex_row_dir(cx).w_full().items_center().gap_2()
}

pub fn spacer() -> Div {
    div().flex_1()
}

pub fn title(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_xl().font_semibold().text_start(cx).child(text.into())
}

pub fn amount_line(label: impl Into<SharedString>, value: impl Into<SharedString>, strong: bool, cx: &App) -> Div {
    row(cx)
        .justify_between()
        .when(strong, |d| d.text_lg().font_semibold())
        .when(!strong, |d| d.text_sm().text_color(cx.theme().muted_foreground))
        .child(div().child(label.into()))
        .child(div().text_end(cx).child(value.into()))
}

pub fn scroll_body(id: impl Into<ElementId>) -> Stateful<Div> {
    v_flex().id(id).size_full().overflow_y_scroll().p_5().gap_4()
}

/// "You don't have permission to …" with a switch-operator action.
pub fn denied(action_key: &str, cx: &App) -> AnyElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .child(Icon::new(IconName::ShieldCheck).size_8().text_color(cx.theme().muted_foreground))
        .child(div().max_w(px(460.)).text_center().child(t_args("desktopPos.denied.body", &[("action", &t(action_key))])))
        .child(
            Button::new("switch-operator")
                .primary()
                .large()
                .label(t("desktopPos.denied.switch"))
                .on_click(|_, _, cx| {
                    let p = crate::state::pos(cx);
                    p.update(cx, |p, cx| p.sign_out(cx));
                    navigate("/pos", cx);
                }),
        )
        .into_any_element()
}

pub fn back_button(id: &'static str, to: &'static str) -> Button {
    let icon = if rtylr_core::i18n::language().is_rtl() { IconName::ArrowRight } else { IconName::ArrowLeft };
    Button::new(id).ghost().icon(icon).label(t("common.back")).on_click(move |_, _, cx| navigate(to, cx))
}

/// Screen header: title, optional subtitle and trailing actions.
pub fn header(title_text: impl Into<SharedString>, subtitle: Option<SharedString>, actions: Vec<AnyElement>, cx: &App) -> AnyElement {
    widgets::page_header(title_text, subtitle, actions, cx).into_any_element()
}

pub fn or_dash(s: &str) -> String {
    if s.trim().is_empty() {
        "—".into()
    } else {
        s.to_string()
    }
}

/// Translated label for a payment method wire value.
pub fn method_label(method: &str) -> String {
    match method {
        "cash" => t("desktopPos.method.cash"),
        "card" => t("desktopPos.method.card"),
        "qr" => t("desktopPos.method.qr"),
        "gift_card" => t("desktopPos.method.giftCard"),
        "other" => t("desktopPos.method.other"),
        "" => "—".into(),
        other => other.to_string(),
    }
}

/// Translated order status.
pub fn status_label(status: &str) -> String {
    let key = format!("desktopPos.status.{status}");
    if rtylr_core::i18n::has_key(&key) {
        t(&key)
    } else {
        or_dash(status)
    }
}

pub fn status_tone(status: &str) -> Tone {
    match status {
        "paid" | "served" | "completed" | "ready" => Tone::Success,
        "pending" | "held" | "open" => Tone::Warning,
        "voided" | "cancelled" | "refunded" => Tone::Danger,
        "confirmed" | "preparing" | "sent" => Tone::Info,
        _ => Tone::Neutral,
    }
}
