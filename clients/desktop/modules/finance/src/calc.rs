//! Pure finance logic the screens share: invoice line and tax previews,
//! status mapping, form validation, journal balancing and list grouping.
//! Server-provided totals are always shown as received; these functions only
//! preview drafts and group rows for display.

use std::collections::BTreeMap;

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineItem {
    pub description: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub tax_rate: f64,
}

/// A line's total including its tax, as the web's `LineItemRow` shows it.
pub fn line_total(item: &LineItem) -> f64 {
    let subtotal = round2(item.quantity * item.unit_price);
    subtotal + subtotal * item.tax_rate.max(0.0) / 100.0
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaxBucket {
    pub rate: f64,
    pub taxable: f64,
    pub tax: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Breakdown {
    pub subtotal: f64,
    pub buckets: Vec<TaxBucket>,
    pub tax: f64,
    pub discount: f64,
    pub total: f64,
}

/// Draft preview of a new invoice (the web's `TaxBreakdown`): per-rate tax
/// buckets, then a fixed or percentage discount off the subtotal.
pub fn breakdown(items: &[LineItem], discount: f64, discount_type: &str) -> Breakdown {
    let mut buckets: Vec<TaxBucket> = Vec::new();
    let mut subtotal = 0.0;
    for it in items {
        let sub = it.quantity * it.unit_price;
        subtotal += sub;
        match buckets.iter_mut().find(|b| b.rate == it.tax_rate) {
            Some(b) => {
                b.taxable += sub;
                b.tax += sub * it.tax_rate / 100.0;
            }
            None => buckets.push(TaxBucket {
                rate: it.tax_rate,
                taxable: sub,
                tax: sub * it.tax_rate / 100.0,
            }),
        }
    }
    buckets.sort_by(|a, b| a.rate.total_cmp(&b.rate));
    let tax: f64 = buckets.iter().map(|b| b.tax).sum();
    let discount = if discount_type == "percentage" {
        subtotal * discount.max(0.0) / 100.0
    } else {
        discount.max(0.0)
    };
    Breakdown {
        subtotal,
        total: subtotal + tax - discount,
        buckets,
        tax,
        discount,
    }
}

/// The web's step-2 gate: every line described, priced and with a quantity.
pub fn lines_valid(items: &[LineItem]) -> bool {
    !items.is_empty()
        && items
            .iter()
            .all(|i| !i.description.trim().is_empty() && i.unit_price > 0.0 && i.quantity > 0.0)
}

/// Invoice states fold into the five the web shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceStatus {
    Draft,
    Sent,
    Paid,
    Overdue,
    Cancelled,
}

impl InvoiceStatus {
    pub fn from_api(s: &str) -> Self {
        match s {
            "sent" | "viewed" | "partial" => Self::Sent,
            "paid" => Self::Paid,
            "overdue" => Self::Overdue,
            "cancelled" | "void" => Self::Cancelled,
            _ => Self::Draft,
        }
    }

    pub fn api(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Sent => "sent",
            Self::Paid => "paid",
            Self::Overdue => "overdue",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Payment form checks, in minor units so `0.1 + 0.2` cannot slip past the
/// remaining balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentError {
    NotPositive,
    ExceedsDue,
    MissingDateOrReference,
}

pub fn to_minor(amount: f64, decimals: usize) -> i64 {
    (amount * 10f64.powi(decimals as i32)).round() as i64
}

pub fn validate_payment(
    amount: f64,
    due: f64,
    decimals: usize,
    date: &str,
    reference: &str,
) -> Result<(), PaymentError> {
    let v = to_minor(amount, decimals);
    if v <= 0 {
        return Err(PaymentError::NotPositive);
    }
    if v > to_minor(due, decimals) {
        return Err(PaymentError::ExceedsDue);
    }
    if date.trim().is_empty() || reference.trim().is_empty() {
        return Err(PaymentError::MissingDateOrReference);
    }
    Ok(())
}

/// Amount typed by a person: digits with `.` or `,` as the decimal mark;
/// grouping spaces and currency symbols are ignored.
pub fn parse_amount(raw: &str) -> Option<f64> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    let normalized = match (cleaned.rfind('.'), cleaned.rfind(',')) {
        (Some(d), Some(c)) if c > d => cleaned.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => cleaned.replace(',', ""),
        (None, Some(_)) => cleaned.replace(',', "."),
        _ => cleaned,
    };
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn is_iso_date(s: &str) -> bool {
    s.parse::<jiff::civil::Date>().is_ok() && s.len() == 10
}

/// Journal amounts in cents; `None` for negative or sub-cent amounts.
pub fn journal_minor(amount: f64) -> Option<i64> {
    if !amount.is_finite() || amount < 0.0 {
        return None;
    }
    let cents = amount * 100.0;
    let rounded = cents.round();
    ((cents - rounded).abs() <= 1e-8).then_some(rounded as i64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalTotals {
    pub debit: i64,
    pub credit: i64,
    pub valid: bool,
}

impl JournalTotals {
    pub fn balanced(&self) -> bool {
        self.valid && self.debit > 0 && self.debit == self.credit
    }
}

/// `(debit, credit)` per line; a line with neither is invalid.
pub fn journal_totals(lines: &[(f64, f64)]) -> JournalTotals {
    let mut t = JournalTotals {
        debit: 0,
        credit: 0,
        valid: true,
    };
    for &(d, c) in lines {
        let (d, c) = (journal_minor(d), journal_minor(c));
        if d.is_none() || c.is_none() || (d == Some(0) && c == Some(0)) {
            t.valid = false;
        }
        t.debit += d.unwrap_or(0);
        t.credit += c.unwrap_or(0);
    }
    t
}

/// `YYYY-MM` shifted by whole months.
pub fn shift_month(key: &str, delta: i32) -> String {
    let (y, m) = key
        .split_once('-')
        .and_then(|(y, m)| Some((y.parse::<i32>().ok()?, m.parse::<i32>().ok()?)))
        .unwrap_or((1970, 1));
    let idx = y * 12 + (m - 1) + delta;
    format!("{:04}-{:02}", idx.div_euclid(12), idx.rem_euclid(12) + 1)
}

/// Sums per currency (never adding euros to dollars), home currency first.
pub fn totals_by_currency<'a>(
    rows: impl Iterator<Item = (&'a str, f64)>,
    home: &str,
) -> Vec<(String, f64)> {
    let mut map: BTreeMap<String, f64> = BTreeMap::new();
    for (cur, amount) in rows {
        let cur = if cur.trim().is_empty() { home } else { cur };
        *map.entry(cur.to_string()).or_default() += amount;
    }
    let mut out: Vec<(String, f64)> = map.into_iter().collect();
    out.sort_by(|a, b| (a.0 != home).cmp(&(b.0 != home)).then(a.0.cmp(&b.0)));
    out
}

/// Spreadsheet-safe CSV: every cell quoted, and text a spreadsheet would read
/// as a formula prefixed with an apostrophe (plain numbers stay numbers).
pub fn csv(rows: &[Vec<String>]) -> String {
    fn cell(v: &str) -> String {
        let is_number = {
            let s = v.strip_prefix(['+', '-']).unwrap_or(v);
            !s.is_empty()
                && s.split_once('.')
                    .map_or(s.chars().all(|c| c.is_ascii_digit()), |(a, b)| {
                        !a.is_empty()
                            && !b.is_empty()
                            && a.chars().all(|c| c.is_ascii_digit())
                            && b.chars().all(|c| c.is_ascii_digit())
                    })
        };
        let mut text = v.to_string();
        if !is_number && text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
            text.insert(0, '\'');
        }
        format!("\"{}\"", text.replace('"', "\"\""))
    }
    rows.iter()
        .map(|r| r.iter().map(|c| cell(c)).collect::<Vec<_>>().join(","))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Candidate invoices offered for a bank line, as the web's Reconcile shows
/// them (exact amount, or within 500 of it).
pub fn is_candidate(candidate: f64, txn: f64) -> bool {
    candidate.abs() == txn.abs() || (candidate.abs() - txn.abs()).abs() < 500.0
}

/// One bucket of a cash-flow chart.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowBucket {
    pub key: String,
    pub inflow: f64,
    pub outflow: f64,
}

/// A month stays daily, a quarter groups by ISO week (Monday start) and a
/// year by month, as the web's `bucketCashFlow`.
pub fn bucket_flow(points: &[(String, f64, f64)], period: &str) -> Vec<FlowBucket> {
    let mut out: Vec<FlowBucket> = Vec::new();
    for (date, inflow, outflow) in points {
        let key = match (period, date.parse::<jiff::civil::Date>()) {
            ("year", Ok(d)) => format!("{:04}-{:02}", d.year(), d.month()),
            ("quarter", Ok(d)) => {
                let back = d.weekday().to_monday_zero_offset() as i64;
                d.checked_sub(jiff::Span::new().days(back))
                    .map(|m| m.to_string())
                    .unwrap_or_else(|_| date.clone())
            }
            _ => date.clone(),
        };
        match out.iter_mut().find(|b| b.key == key) {
            Some(b) => {
                b.inflow += inflow;
                b.outflow += outflow;
            }
            None => out.push(FlowBucket {
                key,
                inflow: *inflow,
                outflow: *outflow,
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{
        breakdown, bucket_flow, csv, is_iso_date, journal_minor, journal_totals, line_total,
        lines_valid, parse_amount, shift_month, totals_by_currency, validate_payment,
        InvoiceStatus, LineItem, PaymentError,
    };

    fn line(q: f64, p: f64, r: f64) -> LineItem {
        LineItem {
            description: "x".into(),
            quantity: q,
            unit_price: p,
            tax_rate: r,
        }
    }

    #[test]
    fn breakdown_groups_tax_by_rate_and_applies_discount() {
        let items = [
            line(2.0, 50.0, 10.0),
            line(1.0, 100.0, 0.0),
            line(1.0, 20.0, 10.0),
        ];
        let b = breakdown(&items, 10.0, "percentage");
        assert_eq!(b.subtotal, 220.0);
        assert_eq!(b.buckets.len(), 2);
        assert_eq!(b.buckets[0].rate, 0.0);
        assert!((b.buckets[1].tax - 12.0).abs() < 1e-9);
        assert!((b.discount - 22.0).abs() < 1e-9);
        assert!((b.total - 210.0).abs() < 1e-9);
        let fixed = breakdown(&items, -5.0, "fixed");
        assert_eq!(fixed.discount, 0.0);
    }

    #[test]
    fn line_total_rounds_the_subtotal_before_tax() {
        // 3 × 0.3333 = 0.9999 → 1.00 before 10% tax, as the web's roundMoney does.
        assert!((line_total(&line(3.0, 0.3333, 10.0)) - 1.1).abs() < 1e-9);
    }

    #[test]
    fn lines_need_description_price_and_quantity() {
        assert!(lines_valid(&[line(1.0, 1.0, 0.0)]));
        assert!(!lines_valid(&[]));
        assert!(!lines_valid(&[line(1.0, 0.0, 0.0)]));
        let mut blank = line(1.0, 5.0, 0.0);
        blank.description = "  ".into();
        assert!(!lines_valid(&[blank]));
    }

    #[test]
    fn invoice_states_fold_like_the_web() {
        assert_eq!(InvoiceStatus::from_api("partial"), InvoiceStatus::Sent);
        assert_eq!(InvoiceStatus::from_api("void"), InvoiceStatus::Cancelled);
        assert_eq!(InvoiceStatus::from_api("weird"), InvoiceStatus::Draft);
        assert_eq!(InvoiceStatus::Cancelled.api(), "cancelled");
    }

    #[test]
    fn payment_cannot_exceed_the_balance() {
        assert_eq!(
            validate_payment(0.0, 10.0, 2, "2024-01-01", "r"),
            Err(PaymentError::NotPositive)
        );
        assert_eq!(
            validate_payment(10.01, 10.0, 2, "2024-01-01", "r"),
            Err(PaymentError::ExceedsDue)
        );
        assert_eq!(
            validate_payment(0.1 + 0.2, 0.3, 2, "2024-01-01", "r"),
            Ok(())
        );
        assert_eq!(
            validate_payment(5.0, 10.0, 2, "", "r"),
            Err(PaymentError::MissingDateOrReference)
        );
        assert_eq!(
            validate_payment(5.0, 10.0, 2, "2024-01-01", " "),
            Err(PaymentError::MissingDateOrReference)
        );
    }

    #[test]
    fn amounts_accept_both_decimal_marks() {
        assert_eq!(parse_amount("1,234.50"), Some(1234.5));
        assert_eq!(parse_amount("1 234,50"), Some(1234.5));
        assert_eq!(parse_amount("$12"), Some(12.0));
        assert_eq!(parse_amount("abc"), None);
        assert!(is_iso_date("2024-02-29"));
        assert!(!is_iso_date("2023-02-29"));
    }

    #[test]
    fn journal_balances_in_cents() {
        assert_eq!(journal_minor(0.1), Some(10));
        assert_eq!(journal_minor(1.005), None);
        assert_eq!(journal_minor(-1.0), None);
        let t = journal_totals(&[(0.1, 0.0), (0.2, 0.0), (0.0, 0.3)]);
        assert!(t.balanced());
        assert!(!journal_totals(&[(5.0, 0.0), (0.0, 0.0)]).valid);
        assert!(!journal_totals(&[(5.0, 0.0), (0.0, 4.0)]).balanced());
    }

    #[test]
    fn months_shift_across_years() {
        assert_eq!(shift_month("2024-01", -1), "2023-12");
        assert_eq!(shift_month("2024-12", 1), "2025-01");
        assert_eq!(shift_month("2024-05", 0), "2024-05");
    }

    #[test]
    fn totals_never_mix_currencies() {
        let rows = [("EUR", 5.0), ("", 2.0), ("USD", 3.0), ("AED", 1.0)];
        let t = totals_by_currency(rows.iter().map(|(c, a)| (*c, *a)), "USD");
        assert_eq!(
            t,
            vec![
                ("USD".into(), 5.0),
                ("AED".into(), 1.0),
                ("EUR".into(), 5.0)
            ]
        );
    }

    #[test]
    fn csv_neutralises_formulas_but_not_numbers() {
        let out = csv(&[vec![
            "=HYPERLINK(\"x\")".into(),
            "-12.00".into(),
            "a\"b".into(),
        ]]);
        assert_eq!(out, "\"'=HYPERLINK(\"\"x\"\")\",\"-12.00\",\"a\"\"b\"");
    }

    #[test]
    fn cash_flow_buckets_by_period() {
        let pts = vec![
            ("2024-01-01".to_string(), 10.0, 1.0),
            ("2024-01-03".to_string(), 5.0, 0.0),
            ("2024-01-08".to_string(), 1.0, 2.0),
        ];
        assert_eq!(bucket_flow(&pts, "month").len(), 3);
        let weeks = bucket_flow(&pts, "quarter");
        assert_eq!(weeks.len(), 2);
        assert_eq!(weeks[0].key, "2024-01-01");
        assert_eq!(weeks[0].inflow, 15.0);
        assert_eq!(bucket_flow(&pts, "year").len(), 1);
    }
}
