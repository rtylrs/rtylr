//! What the register keeps per location on this device: the cash drawer,
//! printed receipts, held carts and the cart in progress.

use crate::model::{round_cents, Cart};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MovementKind {
    Float,
    Drop,
    PaidOut,
    PaidIn,
    Sale,
    Refund,
}

impl MovementKind {
    pub fn key(self) -> &'static str {
        match self {
            MovementKind::Float => "float",
            MovementKind::Drop => "drop",
            MovementKind::PaidOut => "paidOut",
            MovementKind::PaidIn => "paidIn",
            MovementKind::Sale => "sale",
            MovementKind::Refund => "refund",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CashMovement {
    pub id: String,
    pub kind: MovementKind,
    pub amount: f64,
    #[serde(default)]
    pub reason: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Drawer {
    pub session_id: Option<i64>,
    pub opening_float: f64,
    /// Newest first.
    pub movements: Vec<CashMovement>,
    pub opened: bool,
}

pub fn now_rfc3339() -> String {
    jiff::Timestamp::now().to_string()
}

impl Drawer {
    pub fn open(&mut self, opening_float: f64) {
        *self = Drawer {
            session_id: None,
            opening_float: opening_float.max(0.0),
            movements: vec![],
            opened: true,
        };
    }

    pub fn close(&mut self) {
        self.opened = false;
        self.session_id = None;
    }

    /// Adopts the server's open session. A drawer already tracking it keeps
    /// its movements; a different session starts a fresh drawer.
    pub fn sync_session(&mut self, session_id: i64, opening_float: Option<f64>) {
        if session_id <= 0 {
            return;
        }
        let float = opening_float.map(|f| f.max(0.0));
        if self.session_id == Some(session_id) {
            self.opened = true;
            if let (Some(f), true) = (float, self.movements.is_empty()) {
                self.opening_float = f;
            }
        } else if self.session_id.is_none() && self.opened {
            self.session_id = Some(session_id);
            if let (Some(f), true) = (float, self.opening_float == 0.0) {
                self.opening_float = f;
            }
        } else {
            *self = Drawer {
                session_id: Some(session_id),
                opening_float: float.unwrap_or(0.0),
                movements: vec![],
                opened: true,
            };
        }
    }

    pub fn record(&mut self, kind: MovementKind, amount: f64, reason: impl Into<String>) {
        let amount = if amount.is_finite() && amount > 0.0 {
            amount
        } else {
            0.0
        };
        self.movements.insert(
            0,
            CashMovement {
                id: crate::model::short_id("mv_"),
                kind,
                amount,
                reason: reason.into(),
                at: now_rfc3339(),
            },
        );
    }

    pub fn sum(&self, kind: MovementKind, date: Option<&str>) -> f64 {
        self.movements
            .iter()
            .filter(|m| m.kind == kind && date.is_none_or(|d| m.at.starts_with(d)))
            .map(|m| m.amount)
            .sum()
    }

    /// Float + sales + paid-in − drops − paid-out − cash refunds.
    pub fn expected_cash(&self) -> f64 {
        let delta: f64 = self
            .movements
            .iter()
            .map(|m| match m.kind {
                MovementKind::PaidIn | MovementKind::Sale => m.amount,
                MovementKind::PaidOut | MovementKind::Drop | MovementKind::Refund => -m.amount,
                MovementKind::Float => 0.0,
            })
            .sum();
        round_cents(self.opening_float + delta)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ReceiptLine {
    pub name: String,
    pub quantity: f64,
    /// Including modifiers, so `quantity × unit_price` is the line's gross.
    pub unit_price: f64,
    pub modifiers: Vec<String>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LocalReceipt {
    pub id: String,
    /// Server order id once known.
    pub order_id: Option<i64>,
    pub local_order_id: String,
    pub order_number: Option<String>,
    pub order_type: String,
    pub table_number: Option<String>,
    pub cashier: String,
    pub customer_name: Option<String>,
    pub counter_ticket_order_id: Option<i64>,
    pub items: Vec<ReceiptLine>,
    pub subtotal: f64,
    pub discount: f64,
    pub tax: f64,
    pub total: f64,
    pub payment_method: String,
    /// Card and QR sales rest on the cashier's word; receipts say so.
    pub attested: bool,
    pub amount_paid: f64,
    pub change_due: f64,
    pub printed_at: String,
    /// Sold offline and waiting in the queue.
    pub queued: bool,
    pub emailed: bool,
}

impl LocalReceipt {
    pub fn display_number(&self) -> String {
        match (&self.order_number, self.order_id) {
            (Some(n), _) if !n.is_empty() => n.clone(),
            (_, Some(id)) => id.to_string(),
            _ => self.local_order_id.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeldOrder {
    pub id: String,
    pub label: String,
    pub cart: Cart,
    pub created_at: String,
}

pub const MAX_RECEIPTS: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LocalData {
    pub drawer: Drawer,
    /// Newest first, capped at [`MAX_RECEIPTS`].
    pub receipts: Vec<LocalReceipt>,
    pub held: Vec<HeldOrder>,
    pub cart: Cart,
}

impl LocalData {
    pub fn add_receipt(&mut self, r: LocalReceipt) {
        self.receipts.insert(0, r);
        self.receipts.truncate(MAX_RECEIPTS);
    }
}

#[cfg(test)]
mod tests {
    use super::{Drawer, LocalData, LocalReceipt, MovementKind, MAX_RECEIPTS};

    #[test]
    fn expected_cash_follows_movements() {
        let mut d = Drawer::default();
        d.open(100.0);
        d.record(MovementKind::Sale, 25.5, "o1");
        d.record(MovementKind::Drop, 50.0, "safe");
        d.record(MovementKind::PaidIn, 10.0, "change");
        d.record(MovementKind::PaidOut, 5.0, "milk");
        d.record(MovementKind::Refund, 0.5, "o1");
        assert_eq!(d.expected_cash(), 80.0);
    }

    #[test]
    fn session_sync_keeps_or_resets_the_drawer() {
        let mut d = Drawer::default();
        d.open(20.0);
        d.record(MovementKind::Sale, 5.0, "x");
        d.sync_session(7, Some(99.0));
        assert_eq!(
            (d.session_id, d.opening_float, d.movements.len()),
            (Some(7), 20.0, 1)
        );
        d.sync_session(7, Some(30.0));
        assert_eq!(d.opening_float, 20.0, "movements exist; float stays");
        d.sync_session(8, Some(30.0));
        assert_eq!(
            (d.session_id, d.opening_float, d.movements.len()),
            (Some(8), 30.0, 0)
        );
    }

    #[test]
    fn receipts_are_capped_newest_first() {
        let mut l = LocalData::default();
        for i in 0..(MAX_RECEIPTS + 5) {
            l.add_receipt(LocalReceipt {
                id: i.to_string(),
                ..Default::default()
            });
        }
        assert_eq!(l.receipts.len(), MAX_RECEIPTS);
        assert_eq!(l.receipts[0].id, (MAX_RECEIPTS + 4).to_string());
    }
}
