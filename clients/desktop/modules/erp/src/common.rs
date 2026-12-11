//! Helpers shared by the ERP screens: ERP currency, stock status, form
//! parsing, select options, pagination and debounced search.

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{InputEvent, InputState},
    select::{SelectItem, SelectState},
    IndexPath,
};
use parking_lot::RwLock;
use rtylr_api::{ApiError, Client};
use rtylr_ui::prelude::*;
use std::time::Duration;

/// Page window the web uses for catalog and report lists (`erpListBounds`).
pub const LIST_LIMIT: i64 = 100;

// ---------------------------------------------------------------- currency

struct CurrencyCache {
    business_id: i64,
    currency: Option<String>,
    loading: bool,
}

static CURRENCY: RwLock<CurrencyCache> = RwLock::new(CurrencyCache {
    business_id: 0,
    currency: None,
    loading: false,
});

fn business_id(cx: &App) -> i64 {
    user(cx).map(|u| u.business_id.get()).unwrap_or_default()
}

/// The business's ERP currency, as the web's `useErpCurrency`; `USD` until
/// the settings arrive (the web's default too).
pub fn currency(cx: &App) -> String {
    let c = CURRENCY.read();
    match &c.currency {
        Some(cur) if c.business_id == business_id(cx) && !cur.is_empty() => cur.clone(),
        _ => "USD".into(),
    }
}

/// Records settings fetched or saved by the settings screen.
pub fn remember_currency(cx: &App, currency: &str) {
    let mut c = CURRENCY.write();
    c.business_id = business_id(cx);
    c.currency = Some(currency.to_string());
    c.loading = false;
}

/// Fetches the ERP settings once per business (the web's
/// `ErpSettingsLoader`) and redraws `cx`'s view when they arrive. A failed
/// fetch keeps the default and is retried by the next screen.
pub fn ensure_currency<V: 'static>(cx: &mut Context<V>) -> Option<Task<()>> {
    let bid = business_id(cx);
    {
        let mut c = CURRENCY.write();
        if c.business_id == bid && (c.currency.is_some() || c.loading) {
            return None;
        }
        c.business_id = bid;
        c.currency = None;
        c.loading = true;
    }
    Some(spawn_api(
        cx,
        |c| contracts::erp::settings::v1::SettingsServiceClient(c).get_erp_settings(),
        move |_, r, _| {
            let mut c = CURRENCY.write();
            if c.business_id != bid {
                return;
            }
            c.loading = false;
            match r {
                Ok(r) => c.currency = Some(r.settings.currency),
                Err(e) => log::warn!("erp settings: {e:?}"),
            }
        },
    ))
}

pub fn money(amount: f64, cx: &App) -> String {
    format::money(amount, &currency(cx))
}

/// Quantities: whole numbers without decimals, fractions with up to three.
pub fn qty(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format::number(v, 0)
    } else {
        let s = format::number(v, 3);
        let dec = if s.contains(',') && !s.contains('.') {
            ','
        } else {
            '.'
        };
        if s.contains(dec) {
            s.trim_end_matches('0').trim_end_matches(dec).to_string()
        } else {
            s
        }
    }
}

// ------------------------------------------------------------ stock status

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StockStatus {
    InStock,
    LowStock,
    OutOfStock,
}

impl StockStatus {
    pub const ALL: [StockStatus; 3] = [
        StockStatus::InStock,
        StockStatus::LowStock,
        StockStatus::OutOfStock,
    ];

    /// The web's `getProductStockStatus`: at or under the threshold is low.
    pub fn of(stock: f64, low_threshold: f64) -> Self {
        if stock <= 0.0 {
            StockStatus::OutOfStock
        } else if stock <= low_threshold {
            StockStatus::LowStock
        } else {
            StockStatus::InStock
        }
    }

    pub fn label(self) -> String {
        t(match self {
            StockStatus::InStock => "erp.products.status.inStock",
            StockStatus::LowStock => "erp.products.status.lowStock",
            StockStatus::OutOfStock => "erp.products.status.outOfStock",
        })
    }

    pub fn tone(self) -> Tone {
        match self {
            StockStatus::InStock => Tone::Success,
            StockStatus::LowStock => Tone::Warning,
            StockStatus::OutOfStock => Tone::Danger,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            StockStatus::InStock => "in",
            StockStatus::LowStock => "low",
            StockStatus::OutOfStock => "out",
        }
    }
}

pub fn stock_tag(stock: f64, low_threshold: f64) -> AnyElement {
    let s = StockStatus::of(stock, low_threshold);
    widgets::status_tag(s.label(), s.tone()).into_any_element()
}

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

pub fn value(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().trim().to_string()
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumError {
    Invalid,
    Negative,
}

/// Optional decimal field: empty is `None`; commas are accepted as the
/// decimal separator, as French keyboards type them.
pub fn parse_num(raw: &str) -> Result<Option<f64>, NumError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let v: f64 = raw
        .replace(',', ".")
        .parse()
        .map_err(|_| NumError::Invalid)?;
    if !v.is_finite() {
        return Err(NumError::Invalid);
    }
    Ok(Some(v))
}

/// Optional non-negative decimal field.
pub fn parse_non_negative(raw: &str) -> Result<Option<f64>, NumError> {
    match parse_num(raw)? {
        Some(v) if v < 0.0 => Err(NumError::Negative),
        v => Ok(v),
    }
}

/// Number as typed back into an input: no grouping, no trailing zeros.
pub fn num_text(v: f64) -> String {
    if v == 0.0 {
        return String::new();
    }
    let s = format!("{v}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

pub fn num_error_text(e: NumError) -> String {
    t(match e {
        NumError::Invalid => "desktopErp.validation.number",
        NumError::Negative => "desktopErp.validation.nonNegative",
    })
}

// ----------------------------------------------------------------- select

/// One option of a [`SelectState`]; `value` is an id or a code.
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

/// Replaces the options and keeps the current choice when it still exists.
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

pub fn set_selected(s: &ChoiceSelect, v: &str, window: &mut Window, cx: &mut App) {
    let v = v.to_string();
    s.update(cx, |state, cx| state.set_selected_value(&v, window, cx));
}

// ------------------------------------------------------------- pagination

/// "Page 2 of 5 · 51-100 of 230" with Prev/Next, as the web's
/// `PaginationControls`; nothing when everything fits on one page.
pub fn pager(
    page: usize,
    has_more: bool,
    item_count: usize,
    page_size: usize,
    total: Option<i64>,
    on_change: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    if page <= 1 && !has_more {
        return div().into_any_element();
    }
    let on_change = std::rc::Rc::new(on_change);
    let prev = on_change.clone();
    let mut text = t_args("common.pagination.page", &[("page", &page.to_string())]);
    if let Some(total) = total.filter(|t| *t >= 0) {
        let pages = ((total as usize).max(1)).div_ceil(page_size.max(1));
        text.push_str(&format!(" / {pages}"));
        if item_count > 0 {
            let start = (page - 1) * page_size + 1;
            text.push_str(&format!(
                " · {}-{} / {total}",
                start,
                start + item_count - 1
            ));
        }
    }
    let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .items_center()
        .py_2()
        .child(widgets::muted(text, cx))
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
                        .label(t("common.pagination.previous"))
                        .disabled(page <= 1)
                        .on_click(move |_, w, cx| prev(page.saturating_sub(1).max(1), w, cx)),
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
                        .label(t("common.pagination.next"))
                        .disabled(!has_more)
                        .on_click(move |_, w, cx| on_change(page + 1, w, cx)),
                ),
        )
        .into_any_element()
}

// --------------------------------------------------------------- loading

/// Reads every page of a bounded list endpoint, for pickers and name
/// lookups that must not stop at the first page (the web's `fetchAll*`).
pub fn fetch_all<T>(
    client: &Client,
    mut page: impl FnMut(&Client, i64) -> Result<(Vec<T>, bool), ApiError>,
) -> Result<Vec<T>, ApiError> {
    let mut all = Vec::new();
    let mut offset = 0;
    // A server that keeps answering `has_more` must not hang the screen.
    for _ in 0..200 {
        let (items, more) = page(client, offset)?;
        let n = items.len() as i64;
        all.extend(items);
        if !more || n == 0 {
            break;
        }
        offset += n;
    }
    Ok(all)
}

/// Calls `on_settled` 300 ms after the last edit of `input` (the web's
/// `useDebounce(search, 300)`); keep the returned subscription.
pub fn debounced<V: 'static>(
    input: &Entity<InputState>,
    cx: &mut Context<V>,
    slot: fn(&mut V) -> &mut Option<Task<()>>,
    on_settled: fn(&mut V, &mut Context<V>),
) -> Subscription {
    cx.subscribe(input, move |view, _, event: &InputEvent, cx| {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let _ = this.update(cx, |v, cx| {
                on_settled(v, cx);
                cx.notify();
            });
        });
        *slot(view) = Some(task);
    })
}

/// Case-insensitive match on any of `fields`.
pub fn matches(query: &str, fields: &[&str]) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || fields.iter().any(|f| f.to_lowercase().contains(&q))
}

// ------------------------------------------------------------ page parts

pub fn primary_button(id: &'static str, label: impl Into<SharedString>, icon: IconName) -> Button {
    Button::new(id).primary().small().icon(icon).label(label)
}

pub fn outline_button(id: &'static str, label: impl Into<SharedString>) -> Button {
    Button::new(id).outline().small().label(label)
}

/// Fixed-width input wrapper for toolbars.
pub fn sized(w: f32, child: impl IntoElement) -> Div {
    div().w(px(w)).child(child)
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
                .map(|c| div().flex_1().min_w(px(200.)).child(c)),
        )
}

/// Footer with cancel and submit for inline forms.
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

/// A screen that immediately replaces itself with another route, for the
/// web's `<Navigate replace>` routes.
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

/// Name lookups for ids shown in lists.
pub fn name_of<'a>(pairs: &'a [(i64, String)], id: i64) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, n)| n.as_str())
}

#[cfg(test)]
mod tests {
    use super::{
        fetch_all, matches, num_text, parse_non_negative, parse_num, NumError, StockStatus,
    };

    #[test]
    fn stock_status_matches_the_web_thresholds() {
        assert_eq!(StockStatus::of(0.0, 5.0), StockStatus::OutOfStock);
        assert_eq!(StockStatus::of(-2.0, 5.0), StockStatus::OutOfStock);
        assert_eq!(StockStatus::of(5.0, 5.0), StockStatus::LowStock);
        assert_eq!(StockStatus::of(6.0, 5.0), StockStatus::InStock);
        assert_eq!(StockStatus::of(1.0, 0.0), StockStatus::InStock);
    }

    #[test]
    fn number_fields_accept_blank_and_comma_decimals() {
        assert_eq!(parse_num(""), Ok(None));
        assert_eq!(parse_num(" 2,5 "), Ok(Some(2.5)));
        assert_eq!(parse_num("abc"), Err(NumError::Invalid));
        assert_eq!(parse_num("inf"), Err(NumError::Invalid));
        assert_eq!(parse_non_negative("-1"), Err(NumError::Negative));
        assert_eq!(parse_non_negative("0"), Ok(Some(0.0)));
        assert_eq!(num_text(12.0), "12");
        assert_eq!(num_text(0.0), "");
    }

    #[test]
    fn fetch_all_follows_pages_until_the_server_stops() {
        let client = rtylr_api::Client::new("http://localhost");
        let pages = [vec![1, 2], vec![3], vec![]];
        let mut calls = vec![];
        let all = fetch_all(&client, |_, offset| {
            calls.push(offset);
            let ix = calls.len() - 1;
            Ok((pages[ix].clone(), ix == 0))
        })
        .unwrap();
        assert_eq!(all, vec![1, 2, 3]);
        assert_eq!(calls, vec![0, 2]);
    }

    #[test]
    fn search_is_case_insensitive_across_fields() {
        assert!(matches("", &["x"]));
        assert!(matches("abc", &["zzz", "xABCx"]));
        assert!(!matches("q", &["a", "b"]));
    }
}

/// Temporary screen for routes still being ported.
pub struct Placeholder(&'static str);

impl Render for Placeholder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::page(
            "erp-placeholder",
            widgets::page_header(self.0, None, vec![], cx),
            div(),
        )
    }
}

pub fn placeholder(name: &'static str, cx: &mut App) -> AnyView {
    cx.new(|_| Placeholder(name)).into()
}

/// [`widgets::loadable`] with the ready content built beforehand, so the
/// builder can borrow the view's `Context` mutably.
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
