//! Finance preferences. The web keeps them in browser storage per business
//! (`useSettings`); the desktop keeps them in the app settings file, keyed by
//! business, with the same defaults.

use rtylr_ui::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CURRENCIES: &[&str] = &["USD", "EUR", "GBP", "JPY", "CAD", "AUD", "CHF", "CNY"];
pub const PAYMENT_METHODS: &[&str] = &["card", "cash", "bank_transfer", "other"];
const KEY: &str = "finance";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FinanceSettings {
    pub currency: String,
    pub default_tax_rate: f64,
    pub invoice_prefix: String,
    pub fiscal_year_start_month: u8,
    pub late_fee_percent: f64,
    pub late_fee_grace_days: u32,
    pub company_name: String,
    pub company_email: String,
    pub brand_color: String,
    pub logo_url: String,
    pub invoice_notes: String,
    /// The method used for the previous expense.
    pub last_payment_method: String,
}

impl Default for FinanceSettings {
    fn default() -> Self {
        Self {
            currency: "USD".into(),
            default_tax_rate: 8.5,
            invoice_prefix: "INV".into(),
            fiscal_year_start_month: 1,
            late_fee_percent: 1.5,
            late_fee_grace_days: 7,
            company_name: String::new(),
            company_email: String::new(),
            brand_color: "#10b981".into(),
            logo_url: String::new(),
            invoice_notes: "Thank you for your business!".into(),
            last_payment_method: "card".into(),
        }
    }
}

impl FinanceSettings {
    pub fn payment_method(&self) -> &str {
        if PAYMENT_METHODS.contains(&self.last_payment_method.as_str()) {
            &self.last_payment_method
        } else {
            "card"
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    by_business: BTreeMap<String, FinanceSettings>,
}

fn business_key(cx: &App) -> String {
    user(cx)
        .map(|u| u.business_id.get().to_string())
        .unwrap_or_default()
}

pub fn get(cx: &App) -> FinanceSettings {
    let store: Store = rtylr_ui::state::settings(cx).module(KEY);
    store
        .by_business
        .get(&business_key(cx))
        .cloned()
        .unwrap_or_default()
}

pub fn save(value: FinanceSettings, cx: &mut App) {
    let key = business_key(cx);
    rtylr_ui::state::update_settings(cx, move |s| {
        let mut store: Store = s.module(KEY);
        store.by_business.insert(key, value);
        s.set_module(KEY, &store);
    });
}

pub fn update(cx: &mut App, f: impl FnOnce(&mut FinanceSettings)) {
    let mut v = get(cx);
    f(&mut v);
    save(v, cx);
}

/// The business's reporting currency for figures that carry none.
pub fn currency(cx: &App) -> String {
    get(cx).currency
}

#[cfg(test)]
mod tests {
    use super::FinanceSettings;

    #[test]
    fn old_files_fill_missing_fields_with_web_defaults() {
        let s: FinanceSettings = serde_json::from_str(r#"{"currency":"EUR"}"#).unwrap();
        assert_eq!(s.currency, "EUR");
        assert_eq!(s.invoice_prefix, "INV");
        assert_eq!(s.default_tax_rate, 8.5);
        let odd = FinanceSettings {
            last_payment_method: "crypto".into(),
            ..Default::default()
        };
        assert_eq!(odd.payment_method(), "card");
    }
}
