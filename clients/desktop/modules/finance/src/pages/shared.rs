//! Pieces several Finance screens show the same way.

use crate::calc::InvoiceStatus;
use crate::common;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use rtylr_ui::prelude::*;

pub fn invoice_status_label(s: InvoiceStatus) -> String {
    t(match s {
        InvoiceStatus::Draft => "desktopFinance.invoiceStatus.draft",
        InvoiceStatus::Sent => "desktopFinance.invoiceStatus.sent",
        InvoiceStatus::Paid => "desktopFinance.invoiceStatus.paid",
        InvoiceStatus::Overdue => "desktopFinance.invoiceStatus.overdue",
        InvoiceStatus::Cancelled => "desktopFinance.invoiceStatus.cancelled",
    })
}

pub fn invoice_status_tag(s: InvoiceStatus) -> AnyElement {
    let tone = match s {
        InvoiceStatus::Draft | InvoiceStatus::Cancelled => Tone::Neutral,
        InvoiceStatus::Sent => Tone::Info,
        InvoiceStatus::Paid => Tone::Success,
        InvoiceStatus::Overdue => Tone::Danger,
    };
    widgets::status_tag(invoice_status_label(s), tone).into_any_element()
}

pub fn expense_status_label(s: &str) -> String {
    match s {
        "pending" | "approved" | "rejected" => t(&format!("financeExpenses.status.{s}")),
        other => other.to_string(),
    }
}

pub fn expense_status_tag(s: &str) -> AnyElement {
    let tone = match s {
        "approved" => Tone::Success,
        "rejected" => Tone::Danger,
        _ => Tone::Warning,
    };
    widgets::status_tag(expense_status_label(s), tone).into_any_element()
}

pub fn payment_method_label(m: &str) -> String {
    match m {
        "card" | "cash" | "bank_transfer" | "other" => {
            t(&format!("financeExpenses.paymentMethods.{m}"))
        }
        other => other.to_string(),
    }
}

/// Business-currency amount for figures the API sends without a currency.
pub fn money(amount: f64, cx: &App) -> String {
    format::money(amount, &crate::settings::currency(cx))
}

/// Header with a back link to the parent list, as the web's breadcrumbs.
pub fn back_header(
    back_label: impl Into<SharedString>,
    back_to: &'static str,
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    actions: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
    v_flex()
        .gap_2()
        .child(
            h_flex().flex_row_dir(cx).child(
                Button::new("back-link")
                    .ghost()
                    .small()
                    .icon(if rtl {
                        IconName::ArrowRight
                    } else {
                        IconName::ArrowLeft
                    })
                    .label(back_label)
                    .on_click(move |_, _, cx| navigate(back_to, cx)),
            ),
        )
        .child(widgets::page_header(title, subtitle, actions, cx))
        .into_any_element()
}

/// Simple card of label/value pairs.
pub fn kv_card(title: impl Into<SharedString>, rows: Vec<(String, String)>, cx: &App) -> Div {
    common::section(title, cx).children(rows.into_iter().map(|(k, v)| widgets::key_value(k, v, cx)))
}

pub struct Placeholder(&'static str);

impl Render for Placeholder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::page(
            "finance-placeholder",
            widgets::page_header(self.0, None, vec![], cx),
            div(),
        )
    }
}

pub fn placeholder(name: &'static str, cx: &mut App) -> AnyView {
    cx.new(|_| Placeholder(name)).into()
}
