//! Receipt data: what a sale records locally and what the printer gets.

use crate::local::{LocalReceipt, ReceiptLine};
use crate::model::{round_cents, short_order_number, Cart};
use rtylr_hardware::hardware::receipt_builder::{ReceiptData, ReceiptItem};

pub struct SaleFacts {
    pub local_order_id: String,
    pub order_id: Option<i64>,
    pub order_number: Option<String>,
    pub method: String,
    pub attested: bool,
    pub amount_paid: f64,
    pub cashier: String,
    pub queued: bool,
    pub counter_ticket_order_id: Option<i64>,
}

/// Builds the receipt for a checkout. Totals reconcile exactly
/// (`subtotal − discount + tax = total`): the discount absorbs the rounding
/// of the other three, as the printer validates the sum to the cent.
pub fn receipt_from_cart(cart: &Cart, facts: SaleFacts) -> LocalReceipt {
    let items: Vec<ReceiptLine> = cart
        .items
        .iter()
        .map(|l| ReceiptLine {
            name: l.name.clone(),
            quantity: l.quantity as f64,
            unit_price: round_cents(l.unit_with_modifiers()),
            modifiers: l.modifiers.iter().map(|m| m.name.clone()).collect(),
            notes: l.notes.clone(),
        })
        .collect();
    let gross = round_cents(items.iter().map(|i| i.unit_price * i.quantity).sum());
    let tax = round_cents(cart.tax_total());
    let total = cart.charge_total();
    let discount = round_cents((gross + tax - total).max(0.0));
    let paid = facts.amount_paid.max(total);
    LocalReceipt {
        id: crate::model::short_id("rc_"),
        order_id: facts.order_id,
        local_order_id: facts.local_order_id,
        order_number: facts.order_number,
        order_type: cart.order_type.wire().into(),
        table_number: cart.table_number.clone(),
        cashier: facts.cashier,
        customer_name: cart.customer_name.clone(),
        counter_ticket_order_id: facts.counter_ticket_order_id,
        items,
        subtotal: gross,
        discount,
        tax,
        total,
        payment_method: facts.method,
        attested: facts.attested,
        amount_paid: round_cents(paid),
        change_due: round_cents(paid - total),
        printed_at: crate::local::now_rfc3339(),
        queued: facts.queued,
        emailed: false,
    }
}

fn opt(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

pub struct PrintContext<'a> {
    pub business_name: &'a str,
    pub address: &'a str,
    pub phone: &'a str,
    pub footer: &'a str,
    pub rennili_url: Option<String>,
    pub open_drawer: bool,
    pub drawer_pin: u8,
    /// Printed method label, e.g. "Card (operator-attested)".
    pub method_label: String,
}

pub fn to_printer(r: &LocalReceipt, ctx: PrintContext<'_>) -> ReceiptData {
    let full = r.display_number();
    let short = short_order_number(&full);
    let business_name = if ctx.business_name.trim().is_empty() {
        "RTYLR".to_string()
    } else {
        ctx.business_name.trim().to_string()
    };
    ReceiptData {
        business_name: business_name.chars().take(80).collect(),
        business_address: opt(ctx.address),
        business_phone: opt(ctx.phone),
        full_order_number: (full != short).then_some(full),
        order_number: short,
        order_type: opt(&r.order_type),
        cashier_name: opt(&r.cashier),
        table_number: r.table_number.clone().and_then(|t| opt(&t)),
        items: r
            .items
            .iter()
            .map(|i| ReceiptItem {
                name: i.name.clone(),
                quantity: i.quantity,
                unit_price: i.unit_price,
                total: round_cents(i.unit_price * i.quantity),
                modifiers: i.modifiers.clone(),
                notes: opt(&i.notes),
            })
            .collect(),
        subtotal: r.subtotal,
        tax_amount: r.tax,
        discount_amount: r.discount,
        tip_amount: 0.0,
        total: r.total,
        payment_method: ctx.method_label.chars().take(40).collect(),
        amount_paid: r.amount_paid,
        change_due: r.change_due,
        footer_message: opt(ctx.footer).map(|f| f.chars().take(200).collect()),
        rennili_url: ctx.rennili_url,
        open_drawer: ctx.open_drawer,
        drawer_pin: Some(ctx.drawer_pin),
    }
}

#[cfg(test)]
mod tests {
    use super::{receipt_from_cart, to_printer, PrintContext, SaleFacts};
    use crate::model::{Cart, LineModifier, ProductInput};
    use rtylr_hardware::validation::receipt::validate_receipt;

    fn facts(paid: f64) -> SaleFacts {
        SaleFacts {
            local_order_id: "local-1".into(),
            order_id: Some(42),
            order_number: Some("ORD-20261210-0042".into()),
            method: "cash".into(),
            attested: false,
            amount_paid: paid,
            cashier: "Ana".into(),
            queued: false,
            counter_ticket_order_id: None,
        }
    }

    fn ctx() -> PrintContext<'static> {
        PrintContext {
            business_name: "Cafe",
            address: "",
            phone: "",
            footer: "Thanks",
            rennili_url: None,
            open_drawer: true,
            drawer_pin: 2,
            method_label: "Cash".into(),
        }
    }

    #[test]
    fn a_discounted_taxed_sale_prints_a_valid_receipt() {
        let mut cart = Cart::default();
        cart.add(ProductInput {
            product_id: 1,
            name: "Latte".into(),
            unit_price: 3.35,
            quantity: 3,
            tax_rate: 7.5,
            modifiers: vec![LineModifier {
                id: 2,
                name: "Oat".into(),
                price_delta: 0.4,
            }],
            ..Default::default()
        });
        cart.add(ProductInput {
            product_id: 2,
            name: "Bagel".into(),
            unit_price: 2.0,
            quantity: 1,
            ..Default::default()
        });
        cart.items[0].discount_pct = 15.0;
        let r = receipt_from_cart(&cart, facts(20.0));
        assert!((r.subtotal - r.discount + r.tax - r.total).abs() < 0.001);
        assert!((r.change_due - (20.0 - r.total)).abs() < 0.006);
        let data = to_printer(&r, ctx());
        assert_eq!(data.order_number, "42");
        assert_eq!(data.full_order_number.as_deref(), Some("ORD-20261210-0042"));
        validate_receipt(&data).expect("printer accepts the receipt");
    }

    #[test]
    fn card_sales_record_the_exact_total_as_paid() {
        let mut cart = Cart::default();
        cart.add(ProductInput {
            product_id: 1,
            name: "Tea".into(),
            unit_price: 1.99,
            quantity: 2,
            ..Default::default()
        });
        let r = receipt_from_cart(&cart, facts(0.0));
        assert_eq!(r.amount_paid, 3.98);
        assert_eq!(r.change_due, 0.0);
        validate_receipt(&to_printer(&r, ctx())).expect("valid");
    }
}
