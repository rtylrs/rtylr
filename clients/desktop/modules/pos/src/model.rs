//! Pure register logic: the cart and its totals, tendering, splits and the
//! small parsing rules the web POS applies to typed amounts and PINs.

use serde::{Deserialize, Serialize};

pub fn round_cents(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

fn non_negative(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LineModifier {
    pub id: i64,
    pub name: String,
    pub price_delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CartLine {
    pub line_id: String,
    pub product_id: i64,
    pub name: String,
    pub sku: String,
    pub barcode: String,
    pub unit_price: f64,
    pub quantity: i64,
    pub notes: String,
    pub modifiers: Vec<LineModifier>,
    pub combo_id: Option<i64>,
    pub variant_name: String,
    /// 0–100.
    pub discount_pct: f64,
    pub discount_amount: f64,
    /// Percent, as the server reads it (`tax_rate / 100`).
    pub tax_rate: f64,
    /// Server order-item id for lines restored from a resumed order.
    pub server_item_id: Option<i64>,
}

/// What a tile or combo adds; the line key is derived from it.
#[derive(Debug, Clone, Default)]
pub struct ProductInput {
    pub product_id: i64,
    pub name: String,
    pub sku: String,
    pub barcode: String,
    pub unit_price: f64,
    pub quantity: i64,
    pub tax_rate: f64,
    pub notes: String,
    pub modifiers: Vec<LineModifier>,
    pub combo_id: Option<i64>,
    pub variant_name: String,
}

/// `productId:variant:sortedModifierIds[:combo:id][:note:text]`, so the
/// same product with the same extras stacks onto one line.
pub fn line_key(p: &ProductInput) -> String {
    let mut mods: Vec<i64> = p.modifiers.iter().map(|m| m.id).collect();
    mods.sort_unstable();
    let mods = mods
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let combo = p
        .combo_id
        .map(|c| format!(":combo:{c}"))
        .unwrap_or_default();
    let note = p.notes.trim();
    let note = if note.is_empty() {
        String::new()
    } else {
        format!(":note:{note}")
    };
    format!(
        "{}:{}:{}{}{}",
        p.product_id, p.variant_name, mods, combo, note
    )
}

impl CartLine {
    pub fn from_input(p: ProductInput) -> Self {
        Self {
            line_id: line_key(&p),
            product_id: p.product_id.max(0),
            name: p.name,
            sku: p.sku,
            barcode: p.barcode,
            unit_price: non_negative(p.unit_price),
            quantity: p.quantity.max(1),
            notes: p.notes.trim().to_string(),
            modifiers: p
                .modifiers
                .into_iter()
                .filter(|m| m.id > 0)
                .map(|m| LineModifier {
                    price_delta: non_negative(m.price_delta),
                    ..m
                })
                .collect(),
            combo_id: p.combo_id.filter(|c| *c > 0),
            variant_name: p.variant_name,
            discount_pct: 0.0,
            discount_amount: 0.0,
            tax_rate: non_negative(p.tax_rate),
            server_item_id: None,
        }
    }

    /// Unit price including modifier deltas.
    pub fn unit_with_modifiers(&self) -> f64 {
        self.unit_price
            + self
                .modifiers
                .iter()
                .map(|m| non_negative(m.price_delta))
                .sum::<f64>()
    }

    pub fn gross(&self) -> f64 {
        self.unit_with_modifiers() * self.quantity as f64
    }

    /// Line total after its own discount, never negative.
    pub fn net(&self) -> f64 {
        let base = self.gross();
        let v = if self.discount_pct > 0.0 {
            base * (1.0 - self.discount_pct.clamp(0.0, 100.0) / 100.0)
        } else {
            base - non_negative(self.discount_amount)
        };
        v.max(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OrderType {
    DineIn,
    #[default]
    Takeaway,
    Delivery,
    Online,
}

impl OrderType {
    pub const ALL: [OrderType; 3] = [OrderType::Takeaway, OrderType::DineIn, OrderType::Delivery];

    pub fn wire(self) -> &'static str {
        match self {
            OrderType::DineIn => "dine_in",
            OrderType::Takeaway => "takeaway",
            OrderType::Delivery => "delivery",
            OrderType::Online => "online",
        }
    }

    pub fn from_wire(s: &str) -> Self {
        match s {
            "dine_in" => OrderType::DineIn,
            "delivery" => OrderType::Delivery,
            "online" => OrderType::Online,
            _ => OrderType::Takeaway,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscountKind {
    Percentage,
    Fixed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderDiscount {
    pub kind: DiscountKind,
    pub value: f64,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Cart {
    pub server_order_id: Option<i64>,
    pub order_number: Option<String>,
    pub order_type: OrderType,
    pub table_id: Option<i64>,
    pub table_number: Option<String>,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub items: Vec<CartLine>,
    pub order_discount: Option<OrderDiscount>,
    /// Only carried by restored held orders; the checkout never charges it.
    pub tip_amount: f64,
    pub notes: String,
    pub kitchen_notes: String,
}

impl Cart {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn add(&mut self, p: ProductInput) {
        let line = CartLine::from_input(p);
        if let Some(existing) = self.items.iter_mut().find(|l| l.line_id == line.line_id) {
            existing.quantity += line.quantity;
        } else {
            self.items.push(line);
        }
    }

    pub fn set_quantity(&mut self, line_id: &str, qty: i64) {
        if qty <= 0 {
            self.remove(line_id);
        } else if let Some(l) = self.items.iter_mut().find(|l| l.line_id == line_id) {
            l.quantity = qty;
        }
    }

    pub fn remove(&mut self, line_id: &str) {
        self.items.retain(|l| l.line_id != line_id);
    }

    pub fn set_note(&mut self, line_id: &str, note: &str) {
        if let Some(l) = self.items.iter_mut().find(|l| l.line_id == line_id) {
            l.notes = note.trim().to_string();
        }
    }

    pub fn set_modifiers(&mut self, line_id: &str, modifiers: Vec<LineModifier>) {
        if let Some(l) = self.items.iter_mut().find(|l| l.line_id == line_id) {
            l.modifiers = modifiers;
        }
    }

    pub fn set_customer(&mut self, id: Option<i64>, name: Option<String>) {
        self.customer_id = id.filter(|i| *i > 0);
        self.customer_name = if self.customer_id.is_some() {
            name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty())
        } else {
            None
        };
    }

    pub fn subtotal(&self) -> f64 {
        self.items.iter().map(CartLine::net).sum()
    }

    fn order_discount_amount(&self) -> f64 {
        match &self.order_discount {
            Some(d) if d.kind == DiscountKind::Percentage => {
                self.subtotal() * d.value.clamp(0.0, 100.0) / 100.0
            }
            Some(d) => non_negative(d.value),
            None => 0.0,
        }
    }

    pub fn discount_total(&self) -> f64 {
        let lines: f64 = self.items.iter().map(|l| l.gross() - l.net()).sum();
        lines + self.order_discount_amount()
    }

    pub fn tax_total(&self) -> f64 {
        let sub = self.subtotal();
        let ratio = match &self.order_discount {
            Some(d) if d.kind == DiscountKind::Percentage => d.value.clamp(0.0, 100.0) / 100.0,
            Some(d) => non_negative(d.value) / if sub == 0.0 { 1.0 } else { sub },
            None => 0.0,
        };
        self.items
            .iter()
            .map(|l| l.net() * (1.0 - ratio) * (l.tax_rate / 100.0))
            .sum()
    }

    pub fn total(&self) -> f64 {
        (self.subtotal() - self.order_discount_amount() + self.tax_total() + self.tip_amount)
            .max(0.0)
    }

    /// What the checkout charges: the total without any stored tip, matching
    /// the tip-free total the server computes from the order lines.
    pub fn charge_total(&self) -> f64 {
        round_cents((self.total() - self.tip_amount).max(0.0))
    }

    pub fn item_count(&self) -> i64 {
        self.items.iter().map(|l| l.quantity).sum()
    }

    /// Lines the plain CreateOrder contract cannot carry (combos, modifiers,
    /// flat line discounts) go through the compat endpoint instead.
    pub fn requires_compat(&self) -> bool {
        self.items
            .iter()
            .any(|l| l.combo_id.is_some() || !l.modifiers.is_empty() || l.discount_amount > 0.0)
    }
}

// ---- Amount entry -------------------------------------------------------------

/// Arabic-Indic and extended digits to ASCII, and the Arabic separators to
/// their Latin equivalents, so an Arabic keyboard can type an amount.
pub fn normalize_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            '\u{066B}' => '.',
            '\u{066C}' => ',',
            other => other,
        })
        .collect()
}

/// Reads typed text as an amount in a locale whose decimal separator is
/// `decimal`. A foreign separator followed by exactly three digits is a
/// thousands group; otherwise it is the decimal point, so "12,50" is never
/// read as 1250. Returns `None` for blank or unreadable text.
pub fn parse_amount(text: &str, decimal: char) -> Option<f64> {
    let text = normalize_digits(text);
    let negative = text.trim_start().starts_with('-');
    let body: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    let other: String = text
        .chars()
        .filter(|c| {
            !c.is_ascii_digit() && !matches!(c, '.' | ',' | '-' | '+') && !c.is_whitespace()
        })
        .collect();
    if body.is_empty() || !other.is_empty() || !body.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let at = body.rfind(['.', ',']);
    let (whole, fraction) = match at {
        Some(i) => {
            let sep = body[i..].chars().next().unwrap_or('.');
            let tail = &body[i + 1..];
            let grouping =
                sep != decimal && tail.len() == 3 && tail.chars().all(|c| c.is_ascii_digit());
            if grouping {
                (body.as_str(), "")
            } else {
                (&body[..i], tail)
            }
        }
        None => (body.as_str(), ""),
    };
    let strip = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    let raw = format!("{}.{}", strip(whole), strip(fraction));
    let raw = if raw.starts_with('.') {
        format!("0{raw}")
    } else {
        raw
    };
    raw.trim_end_matches('.')
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| if negative { -v } else { v })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CashTender {
    pub received: f64,
    pub change: Option<f64>,
    pub can_charge: bool,
}

pub fn cash_tender(received: Option<f64>, total_due: f64) -> CashTender {
    let received = received.filter(|v| *v > 0.0).unwrap_or(0.0);
    let due = non_negative(total_due);
    let can_charge = due > 0.0 && received + 1e-9 >= due;
    CashTender {
        received,
        change: can_charge.then(|| round_cents(received - due)),
        can_charge,
    }
}

/// Quick-tender buttons: exact, then the next round notes above the total.
pub fn quick_cash_amounts(total: f64) -> Vec<f64> {
    let total = round_cents(non_negative(total));
    let mut out = vec![total];
    for step in [5.0, 10.0, 20.0, 50.0, 100.0] {
        let v = (total / step).ceil() * step;
        if v > total && !out.iter().any(|x| (x - v).abs() < 0.001) {
            out.push(v);
        }
        if out.len() >= 4 {
            break;
        }
    }
    out
}

/// Evenly splits `total` over `seats`, giving the rounding remainder to the
/// first seat.
pub fn split_evenly(total: f64, seats: usize) -> Vec<f64> {
    if !total.is_finite() || total < 0.0 {
        return vec![];
    }
    if seats <= 1 {
        return vec![round_cents(total)];
    }
    let per = ((total * 100.0) / seats as f64).floor() / 100.0;
    let rest = round_cents(total - per * seats as f64);
    let mut out = vec![round_cents(per + rest)];
    out.extend(std::iter::repeat_n(per, seats - 1));
    out
}

/// Groups line indexes by their seat, keeping only non-empty seats.
pub fn seat_groups(assignments: &[usize], seats: usize) -> Vec<Vec<usize>> {
    (0..seats)
        .map(|s| {
            assignments
                .iter()
                .enumerate()
                .filter(|(_, a)| **a == s)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        })
        .filter(|g| !g.is_empty())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tender {
    pub method: String,
    pub amount: f64,
    #[serde(default)]
    pub reference: String,
}

/// The single payment ProcessPayment records for several tenders: their sum,
/// under the method that carried the most money (first one wins a tie).
pub fn collapse_tenders(tenders: &[Tender]) -> Option<(String, f64)> {
    let mut totals: Vec<(String, f64)> = vec![];
    for t in tenders.iter().filter(|t| t.amount > 0.0) {
        match totals.iter_mut().find(|(m, _)| *m == t.method) {
            Some((_, a)) => *a += t.amount,
            None => totals.push((t.method.clone(), t.amount)),
        }
    }
    let sum = round_cents(totals.iter().map(|(_, a)| a).sum());
    let mut best: Option<&(String, f64)> = None;
    for entry in &totals {
        if best.is_none_or(|b| entry.1 > b.1 + 1e-9) {
            best = Some(entry);
        }
    }
    best.map(|(m, _)| (m.clone(), sum))
}

/// The total the server computes for a CreateOrder payload, mirroring its
/// `ComputeTotals` operation for operation (`subtotal - subtotal * p`,
/// `subtotal + tax`, then two decimals).
pub fn payload_total(lines: &[(f64, f64, f64, f64)]) -> f64 {
    let mut subtotal = 0.0;
    let mut tax = 0.0;
    for (unit, qty, pct, rate) in lines {
        let line = unit * qty;
        let after = line - line * (pct / 100.0);
        subtotal += after;
        tax += after * (rate / 100.0);
    }
    format!("{:.2}", subtotal + tax).parse().unwrap_or(0.0)
}

// ---- Identifiers ------------------------------------------------------------

/// What the receipt prints big and the pager calls an order: the digits after
/// the last separator ("ORD-20261201-0042" → "42"); anything else stays whole.
pub fn short_order_number(number: &str) -> String {
    let s = number.trim();
    let chars: Vec<char> = s.chars().collect();
    let mut start = chars.len();
    while start > 0 && chars[start - 1].is_ascii_digit() {
        start -= 1;
    }
    if start == chars.len() || start == 0 || chars[start - 1].is_alphabetic() {
        return chars.iter().take(40).collect();
    }
    let digits: String = chars[start..].iter().collect();
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() {
        "0".into()
    } else {
        trimmed.into()
    }
}

pub const PIN_MIN: usize = 6;
pub const PIN_MAX: usize = 12;
const PIN_LEGACY: usize = 4;

/// A PIN the server accepts when one is set or rotated.
pub fn is_new_pin(pin: &str) -> bool {
    pin.chars().all(|c| c.is_ascii_digit()) && (PIN_MIN..=PIN_MAX).contains(&pin.len())
}

/// Worth sending to verify: legacy 4-digit PINs still sign in.
pub fn is_verifiable_pin(pin: &str) -> bool {
    !pin.is_empty()
        && pin.chars().all(|c| c.is_ascii_digit())
        && (PIN_LEGACY..=PIN_MAX).contains(&pin.len())
}

/// `GC-XXXX-XXXX` from an unambiguous alphabet.
pub fn gift_card_code(random: [u8; 8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let c: String = random
        .iter()
        .map(|b| ALPHABET[(*b as usize) % 32] as char)
        .collect();
    format!("GC-{}-{}", &c[..4], &c[4..])
}

pub fn new_key() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn short_id(prefix: &str) -> String {
    format!(
        "{prefix}{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    )
}

/// Loyalty points earned for a total: `floor(total × points_per_dollar)`.
pub fn loyalty_points(total: f64, per_dollar: f64) -> i32 {
    if !total.is_finite() || !per_dollar.is_finite() || total <= 0.0 || per_dollar <= 0.0 {
        return 0;
    }
    (total * per_dollar).floor().min(i32::MAX as f64) as i32
}

#[cfg(test)]
mod tests {
    use super::{
        cash_tender, collapse_tenders, is_new_pin, is_verifiable_pin, line_key, loyalty_points,
        parse_amount, payload_total, quick_cash_amounts, seat_groups, short_order_number,
        split_evenly, Cart, DiscountKind, LineModifier, OrderDiscount, ProductInput, Tender,
    };

    fn product(id: i64, price: f64, tax: f64) -> ProductInput {
        ProductInput {
            product_id: id,
            name: format!("P{id}"),
            unit_price: price,
            quantity: 1,
            tax_rate: tax,
            ..Default::default()
        }
    }

    #[test]
    fn same_product_and_extras_stack_on_one_line() {
        let mut cart = Cart::default();
        cart.add(product(1, 2.5, 0.0));
        cart.add(product(1, 2.5, 0.0));
        let mut with_mod = product(1, 2.5, 0.0);
        with_mod.modifiers = vec![LineModifier {
            id: 9,
            name: "Oat".into(),
            price_delta: 0.5,
        }];
        cart.add(with_mod.clone());
        assert_eq!(cart.items.len(), 2);
        assert_eq!(cart.items[0].quantity, 2);
        assert_ne!(line_key(&product(1, 2.5, 0.0)), line_key(&with_mod));
        assert!((cart.subtotal() - 8.0).abs() < 1e-9);
        assert!(cart.requires_compat());
        cart.set_quantity(&cart.items[0].line_id.clone(), 0);
        assert_eq!(cart.items.len(), 1);
    }

    #[test]
    fn totals_apply_line_and_order_discounts_before_tax() {
        let mut cart = Cart::default();
        cart.add(product(1, 10.0, 10.0));
        cart.add(product(2, 20.0, 0.0));
        cart.items[0].discount_pct = 50.0;
        // net: 5 + 20 = 25; tax 0.5
        assert!((cart.subtotal() - 25.0).abs() < 1e-9);
        assert!((cart.tax_total() - 0.5).abs() < 1e-9);
        cart.order_discount = Some(OrderDiscount {
            kind: DiscountKind::Percentage,
            value: 10.0,
            reason: String::new(),
        });
        // order discount 2.5; tax scales by 0.9 → 0.45
        assert!((cart.total() - (25.0 - 2.5 + 0.45)).abs() < 1e-9);
        assert!((cart.discount_total() - 7.5).abs() < 1e-9);
        cart.order_discount = Some(OrderDiscount {
            kind: DiscountKind::Fixed,
            value: 100.0,
            reason: String::new(),
        });
        assert_eq!(cart.total(), 0.0);
    }

    #[test]
    fn stored_tip_is_never_charged() {
        let mut cart = Cart::default();
        cart.add(product(1, 10.0, 0.0));
        cart.tip_amount = 3.0;
        assert!((cart.total() - 13.0).abs() < 1e-9);
        assert_eq!(cart.charge_total(), 10.0);
    }

    #[test]
    fn reads_amounts_in_either_convention() {
        assert_eq!(parse_amount("12,50", ','), Some(12.5));
        assert_eq!(parse_amount("12,50", '.'), Some(12.5));
        assert_eq!(parse_amount("1,234", '.'), Some(1234.0));
        assert_eq!(parse_amount("1.234,5", ','), Some(1234.5));
        assert_eq!(parse_amount("1.234", ','), Some(1234.0));
        assert_eq!(parse_amount("١٢٫٥", '.'), Some(12.5));
        assert_eq!(parse_amount("  ", '.'), None);
        assert_eq!(parse_amount("abc", '.'), None);
        assert_eq!(parse_amount("-3", '.'), Some(-3.0));
    }

    #[test]
    fn cash_change_and_quick_amounts() {
        let t = cash_tender(Some(20.0), 13.27);
        assert!(t.can_charge);
        assert_eq!(t.change, Some(6.73));
        assert!(!cash_tender(Some(10.0), 13.27).can_charge);
        assert!(!cash_tender(None, 0.0).can_charge);
        assert_eq!(quick_cash_amounts(13.27), vec![13.27, 15.0, 20.0, 50.0]);
    }

    #[test]
    fn splits_and_seat_groups() {
        assert_eq!(split_evenly(10.0, 3), vec![3.34, 3.33, 3.33]);
        assert_eq!(split_evenly(9.0, 1), vec![9.0]);
        assert_eq!(
            seat_groups(&[0, 1, 0, 2], 4),
            vec![vec![0, 2], vec![1], vec![3]]
        );
    }

    #[test]
    fn tenders_collapse_to_dominant_method() {
        let t = |m: &str, a: f64| Tender {
            method: m.into(),
            amount: a,
            reference: String::new(),
        };
        assert_eq!(
            collapse_tenders(&[t("cash", 5.0), t("card", 7.0), t("cash", 3.0)]),
            Some(("cash".into(), 15.0))
        );
        assert_eq!(
            collapse_tenders(&[t("card", 5.0), t("cash", 5.0)]),
            Some(("card".into(), 10.0))
        );
        assert_eq!(collapse_tenders(&[]), None);
    }

    #[test]
    fn payload_total_matches_server_rounding() {
        assert_eq!(
            payload_total(&[(3.35, 3.0, 0.0, 10.0), (1.0, 1.0, 50.0, 0.0)]),
            11.56
        );
    }

    #[test]
    fn identifiers_and_pins() {
        assert_eq!(short_order_number("ORD-20261201-0042"), "42");
        assert_eq!(short_order_number("A17"), "A17");
        assert_eq!(short_order_number("42"), "42");
        assert!(is_verifiable_pin("1234"));
        assert!(!is_new_pin("1234"));
        assert!(is_new_pin("123456"));
        assert!(!is_verifiable_pin("12a4"));
        assert_eq!(loyalty_points(12.9, 1.0), 12);
        assert_eq!(loyalty_points(-1.0, 1.0), 0);
    }
}
