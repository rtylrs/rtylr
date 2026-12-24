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
        // Priced from the quantity as stored: the column keeps 3 decimals.
        item.quantity = (item.quantity * 1000.).round() / 1000.;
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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::InvoiceItem;
    fn form(
        tax_rate: f64,
        discount: (&str, f64),
        lines: &[(f64, f64, f64)],
    ) -> CreateInvoiceRequest {
        CreateInvoiceRequest {
            issue_date: "2026-12-23".into(),
            due_date: "2027-01-22".into(),
            currency: "USD".into(),
            discount_type: discount.0.into(),
            discount_value: discount.1,
            tax_rate,
            items: lines
                .iter()
                .map(|&(quantity, unit_price, tax_rate)| InvoiceItem {
                    description: "Line".into(),
                    quantity,
                    unit_price,
                    tax_rate,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }
    fn totals(mut f: CreateInvoiceRequest) -> (f64, f64, f64, f64, Vec<f64>) {
        let t = price(&mut f).unwrap();
        let lines = f.items.iter().map(|i| i.total).collect();
        (t.subtotal, t.discount, t.tax, t.total, lines)
    }
    #[test]
    fn a_rate_on_the_lines_and_on_the_invoice_is_refused() {
        let mut f = form(8.5, ("fixed", 0.), &[(1., 100., 8.5)]);
        match price(&mut f) {
            Err(Error::Invalid(m)) => assert!(m.contains("not both"), "{m}"),
            other => panic!("expected a refusal, got {:?}", other.map(|t| t.tax)),
        }
    }
    #[test]
    fn line_tax_is_charged_once_on_the_discounted_base() {
        assert_eq!(
            totals(form(0., ("fixed", 0.), &[(1., 100., 8.5)])),
            (100., 0., 8.5, 108.5, vec![108.5])
        );
        assert_eq!(
            totals(form(0., ("percentage", 10.), &[(1., 100., 8.5)])),
            (100., 10., 7.65, 97.65, vec![97.65])
        );
        // The fixed discount is shared across lines and the leftover cent goes to the largest.
        assert_eq!(
            totals(form(
                0.,
                ("fixed", 15.),
                &[(3., 19.99, 11.), (1., 250., 11.), (2., 12.5, 0.)]
            )),
            (334.97, 15., 32.57, 352.54, vec![63.58, 265.08, 23.88])
        );
    }
    #[test]
    fn a_line_is_priced_from_its_quantity_kept_to_three_decimals() {
        let mut f = form(0., ("fixed", 0.), &[(0.0004, 100., 0.), (2.1254, 8., 0.)]);
        let t = price(&mut f).unwrap();
        let quantities: Vec<f64> = f.items.iter().map(|i| i.quantity).collect();
        assert_eq!(quantities, [0., 2.125]);
        assert_eq!((t.subtotal, t.total), (17., 17.));
    }
    #[test]
    fn zero_tax_and_invoice_level_tax() {
        assert_eq!(
            totals(form(0., ("fixed", 0.), &[(2., 49.99, 0.)])),
            (99.98, 0., 0., 99.98, vec![99.98])
        );
        assert_eq!(
            totals(form(11., ("fixed", 0.), &[(1., 100., 0.)])),
            (100., 0., 11., 111., vec![100.])
        );
    }
    #[test]
    fn lebanese_pound_amounts_stay_exact() {
        let mut lbp = form(0., ("fixed", 100_000.), &[(3., 1_250_000., 11.)]);
        lbp.currency = "LBP".into();
        assert_eq!(
            totals(lbp),
            (3_750_000., 100_000., 401_500., 4_051_500., vec![4_051_500.])
        );
        assert_eq!(
            totals(form(
                0.,
                ("percentage", 5.),
                &[(2., 450_000., 11.), (1., 89_500., 0.)]
            )),
            (
                989_500.,
                49_475.,
                94_050.,
                1_034_075.,
                vec![949_050., 85_025.]
            )
        );
    }
}
