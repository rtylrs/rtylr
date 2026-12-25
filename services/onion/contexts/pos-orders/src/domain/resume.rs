use serde::Deserialize;

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Edit {
    pub order_id: i64,
    pub table_id: i64,
    pub location_id: i64,
    pub r#type: String,
    pub customer_id: i64,
    pub customer_name: String,
    pub notes: String,
    pub kitchen_notes: String,
    pub items: Vec<Line>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct RegisterSale {
    pub session_id: i64,
    pub payment_method: String,
    #[serde(flatten)]
    pub edit: Edit,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Line {
    pub menu_item_id: i64,
    pub combo_id: i64,
    pub modifier_ids: Option<Vec<i64>>,
    pub name: String,
    pub sku: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub discount_pct: f64,
    pub discount_amount: f64,
    pub tax_rate: f64,
    pub notes: String,
}
pub fn valid_type(kind: &str) -> bool {
    matches!(kind, "dine_in" | "takeaway" | "delivery" | "online")
}
impl Edit {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.r#type.is_empty() && !valid_type(&self.r#type) {
            return Err("Unsupported order type");
        }
        if self.items.is_empty() {
            return Err("Order must have at least one item");
        }
        for line in &self.items {
            if !line.quantity.is_finite() || line.quantity <= 0.0 {
                return Err("Item quantity must be positive");
            }
            if line.menu_item_id <= 0 && line.combo_id <= 0 {
                return Err("Each item must reference a menu item or combo");
            }
            if line.menu_item_id > 0 && line.combo_id > 0 {
                return Err("Each item cannot reference both a menu item and combo");
            }
            if line.unit_price < 0.0
                || !(0.0..=100.0).contains(&line.discount_pct)
                || line.discount_amount < 0.0
                || line.tax_rate < 0.0
            {
                return Err("Invalid order item amounts");
            }
            if line.modifier_ids.iter().flatten().any(|id| *id <= 0) {
                return Err("Modifier ids must be positive");
            }
        }
        Ok(())
    }
    pub fn totals(&self, discount: f64) -> (f64, f64, f64) {
        let mut subtotal = 0.0;
        let mut tax = 0.0;
        for item in &self.items {
            let gross = item.unit_price * item.quantity;
            let net = (gross - gross * (item.discount_pct / 100.0) - item.discount_amount).max(0.0);
            subtotal += net;
            tax += net * (item.tax_rate / 100.0);
        }
        let discount = discount.max(0.0).min(subtotal);
        if subtotal > 0.0 {
            tax *= 1.0 - discount / subtotal
        }
        (subtotal, tax, (subtotal - discount + tax).max(0.0))
    }
}
impl Line {
    pub fn amounts(&self) -> (f64, f64) {
        let gross = self.unit_price * self.quantity;
        let discount = (gross * self.discount_pct / 100.0 + self.discount_amount).min(gross);
        let net = gross - discount;
        (discount, net + net * self.tax_rate / 100.0)
    }
}

#[derive(Default, serde::Serialize)]
pub struct MissingPrices {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failing_menu_item_ids: Vec<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failing_combo_ids: Vec<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failing_modifier_ids: Vec<i64>,
}
#[derive(Debug)]
pub enum Refusal {
    Invalid,
    Expired,
    Location,
    Device,
    Denied,
    Unavailable,
    /// The PIN user has no active place on the roster at this location.
    Roster,
    /// The roster could not be read.
    Unchecked,
}
pub enum Failure {
    Cash(String),
    Invalid(&'static str),
    Conflict(&'static str),
    SessionCheck,
    ClosedSession,
    /// A cash refund needs the caller's open register at the order's location.
    RefundDrawer,
    GiftRefund,
    Duplicate,
    Missing(&'static str),
    Locked,
    Discount,
    Limit,
    Prices(MissingPrices),
    /// The PIN user's own POS settings do not allow this.
    Setting(&'static str),
    Actor(Refusal),
    Internal,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn register_sale_keeps_combo_and_modifier_inputs_for_repricing() {
        let mut sale:RegisterSale=serde_json::from_str(r#"{"session_id":42,"location_id":7,"type":"takeaway","items":[{"combo_id":12,"modifier_ids":[4,9],"quantity":2}]}"#).unwrap();
        assert_eq!((sale.session_id, sale.edit.location_id), (42, 7));
        assert!(sale.edit.validate().is_ok());
        assert_eq!(
            sale.edit.items[0].modifier_ids.as_deref(),
            Some([4, 9].as_slice())
        );
        sale.edit.items[0].menu_item_id = 5;
        assert_eq!(
            sale.edit.validate(),
            Err("Each item cannot reference both a menu item and combo")
        );
    }
    #[test]
    fn changing_quantity_reapplies_and_caps_the_existing_discount() {
        let edit = Edit {
            items: vec![Line {
                quantity: 2.0,
                unit_price: 10.0,
                discount_pct: 25.0,
                discount_amount: 5.0,
                tax_rate: 20.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(edit.items[0].amounts(), (10.0, 12.0));
        assert_eq!(edit.totals(5.0), (10.0, 1.0, 6.0));
        assert_eq!(edit.totals(25.0), (10.0, 0.0, 0.0));
    }
}
