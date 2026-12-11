//! Helpers shared by the Finance screens: form inputs, selects, date fields,
//! simple tables, pagination, notices and CSV export.

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    calendar::Date,
    date_picker::DatePickerState,
    input::{InputState, TextareaState},
    select::{SelectItem, SelectState},
    Icon, IndexPath,
};
use rtylr_ui::prelude::*;

// ------------------------------------------------------------- form input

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

pub fn textarea(
    window: &mut Window,
    cx: &mut App,
    value: impl Into<SharedString>,
) -> Entity<TextareaState> {
    let value = value.into();
    cx.new(|cx| TextareaState::new(window, cx).rows(4).default_value(value))
}

pub fn value(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().trim().to_string()
}

pub fn text_value(input: &Entity<TextareaState>, cx: &App) -> String {
    input.read(cx).value().to_string()
}

pub fn set_value(
    input: &Entity<InputState>,
    v: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    let v: SharedString = v.into();
    input.update(cx, |i, cx| i.set_value(v, window, cx));
}

/// A number as typed back into an input: no grouping, no trailing `.0`.
pub fn num_text(v: f64) -> String {
    let s = format!("{v}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

// ------------------------------------------------------------------ dates

pub fn today() -> String {
    format::today().to_string()
}

pub fn days_from_today(days: i64) -> String {
    format::today()
        .checked_add(jiff::Span::new().days(days))
        .map(|d| d.to_string())
        .unwrap_or_else(|_| today())
}

pub fn date_field(window: &mut Window, cx: &mut App, initial: &str) -> Entity<DatePickerState> {
    let initial = initial.to_string();
    cx.new(|cx| {
        let mut s = DatePickerState::new(window, cx);
        if let Ok(d) = initial.parse() {
            s.set_date(Date::Single(Some(d)), window, cx);
        }
        s
    })
}

/// The picked day as `YYYY-MM-DD`, empty when cleared.
pub fn date_value(state: &Entity<DatePickerState>, cx: &App) -> String {
    match state.read(cx).date() {
        Date::Single(Some(d)) => d.to_string(),
        _ => String::new(),
    }
}

pub fn set_date(state: &Entity<DatePickerState>, value: &str, window: &mut Window, cx: &mut App) {
    if let Ok(d) = value.get(..10).unwrap_or(value).parse() {
        state.update(cx, |s, cx| s.set_date(Date::Single(Some(d)), window, cx));
    }
}

/// Dates from the API may carry a time; lists show the calendar day.
pub fn day(raw: &str) -> String {
    if raw.trim().is_empty() {
        return "—".into();
    }
    format::date(raw.get(..10).unwrap_or(raw))
}

// ----------------------------------------------------------------- select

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

pub type ChoiceSelect = Entity<SelectState<Vec<Choice>>>;

pub fn select(
    window: &mut Window,
    cx: &mut App,
    items: Vec<Choice>,
    selected: Option<&str>,
) -> ChoiceSelect {
    let ix = selected
        .and_then(|s| items.iter().position(|c| c.value == s))
        .map(|r| IndexPath::default().row(r));
    cx.new(|cx| SelectState::new(items, ix, window, cx))
}

pub fn selected(s: &ChoiceSelect, cx: &App) -> Option<String> {
    s.read(cx)
        .selected_value()
        .cloned()
        .filter(|v| !v.is_empty())
}

pub fn set_choices(
    s: &ChoiceSelect,
    items: Vec<Choice>,
    keep: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    s.update(cx, |state, cx| {
        state.set_items(items, window, cx);
        if let Some(v) = keep {
            state.set_selected_value(&v, window, cx);
        }
    });
}

// ----------------------------------------------------------------- tables

pub struct Col {
    pub label: SharedString,
    /// `None` takes the remaining width.
    pub width: Option<f32>,
    pub end: bool,
}

pub fn col(label: impl Into<SharedString>, width: f32) -> Col {
    Col {
        label: label.into(),
        width: Some(width),
        end: false,
    }
}

pub fn flex_col(label: impl Into<SharedString>) -> Col {
    Col {
        label: label.into(),
        width: None,
        end: false,
    }
}

pub fn end_col(label: impl Into<SharedString>, width: f32) -> Col {
    Col {
        label: label.into(),
        width: Some(width),
        end: true,
    }
}

fn cell(c: &Col, child: AnyElement, cx: &App) -> Div {
    let d = div().px_2().min_w_0().overflow_hidden();
    let d = match c.width {
        Some(w) => d.w(px(w)).flex_none(),
        None => d.flex_1(),
    };
    if c.end {
        d.text_end(cx).flex().justify_end().child(child)
    } else {
        d.text_start(cx).child(child)
    }
}

pub fn table_header(cols: &[Col], cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .py_2()
        .px_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .text_xs()
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .children(
            cols.iter()
                .map(|c| cell(c, c.label.clone().into_any_element(), cx)),
        )
}

pub fn table_row(cols: &[Col], cells: Vec<AnyElement>, cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .items_center()
        .py_2()
        .px_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .text_sm()
        .children(cols.iter().zip(cells).map(|(c, e)| cell(c, e, cx)))
}

/// A table card that scrolls sideways on narrow windows.
pub fn table(
    id: impl Into<ElementId>,
    cols: &[Col],
    rows: Vec<AnyElement>,
    min_w: f32,
    cx: &App,
) -> AnyElement {
    div()
        .id(id)
        .w_full()
        .overflow_x_scroll()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .child(
            v_flex()
                .min_w(px(min_w))
                .child(table_header(cols, cx))
                .children(rows),
        )
        .into_any_element()
}

pub fn text(s: impl Into<SharedString>) -> AnyElement {
    div().truncate().child(s.into()).into_any_element()
}

pub fn strong(s: impl Into<SharedString>) -> AnyElement {
    div()
        .truncate()
        .font_semibold()
        .child(s.into())
        .into_any_element()
}

pub fn muted_text(s: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .truncate()
        .text_color(cx.theme().muted_foreground)
        .child(s.into())
        .into_any_element()
}

// ------------------------------------------------------------- page parts

pub fn primary_button(id: &'static str, label: impl Into<SharedString>, icon: IconName) -> Button {
    Button::new(id).primary().small().icon(icon).label(label)
}

pub fn outline_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).outline().small().label(label)
}

/// A row of form fields that wraps on narrow windows.
pub fn form_row(children: Vec<AnyElement>, cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .items_start()
        .gap_3()
        .children(
            children
                .into_iter()
                .map(|c| div().flex_1().min_w(px(180.)).child(c)),
        )
}

pub fn form_actions(
    saving: bool,
    submit_label: impl Into<SharedString>,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_submit: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .gap_2()
        .justify_end()
        .child(
            Button::new("form-cancel")
                .outline()
                .small()
                .label(t("common.cancel"))
                .disabled(saving)
                .on_click(on_cancel),
        )
        .child(
            Button::new("form-submit")
                .primary()
                .small()
                .label(submit_label)
                .loading(saving)
                .disabled(saving)
                .on_click(on_submit),
        )
}

/// A segmented choice (period tabs, status filters).
pub fn segmented<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: Vec<(T, SharedString)>,
    current: T,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let on_pick = std::rc::Rc::new(on_pick);
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_1()
        .children(options.into_iter().enumerate().map(|(i, (v, label))| {
            let on_pick = on_pick.clone();
            Button::new(SharedString::from(format!("{id}-{i}")))
                .small()
                .label(label)
                .selected(v == current)
                .when(v == current, |b| b.primary())
                .when(v != current, |b| b.ghost())
                .on_click(move |_, w, cx| on_pick(v, w, cx))
        }))
}

/// "Page N" with Prev/Next; nothing when everything fits on one page.
pub fn pager(
    page: usize,
    has_more: bool,
    on_change: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    if page <= 1 && !has_more {
        return div().into_any_element();
    }
    let on_change = std::rc::Rc::new(on_change);
    let prev = on_change.clone();
    let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .items_center()
        .py_2()
        .child(widgets::muted(
            t_args("common.pagination.page", &[("page", &page.to_string())]),
            cx,
        ))
        .child(
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .child(
                    Button::new("page-prev")
                        .outline()
                        .small()
                        .icon(if rtl {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronLeft
                        })
                        .label(t("financeCommon.prev"))
                        .disabled(page <= 1)
                        .on_click(move |_, w, cx| prev(&page.saturating_sub(1).max(1), w, cx)),
                )
                .child(
                    Button::new("page-next")
                        .outline()
                        .small()
                        .icon(if rtl {
                            IconName::ChevronLeft
                        } else {
                            IconName::ChevronRight
                        })
                        .label(t("financeCommon.next"))
                        .disabled(!has_more)
                        .on_click(move |_, w, cx| on_change(&(page + 1), w, cx)),
                ),
        )
        .into_any_element()
}

/// A tinted notice line with an optional link action.
pub fn notice(
    icon: IconName,
    tone: Tone,
    text: impl Into<SharedString>,
    action: Option<AnyElement>,
    cx: &App,
) -> Div {
    let color = match tone {
        Tone::Danger => cx.theme().danger,
        Tone::Warning => cx.theme().warning,
        Tone::Success => cx.theme().success,
        _ => cx.theme().info,
    };
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .px_4()
        .py_3()
        .rounded_lg()
        .border_1()
        .border_color(color)
        .text_sm()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .flex_1()
                .child(Icon::new(icon).size_4().text_color(color))
                .child(div().flex_1().text_start(cx).child(text.into())),
        )
        .children(action)
}

pub fn link_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    to: &'static str,
) -> AnyElement {
    Button::new(id)
        .ghost()
        .small()
        .label(label)
        .on_click(move |_, _, cx| navigate(to, cx))
        .into_any_element()
}

/// A section card with a heading.
pub fn section(title: impl Into<SharedString>, cx: &App) -> Div {
    widgets::card(cx).child(widgets::section_title(title, cx))
}

/// A label/amount line of a statement.
pub fn amount_line(
    label: impl Into<SharedString>,
    value: String,
    strong: bool,
    color: Option<Hsla>,
    cx: &App,
) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .gap_4()
        .py_1()
        .text_sm()
        .when(strong, |d| {
            d.font_semibold()
                .border_t_1()
                .border_color(cx.theme().border)
                .pt_2()
        })
        .child(div().text_start(cx).flex_1().child(label.into()))
        .child(
            div()
                .text_end(cx)
                .when_some(color, |d, c| d.text_color(c))
                .child(value),
        )
}

pub fn swatch(color: &str, cx: &App) -> Div {
    let c = parse_hex(color).unwrap_or(cx.theme().muted_foreground);
    div().size(px(8.)).flex_none().rounded_full().bg(c)
}

/// `#rrggbb` to a color.
pub fn parse_hex(s: &str) -> Option<Hsla> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    u32::from_str_radix(h, 16).ok().map(|v| rgb(v).into())
}

/// A screen that immediately replaces itself with another route.
pub struct Redirect;

impl Render for Redirect {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::loading_state(cx)
    }
}

pub fn redirect(to: String, cx: &mut App) -> AnyView {
    cx.defer(move |cx| router::replace(to, cx));
    cx.new(|_| Redirect).into()
}

/// [`widgets::loadable`] with the ready content built beforehand.
pub fn show<T>(
    state: &Loadable<T>,
    ready: Option<AnyElement>,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    widgets::loadable(
        state,
        on_retry,
        move |_| ready.unwrap_or_else(|| div().into_any_element()),
        cx,
    )
}

/// Writes a CSV into the Downloads folder (the web downloads it) and reports
/// where it went.
pub fn export_csv(filename: &str, rows: &[Vec<String>], window: &mut Window, cx: &mut App) {
    let dir = dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir);
    let path = dir.join(filename);
    match std::fs::write(&path, crate::calc::csv(rows)) {
        Ok(()) => notify::success(
            window,
            t_args(
                "desktopFinance.export.saved",
                &[("path", &path.display().to_string())],
            ),
            cx,
        ),
        Err(e) => notify::error(
            window,
            t_args("desktopFinance.export.failed", &[("error", &e.to_string())]),
            cx,
        ),
    }
}

pub fn money_csv(v: f64) -> String {
    format!("{v:.2}")
}
