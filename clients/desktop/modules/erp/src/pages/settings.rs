//! `/settings/erp`: business-wide ERP defaults (web `features/settings`).

use crate::common::{self, Choice, ChoiceSelect, LIST_LIMIT};
use contracts::erp::settings::v1::{
    ErpBusinessSettings, SettingsServiceClient, UpdateErpSettingsRequest,
};
use contracts::erp::warehouse::v1::{ListWarehousesQuery, Warehouse, WarehouseServiceClient};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    select::Select,
    switch::Switch,
    Icon,
};
use rtylr_ui::prelude::*;

const CURRENCIES: [(&str, &str); 5] = [
    ("USD", "USD ($)"),
    ("EUR", "EUR (€)"),
    ("GBP", "GBP (£)"),
    ("JPY", "JPY (¥)"),
    ("CAD", "CAD"),
];

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| SettingsPage::new(window, cx)).into()
}

struct SettingsForm {
    currency: ChoiceSelect,
    warehouse: ChoiceSelect,
    tax_rate: Entity<InputState>,
    low_stock: Entity<InputState>,
    notify_low_stock: bool,
    notify_expiry: bool,
    tax_error: Option<String>,
    low_stock_error: Option<String>,
}

pub struct SettingsPage {
    settings: Loadable<ErpBusinessSettings>,
    warehouses: Vec<Warehouse>,
    form: Option<SettingsForm>,
    saving: bool,
    _load: Option<Task<()>>,
    _warehouses: Option<Task<()>>,
    _save: Option<Task<()>>,
}

#[derive(Debug, PartialEq)]
struct Validated {
    tax_rate: f64,
    low_stock_threshold: f64,
}

/// The web keeps only non-negative tax rates and whole, non-negative
/// thresholds; the desktop reports the invalid field instead of ignoring it.
fn validate(tax: &str, low_stock: &str) -> Result<Validated, (Option<String>, Option<String>)> {
    let tax_rate = match common::parse_non_negative(tax) {
        Ok(Some(v)) => Ok(v),
        Ok(None) => Ok(0.0),
        Err(e) => Err(common::num_error_text(e)),
    };
    let low = low_stock.trim();
    let low_stock_threshold = if low.is_empty() {
        Ok(0.0)
    } else {
        match low.parse::<i64>() {
            Ok(v) if v >= 0 => Ok(v as f64),
            _ => Err(t("desktopErp.settings.wholeNumber")),
        }
    };
    match (tax_rate, low_stock_threshold) {
        (Ok(tax_rate), Ok(low_stock_threshold)) => Ok(Validated {
            tax_rate,
            low_stock_threshold,
        }),
        (a, b) => Err((a.err(), b.err())),
    }
}

/// The selected currency, falling back to USD like the web default.
fn currency_or_default(c: &str) -> String {
    if c.trim().is_empty() {
        "USD".into()
    } else {
        c.trim().to_string()
    }
}

impl SettingsPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            settings: Loadable::Loading,
            warehouses: vec![],
            form: None,
            saving: false,
            _load: None,
            _warehouses: None,
            _save: None,
        };
        page.load(cx);
        page.load_warehouses(window, cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.settings = Loadable::Loading;
        self.form = None;
        self._load = Some(load_settings(cx));
    }

    fn load_warehouses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._warehouses = Some(spawn_api_in(
            window,
            cx,
            |c| {
                WarehouseServiceClient(c)
                    .list_warehouses(&ListWarehousesQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(0),
                    })
                    .map(|r| r.warehouses)
            },
            |this, r, window, cx| match r {
                Ok(w) => {
                    let items = w
                        .iter()
                        .map(|w| Choice::new(w.id.get().to_string(), w.name.clone()))
                        .collect();
                    this.warehouses = w;
                    if let Some(form) = &this.form {
                        let keep = common::selected(&form.warehouse, cx).or_else(|| {
                            this.settings
                                .ready()
                                .map(|s| s.default_warehouse_id.get().to_string())
                        });
                        common::set_choices(&form.warehouse, items, keep, window, cx);
                    }
                }
                // The picker stays empty; saving keeps the stored warehouse.
                Err(e) => log::warn!("erp settings warehouses: {e:?}"),
            },
        ));
    }

    fn can_manage(cx: &App) -> bool {
        can(cx, "erp:settings:manage")
    }

    /// Builds the form controls once settings are loaded (needs a window).
    fn ensure_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.is_some() {
            return;
        }
        let Some(s) = self.settings.ready().cloned() else {
            return;
        };
        let currency = currency_or_default(&s.currency);
        let mut currencies: Vec<Choice> = CURRENCIES
            .iter()
            .map(|(v, l)| Choice::new(*v, *l))
            .collect();
        if !currencies.iter().any(|c| c.value == currency) {
            currencies.push(Choice::new(currency.clone(), currency.clone()));
        }
        let warehouses: Vec<Choice> = self
            .warehouses
            .iter()
            .map(|w| Choice::new(w.id.get().to_string(), w.name.clone()))
            .collect();
        let wid = s.default_warehouse_id.get().to_string();
        self.form = Some(SettingsForm {
            currency: common::select(window, cx, currencies, Some(&currency)),
            warehouse: common::select(window, cx, warehouses, Some(&wid)),
            tax_rate: common::input(window, cx, "0", common::num_text(s.tax_rate)),
            low_stock: common::input(window, cx, "0", common::num_text(s.low_stock_threshold)),
            notify_low_stock: s.notify_on_low_stock,
            notify_expiry: s.notify_on_expiry,
            tax_error: None,
            low_stock_error: None,
        });
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let checked = validate(
            &common::value(&form.tax_rate, cx),
            &common::value(&form.low_stock, cx),
        );
        let v = match checked {
            Ok(v) => {
                form.tax_error = None;
                form.low_stock_error = None;
                v
            }
            Err((tax, low)) => {
                form.tax_error = tax;
                form.low_stock_error = low;
                cx.notify();
                return;
            }
        };
        let current = self.settings.ready().cloned().unwrap_or_default();
        let warehouse = common::selected(&form.warehouse, cx)
            .and_then(|w| w.parse::<i64>().ok())
            .unwrap_or(current.default_warehouse_id.get());
        let body = UpdateErpSettingsRequest {
            currency: common::selected(&form.currency, cx)
                .unwrap_or_else(|| currency_or_default(&current.currency)),
            tax_rate: v.tax_rate,
            low_stock_threshold: v.low_stock_threshold,
            default_warehouse_id: Int64(warehouse),
            notify_on_low_stock: form.notify_low_stock,
            notify_on_expiry: form.notify_expiry,
        };
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| SettingsServiceClient(c).update_erp_settings(&body),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(r) => {
                        common::remember_currency(cx, &currency_or_default(&r.settings.currency));
                        notify::success(window, t("desktopErp.settings.saved"), cx);
                        this.settings = Loadable::Ready(r.settings);
                        this.form = None;
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn section(&self, icon: IconName, title: String, rows: Vec<AnyElement>, cx: &App) -> Div {
        widgets::card(cx)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .items_center()
                    .child(Icon::new(icon).small())
                    .child(widgets::section_title(title, cx)),
            )
            .children(rows)
    }

    fn row(
        label: String,
        hint: String,
        control: impl IntoElement,
        error: Option<String>,
        cx: &App,
    ) -> AnyElement {
        h_flex()
            .flex_row_dir(cx)
            .justify_between()
            .items_center()
            .gap_4()
            .child(
                v_flex()
                    .flex_1()
                    .child(div().text_sm().font_medium().text_start(cx).child(label))
                    .child(widgets::muted(hint, cx))
                    .when_some(error, |d, e| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().danger)
                                .text_start(cx)
                                .child(e),
                        )
                    }),
            )
            .child(div().flex_none().child(control))
            .into_any_element()
    }

    fn render_form(&self, form: &SettingsForm, cx: &mut Context<Self>) -> AnyElement {
        let manage = Self::can_manage(cx);
        let general = self.section(
            IconName::Settings,
            t("desktopErp.settings.general"),
            vec![
                Self::row(
                    t("desktopErp.settings.currency"),
                    t("desktopErp.settings.currencyHint"),
                    common::sized(180., Select::new(&form.currency).small().disabled(!manage)),
                    None,
                    cx,
                ),
                Self::row(
                    t("desktopErp.settings.taxRate"),
                    t("desktopErp.settings.taxRateHint"),
                    common::sized(100., Input::new(&form.tax_rate).small().disabled(!manage)),
                    form.tax_error.clone(),
                    cx,
                ),
                Self::row(
                    t("desktopErp.settings.defaultWarehouse"),
                    t("desktopErp.settings.defaultWarehouseHint"),
                    common::sized(
                        220.,
                        Select::new(&form.warehouse)
                            .small()
                            .placeholder(t("desktopErp.settings.selectWarehouse"))
                            .disabled(!manage),
                    ),
                    None,
                    cx,
                ),
            ],
            cx,
        );
        let inventory = self.section(
            IconName::Database,
            t("erpNav.inventory"),
            vec![Self::row(
                t("desktopErp.settings.lowStock"),
                t("desktopErp.settings.lowStockHint"),
                common::sized(100., Input::new(&form.low_stock).small().disabled(!manage)),
                form.low_stock_error.clone(),
                cx,
            )],
            cx,
        );
        let notifications = self.section(
            IconName::Bell,
            t("desktopErp.settings.notifications"),
            vec![
                Self::row(
                    t("desktopErp.settings.lowStockAlerts"),
                    t("desktopErp.settings.lowStockAlertsHint"),
                    Switch::new("notify-low")
                        .checked(form.notify_low_stock)
                        .disabled(!manage)
                        .accessibility_label(t("desktopErp.settings.lowStockAlerts"))
                        .on_click(cx.listener(|this, v: &bool, _, cx| {
                            if let Some(f) = this.form.as_mut() {
                                f.notify_low_stock = *v;
                            }
                            cx.notify();
                        })),
                    None,
                    cx,
                ),
                Self::row(
                    t("desktopErp.settings.expiryAlerts"),
                    t("desktopErp.settings.expiryAlertsHint"),
                    Switch::new("notify-expiry")
                        .checked(form.notify_expiry)
                        .disabled(!manage)
                        .accessibility_label(t("desktopErp.settings.expiryAlerts"))
                        .on_click(cx.listener(|this, v: &bool, _, cx| {
                            if let Some(f) = this.form.as_mut() {
                                f.notify_expiry = *v;
                            }
                            cx.notify();
                        })),
                    None,
                    cx,
                ),
            ],
            cx,
        );
        widgets::readable(720., cx)
            .child(general)
            .child(inventory)
            .child(notifications)
            .when(manage, |c| {
                c.child(
                    h_flex().flex_row_dir(cx).justify_end().child(
                        Button::new("save-settings")
                            .primary()
                            .small()
                            .label(t("desktopErp.settings.save"))
                            .loading(self.saving)
                            .disabled(self.saving)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
                )
            })
            .into_any_element()
    }
}

/// Loads the settings and records their currency for the other screens.
fn load_settings(cx: &mut Context<SettingsPage>) -> Task<()> {
    spawn_api(
        cx,
        |c| {
            SettingsServiceClient(c)
                .get_erp_settings()
                .map(|r| r.settings)
        },
        |this, r, cx| {
            if let Ok(s) = &r {
                common::remember_currency(cx, &currency_or_default(&s.currency));
            }
            this.settings = r.into();
            this.form = None;
        },
    )
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_form(window, cx);
        let ready = match (&self.settings, &self.form) {
            (Loadable::Ready(_), Some(form)) => Some(self.render_form(form, cx)),
            _ => None,
        };
        let body = match self.settings.error() {
            Some(e) => widgets::card(cx)
                .max_w(px(720.))
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_start(cx)
                        .child(t("desktopErp.settings.loadFailed")),
                )
                .child(widgets::error_state(
                    e,
                    cx.listener(|this, _, _, cx| this.load(cx)),
                    cx,
                ))
                .into_any_element(),
            None => common::show(
                &self.settings,
                ready,
                cx.listener(|this, _, _, cx| this.load(cx)),
                cx,
            ),
        };
        widgets::page(
            "erp-settings",
            widgets::page_header(t("erpNav.settings"), None, vec![], cx),
            body,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{currency_or_default, validate, Validated};

    #[test]
    fn accepts_non_negative_tax_and_whole_thresholds() {
        assert_eq!(
            validate("8,25", "10"),
            Ok(Validated {
                tax_rate: 8.25,
                low_stock_threshold: 10.0
            })
        );
        assert_eq!(
            validate("", ""),
            Ok(Validated {
                tax_rate: 0.0,
                low_stock_threshold: 0.0
            })
        );
    }

    #[test]
    fn reports_each_invalid_field() {
        let (tax, low) = validate("-1", "2.5").unwrap_err();
        assert!(tax.is_some() && low.is_some());
        let (tax, low) = validate("5", "-3").unwrap_err();
        assert!(tax.is_none() && low.is_some());
    }

    #[test]
    fn blank_currency_falls_back_to_usd() {
        assert_eq!(currency_or_default(" "), "USD");
        assert_eq!(currency_or_default("EUR"), "EUR");
    }
}
