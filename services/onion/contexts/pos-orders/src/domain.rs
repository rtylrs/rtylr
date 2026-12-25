pub struct Snapshot {
    pub id: i64,
    pub location: i64,
    pub number: String,
    pub status: String,
    pub payment_status: String,
    pub item_statuses: Vec<String>,
    pub menu_items: Vec<i64>,
}

pub enum OrderError {
    Missing,
    InvalidStatus,
    RequiresWorkflow,
    Internal,
}

pub fn direct_status(status: &str) -> Result<(), OrderError> {
    match status {
        "pending" | "confirmed" | "preparing" | "ready" | "served" | "cancelled" | "held" => Ok(()),
        "paid" | "refunded" | "voided" => Err(OrderError::RequiresWorkflow),
        _ => Err(OrderError::InvalidStatus),
    }
}
pub use voxie_contracts::contracts::pos::orders::v1::types::{
    ListOrdersRequest, ListOrdersResponse, Order, OrderItem,
};

pub fn receipt_suffix(raw: &str) -> Option<String> {
    let digits = raw.strip_prefix('#').unwrap_or(raw);
    if digits.len() > 9 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits = digits.trim_start_matches('0');
    (!digits.is_empty()).then(|| format!("{digits:0>4}"))
}
pub struct PricedLine {
    pub menu_item_id: i64,
    pub name: String,
    pub quantity: f64,
    pub price: f64,
    pub tax_rate: f64,
    pub notes: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checkout_taxes_fractional_lines_before_rounding() {
        let req = voxie_contracts::contracts::pos::orders::v1::types::CreatePublicOrderRequest {
            fulfillment_mode: Some("pickup".into()),
            notes: "Ring bell".into(),
            currency_code: Some("EUR".into()),
            ..Default::default()
        };
        let line = |price, quantity, tax_rate| PricedLine {
            menu_item_id: 4,
            name: "Coffee".into(),
            price,
            quantity,
            tax_rate,
            notes: String::new(),
        };
        let sale = PublicSale {
            request: &req,
            lines: vec![line(0.04, 1.0, 10.0), line(0.08, 0.5, 10.0)],
        };
        let (subtotal, tax) = sale.totals();
        assert_eq!(format!("{:.2}", subtotal + tax), "0.09");
        assert_eq!(sale.notes(), "Ring bell\nDisplay currency: EUR");
        assert_eq!(sale.order_type(), "takeaway");
    }
}

pub struct PublicSale<'a> {
    pub request: &'a voxie_contracts::contracts::pos::orders::v1::types::CreatePublicOrderRequest,
    pub lines: Vec<PricedLine>,
}

impl PublicSale<'_> {
    pub fn totals(&self) -> (f64, f64) {
        let mut subtotal = 0.0;
        let mut tax = 0.0;
        for line in &self.lines {
            let amount = (line.price * line.quantity).max(0.0);
            subtotal += amount;
            tax += amount * (line.tax_rate / 100.0);
        }
        (subtotal, tax)
    }
    pub fn notes(&self) -> String {
        let mut notes = self.request.notes.clone();
        for (prefix, value) in [
            ("Delivery address: ", &self.request.delivery_address),
            ("Display currency: ", &self.request.currency_code),
        ] {
            if let Some(value) = value.as_deref().filter(|v| !v.is_empty()) {
                if !notes.is_empty() {
                    notes.push('\n')
                }
                notes.push_str(prefix);
                notes.push_str(value);
            }
        }
        notes
    }
    pub fn order_type(&self) -> &'static str {
        match self.request.fulfillment_mode.as_deref() {
            Some("dine_in") => "dine_in",
            Some("takeaway" | "pickup" | "self_service") => "takeaway",
            Some("delivery") => "delivery",
            _ => "online",
        }
    }
}
pub mod adjustments;
pub mod cash;
pub mod driver;
pub fn register_page(page: i32, size: i32, cap: i32) -> (i64, i64) {
    let limit = if (1..=cap).contains(&size) { size } else { cap };
    let page = page.clamp(1, i32::MAX / limit);
    (limit.into(), ((page - 1) * limit).into())
}
pub mod resume;
pub mod settlement;
