//! Small widgets HR screens share that `rtylr_ui` does not have yet: option
//! selects, pagination, tab strips, redirects and form plumbing. Candidates
//! for promotion to `crates/ui`.

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState, Textarea, TextareaState},
    select::{Select, SelectEvent, SelectItem, SelectState},
    IndexPath,
};
use rtylr_ui::prelude::*;

// ---- Inputs ---------------------------------------------------------------

pub fn input(
    window: &mut Window,
    cx: &mut App,
    placeholder: impl Into<SharedString>,
) -> Entity<InputState> {
    let placeholder = placeholder.into();
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}

pub fn input_with(
    window: &mut Window,
    cx: &mut App,
    value: impl Into<SharedString>,
) -> Entity<InputState> {
    let value = value.into();
    cx.new(|cx| InputState::new(window, cx).default_value(value))
}

pub fn textarea(
    window: &mut Window,
    cx: &mut App,
    value: impl Into<SharedString>,
) -> Entity<TextareaState> {
    let value = value.into();
    cx.new(|cx| TextareaState::new(window, cx).default_value(value))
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

pub fn text_field(
    label: impl Into<SharedString>,
    state: &Entity<InputState>,
    error: Option<SharedString>,
    cx: &App,
) -> AnyElement {
    widgets::field(label, Input::new(state), error, cx).into_any_element()
}

pub fn area_field(
    label: impl Into<SharedString>,
    state: &Entity<TextareaState>,
    cx: &App,
) -> AnyElement {
    widgets::field(label, Textarea::new(state).h(px(96.)), None, cx).into_any_element()
}

// ---- Option select ----------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub value: String,
    pub label: SharedString,
}

impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }

    /// Value with a translated label: `Choice::t("active", "hrEmployees.status.active")`.
    pub fn t(value: impl Into<String>, key: &str) -> Self {
        Self::new(value, t(key))
    }
}

impl SelectItem for Choice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &String {
        &self.value
    }
}

pub type ChoiceState = SelectState<Vec<Choice>>;

pub fn select(
    choices: Vec<Choice>,
    selected: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ChoiceState> {
    let ix = selected
        .and_then(|s| choices.iter().position(|c| c.value == s))
        .map(IndexPath::new);
    cx.new(|cx| SelectState::new(choices, ix, window, cx))
}

pub fn selected(state: &Entity<ChoiceState>, cx: &App) -> Option<String> {
    state
        .read(cx)
        .selected_value()
        .cloned()
        .filter(|v| !v.is_empty())
}

pub fn set_choices(
    state: &Entity<ChoiceState>,
    choices: Vec<Choice>,
    selected: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) {
    let selected = selected.map(str::to_string);
    state.update(cx, |s, cx| {
        s.set_items(choices, window, cx);
        if let Some(v) = selected {
            s.set_selected_value(&v, window, cx);
        }
    });
}

pub fn select_el(
    state: &Entity<ChoiceState>,
    placeholder: impl Into<SharedString>,
) -> Select<Vec<Choice>> {
    Select::new(state).placeholder(placeholder)
}

pub fn select_field(
    label: impl Into<SharedString>,
    state: &Entity<ChoiceState>,
    error: Option<SharedString>,
    cx: &App,
) -> AnyElement {
    widgets::field(
        label,
        Select::new(state).placeholder(t("hrCommon.select")),
        error,
        cx,
    )
    .into_any_element()
}

/// Re-runs `f` whenever the selection is confirmed, e.g. to refetch a list.
pub fn on_select<V: 'static>(
    state: &Entity<ChoiceState>,
    window: &mut Window,
    cx: &mut Context<V>,
    f: impl Fn(&mut V, Option<String>, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    cx.subscribe_in(
        state,
        window,
        move |view, _, event: &SelectEvent<Vec<Choice>>, window, cx| {
            let SelectEvent::Confirm(v) = event;
            f(view, v.clone().filter(|v| !v.is_empty()), window, cx);
        },
    )
}

/// Fires on every edit, for search boxes.
pub fn on_input<V: 'static>(
    state: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<V>,
    f: impl Fn(&mut V, String, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    use gpui_kit::component::input::InputEvent;
    cx.subscribe_in(
        state,
        window,
        move |view, input, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                let v = input.read(cx).value().trim().to_string();
                f(view, v, window, cx);
            }
        },
    )
}

// ---- Pagination ---------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub offset: i64,
    pub limit: i64,
}

impl Page {
    pub const fn new(limit: i64) -> Self {
        Self { offset: 0, limit }
    }

    pub fn has_prev(&self) -> bool {
        self.offset > 0
    }

    pub fn has_next(&self, total: i64) -> bool {
        self.offset + self.limit < total
    }

    pub fn prev(self) -> Self {
        Self {
            offset: (self.offset - self.limit).max(0),
            ..self
        }
    }

    pub fn next(self) -> Self {
        Self {
            offset: self.offset + self.limit,
            ..self
        }
    }

    /// 1-based `(from, to)` for "from–to of total".
    pub fn range(&self, shown: usize, total: i64) -> (i64, i64) {
        if shown == 0 || total == 0 {
            return (0, 0);
        }
        (
            self.offset + 1,
            (self.offset + shown as i64).min(total.max(self.offset + shown as i64)),
        )
    }
}

/// "1–20 of 64" with previous/next buttons; `on_change` gets the new page.
pub fn pager<V: 'static>(
    page: Page,
    shown: usize,
    total: i64,
    cx: &mut Context<V>,
    on_change: impl Fn(&mut V, Page, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let (from, to) = page.range(shown, total);
    let rtl = rtylr_core::i18n::language().is_rtl();
    let (prev_icon, next_icon) = if rtl {
        (IconName::ChevronRight, IconName::ChevronLeft)
    } else {
        (IconName::ChevronLeft, IconName::ChevronRight)
    };
    let prev_cb = on_change.clone();
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .items_center()
        .gap_2()
        .child(widgets::muted(format!("{from}–{to} / {total}"), cx))
        .child(
            h_flex()
                .flex_row_dir(cx)
                .gap_1()
                .child(
                    Button::new("page-prev")
                        .outline()
                        .small()
                        .icon(prev_icon)
                        .accessibility_label(t("desktop.actions.back"))
                        .disabled(!page.has_prev())
                        .on_click(cx.listener(move |v, _, w, cx| prev_cb(v, page.prev(), w, cx))),
                )
                .child(
                    Button::new("page-next")
                        .outline()
                        .small()
                        .icon(next_icon)
                        .accessibility_label(t("desktop.actions.forward"))
                        .disabled(!page.has_next(total))
                        .on_click(cx.listener(move |v, _, w, cx| on_change(v, page.next(), w, cx))),
                ),
        )
        .into_any_element()
}

// ---- Tabs ------------------------------------------------------------------------

/// A row of toggle buttons; `on_pick` gets the chosen index.
pub fn tabs<V: 'static>(
    id: &str,
    labels: Vec<SharedString>,
    active: usize,
    cx: &mut Context<V>,
    on_pick: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_1()
        .children(labels.into_iter().enumerate().map(|(ix, label)| {
            let cb = on_pick.clone();
            Button::new(SharedString::from(format!("{id}-{ix}")))
                .small()
                .label(label)
                .selected(ix == active)
                .when(ix == active, |b| b.primary())
                .when(ix != active, |b| b.ghost())
                .on_click(cx.listener(move |v, _, w, cx| cb(v, ix, w, cx)))
        }))
        .into_any_element()
}

// ---- Status ---------------------------------------------------------------------

/// Tone for the status words HR records use.
pub fn status_tone(status: &str) -> Tone {
    match status.to_ascii_lowercase().as_str() {
        "active" | "approved" | "paid" | "completed" | "complete" | "done" | "published"
        | "present" | "accepted" | "hired" | "enrolled" | "available" | "submitted_approved"
        | "on_time" => Tone::Success,
        "pending" | "draft" | "probation" | "in_progress" | "scheduled" | "submitted" | "open"
        | "requested" | "late" | "processing" | "invited" | "new" | "reviewing" => Tone::Warning,
        "rejected" | "terminated" | "cancelled" | "canceled" | "absent" | "failed" | "declined"
        | "overdue" | "expired" => Tone::Danger,
        "inactive" | "closed" | "archived" | "waived" => Tone::Neutral,
        _ => Tone::Info,
    }
}

/// Translated status if a key exists under `prefix`, else a humanized word.
pub fn status_label(prefix: &str, status: &str) -> String {
    let key = format!("{prefix}.{status}");
    if rtylr_core::i18n::has_key(&key) {
        t(&key)
    } else {
        humanize(status)
    }
}

pub fn status_tag(prefix: &str, status: &str) -> AnyElement {
    widgets::status_tag(status_label(prefix, status), status_tone(status)).into_any_element()
}

/// `full_time` → `Full time`.
pub fn humanize(raw: &str) -> String {
    let s = raw.replace(['_', '-'], " ");
    let mut chars = s.trim().chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => "—".into(),
    }
}

pub fn or_dash(s: &str) -> String {
    if s.trim().is_empty() {
        "—".into()
    } else {
        s.to_string()
    }
}

// ---- Pages ------------------------------------------------------------------------

/// Sends the user on to `to`, replacing this history entry.
pub struct Redirect;

impl Render for Redirect {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::loading_state(cx)
    }
}

pub fn redirect(to: impl Into<String>, cx: &mut App) -> AnyView {
    let to = to.into();
    cx.new(|cx| {
        cx.defer(move |cx| router::replace(to, cx));
        Redirect
    })
    .into()
}

/// A back link above a detail page header.
pub fn back_button(path: &'static str) -> Button {
    let icon = if rtylr_core::i18n::language().is_rtl() {
        IconName::ArrowRight
    } else {
        IconName::ArrowLeft
    };
    Button::new("back")
        .ghost()
        .small()
        .icon(icon)
        .label(t("hrCommon.back"))
        .on_click(move |_, _, cx| navigate(path, cx))
}

pub fn primary_button(id: &'static str, label: impl Into<SharedString>, icon: IconName) -> Button {
    Button::new(id)
        .primary()
        .small()
        .icon(icon)
        .label(label.into())
}

pub fn table_box(child: impl IntoElement) -> Div {
    div().w_full().h(px(460.)).child(child)
}

/// Sizes a table to its rows so short lists don't leave a tall blank box.
pub fn table_height(rows: usize) -> Pixels {
    px((44.0 + 36.0 * rows.max(3) as f32).min(560.0))
}

#[cfg(test)]
mod tests {
    use super::{humanize, status_tone, Page};
    use rtylr_ui::widgets::Tone;

    #[test]
    fn pages_clamp_at_the_edges() {
        let p = Page::new(20);
        assert!(!p.has_prev());
        assert!(p.has_next(21));
        assert!(!p.has_next(20));
        assert_eq!(p.next().prev(), p);
        assert_eq!(p.prev().offset, 0);
        assert_eq!(p.next().range(5, 25), (21, 25));
        assert_eq!(p.range(0, 0), (0, 0));
    }

    #[test]
    fn humanizes_and_tones_statuses() {
        assert_eq!(humanize("full_time"), "Full time");
        assert_eq!(humanize(""), "—");
        assert_eq!(status_tone("Approved"), Tone::Success);
        assert_eq!(status_tone("pending"), Tone::Warning);
        assert_eq!(status_tone("rejected"), Tone::Danger);
    }
}
