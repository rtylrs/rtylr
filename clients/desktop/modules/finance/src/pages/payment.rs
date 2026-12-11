//! The record-payment form and the send step shared by the invoice list and
//! the invoice detail (the web's `RecordPaymentModal` and `SendInvoiceModal`).

use crate::api::PaymentInput;
use crate::calc::{self, PaymentError};
use crate::common::{self, Choice, ChoiceSelect};
use gpui_kit::component::{
    date_picker::{DatePicker, DatePickerState},
    input::{Input, InputState},
    select::Select,
};
use rtylr_ui::prelude::*;

/// Stored values the server keeps; labels are translated.
const METHODS: &[(&str, &str)] = &[
    (
        "Bank Transfer",
        "desktopFinance.payment.methods.bankTransfer",
    ),
    ("Credit Card", "desktopFinance.payment.methods.creditCard"),
    ("Cash", "desktopFinance.payment.methods.cash"),
    ("Check", "desktopFinance.payment.methods.check"),
    ("ACH", ""),
    ("Wire", "desktopFinance.payment.methods.wire"),
    ("PayPal", ""),
    ("Stripe", ""),
];

pub struct PaymentForm {
    pub invoice_id: i64,
    pub label: String,
    pub due: f64,
    pub currency: String,
    amount: Entity<InputState>,
    method: ChoiceSelect,
    date: Entity<DatePickerState>,
    reference: Entity<InputState>,
    pub error: Option<String>,
    /// Minted when the form opens and reused by every retry of this payment.
    pub key: String,
}

impl PaymentForm {
    pub fn new(
        invoice_id: i64,
        label: String,
        due: f64,
        currency: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let currency = if currency.trim().is_empty() {
            crate::settings::currency(cx)
        } else {
            currency.to_string()
        };
        let decimals = format::currency_decimals(&currency);
        let methods = METHODS
            .iter()
            .map(|(v, k)| Choice::new(*v, if k.is_empty() { v.to_string() } else { t(k) }))
            .collect();
        Self {
            invoice_id,
            label,
            due,
            amount: common::input(window, cx, "0.00", format!("{:.*}", decimals, due.max(0.0))),
            method: common::select(window, cx, methods, Some(METHODS[0].0)),
            date: common::date_field(window, cx, &common::today()),
            reference: common::input(
                window,
                cx,
                t("financeBankAccounts.payment.referencePlaceholder"),
                "",
            ),
            currency,
            error: None,
            key: crate::api::idempotency_key(),
        }
    }

    pub fn validate(&mut self, cx: &App) -> Option<PaymentInput> {
        let amount = calc::parse_amount(&common::value(&self.amount, cx)).unwrap_or(0.0);
        let date = common::date_value(&self.date, cx);
        let reference = common::value(&self.reference, cx);
        let decimals = format::currency_decimals(&self.currency);
        match calc::validate_payment(amount, self.due, decimals, &date, &reference) {
            Err(e) => {
                self.error = Some(t(match e {
                    PaymentError::NotPositive => "financeBankAccounts.payment.amountPositive",
                    PaymentError::ExceedsDue => "financeBankAccounts.payment.amountExceedsDue",
                    PaymentError::MissingDateOrReference => {
                        "financeBankAccounts.payment.dateAndReferenceRequired"
                    }
                }));
                None
            }
            Ok(()) => {
                self.error = None;
                Some(PaymentInput {
                    invoice_id: self.invoice_id,
                    amount: calc::to_minor(amount, decimals) as f64 / 10f64.powi(decimals as i32),
                    currency: self.currency.clone(),
                    payment_date: date,
                    method: common::selected(&self.method, cx)
                        .unwrap_or_else(|| METHODS[0].0.into()),
                    reference,
                })
            }
        }
    }

    pub fn render(
        &self,
        saving: bool,
        on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_submit: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> AnyElement {
        widgets::card(cx)
            .max_w(px(520.))
            .child(widgets::section_title(
                t_args("desktopFinance.payment.title", &[("id", &self.label)]),
                cx,
            ))
            .child(widgets::field(
                format!("{} ({})", t("financeCommon.amount"), self.currency),
                Input::new(&self.amount),
                None,
                cx,
            ))
            .child(common::form_row(
                vec![
                    widgets::field(
                        t("financeBankAccounts.payment.method"),
                        Select::new(&self.method),
                        None,
                        cx,
                    )
                    .into_any_element(),
                    widgets::field(
                        t("financeCommon.date"),
                        DatePicker::new(&self.date),
                        None,
                        cx,
                    )
                    .into_any_element(),
                ],
                cx,
            ))
            .child(widgets::field(
                t("financeBankAccounts.payment.reference"),
                Input::new(&self.reference),
                None,
                cx,
            ))
            .children(self.error.clone().map(|e| widgets::inline_error(e, cx)))
            .child(common::form_actions(
                saving,
                t("finance.invoices.recordPayment"),
                on_cancel,
                on_submit,
                cx,
            ))
            .into_any_element()
    }
}

pub fn payment_success(window: &mut Window, amount: f64, currency: &str, cx: &mut App) {
    notify::success(
        window,
        t_args(
            "desktopFinance.payment.recorded",
            &[("amount", &format::money(amount, currency))],
        ),
        cx,
    );
}
