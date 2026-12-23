use crate::wire::CreateInvoiceRequest;
use chrono::Datelike;
use onion_platform::dates::parse_date_strict;
#[derive(Debug)]
pub enum Error {
    Invalid(String),
    Missing,
    Customer,
    Project,
    Locked,
    Storage,
}
impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
pub struct Totals {
    pub year: i32,
    pub subtotal: f64,
    pub discount: f64,
    pub tax: f64,
    pub total: f64,
}
pub fn round(n: f64) -> f64 {
    (n * 100.).round() / 100.
}
pub fn price(f: &mut CreateInvoiceRequest) -> Result<Totals, Error> {
    let issue = parse_date_strict(&f.issue_date).ok_or(Error::Storage)?;
    let due = parse_date_strict(&f.due_date).ok_or(Error::Storage)?;
    let invalid = |s: &str| Error::Invalid(s.into());
    if due < issue {
        return Err(invalid("due date must be on or after issue date"));
    }
    if !(0.0..=100.).contains(&f.tax_rate) {
        return Err(invalid("tax_rate must be between 0 and 100"));
    }
    if !matches!(f.discount_type.as_str(), "fixed" | "percentage") {
        return Err(invalid("discount_type must be 'fixed' or 'percentage'"));
    }
    // Both rates are charged on the same base, so setting both taxes every line twice.
    if f.tax_rate > 0. && f.items.iter().any(|item| item.tax_rate > 0.) {
        return Err(invalid(
            "set the tax rate on the lines or on the invoice, not both",
        ));
    }
    let mut bases = Vec::new();
    for (i, item) in f.items.iter_mut().enumerate() {
        for (bad, message) in [
            (item.quantity < 0., "quantity must not be negative"),
            (item.unit_price < 0., "unit_price must not be negative"),
            (
                !(0.0..=100.).contains(&item.discount_pct),
                "discount_pct must be between 0 and 100",
            ),
            (
                !(0.0..=100.).contains(&item.tax_rate),
                "tax_rate must be between 0 and 100",
            ),
        ] {
            if bad {
                return Err(Error::Invalid(format!("item[{i}]: {message}")));
            }
        }
        if item.unit.is_empty() {
            item.unit = "unit".into()
        }
        item.sort_order = i as i64;
        let gross = item.quantity * item.unit_price;
        bases.push(round(gross - gross * (item.discount_pct / 100.)));
    }
    let subtotal = round(bases.iter().sum());
    let percent = f.discount_type == "percentage";
    if f.discount_value > if percent { 100. } else { subtotal } {
        return Err(invalid("discount must not exceed the invoice subtotal"));
    }
    let discount = round(if percent {
        subtotal * (f.discount_value / 100.)
    } else {
        f.discount_value
    });
    let taxable = round(subtotal - discount);
    if subtotal > 0. {
        for v in &mut bases {
            *v = round(*v * taxable / subtotal);
        }
        // Each residual cent is assigned to the largest remaining base, first on ties.
        for _ in 0..=2 * bases.len() {
            let diff = round(taxable - bases.iter().sum::<f64>());
            if diff == 0. {
                break;
            }
            let mut largest = 0;
            for i in 1..bases.len() {
                if bases[i] > bases[largest] {
                    largest = i
                }
            }
            bases[largest] = round(bases[largest] + diff.signum() * 0.01);
        }
    }
    let mut tax = 0.;
    for (item, base) in f.items.iter_mut().zip(bases) {
        let line = round(base * item.tax_rate / 100.);
        item.total = round(base + line);
        tax += line;
    }
    tax = round(tax + round(taxable * f.tax_rate / 100.));
    Ok(Totals {
        year: issue.year(),
        subtotal,
        discount,
        tax,
        total: round(taxable + tax),
    })
}
