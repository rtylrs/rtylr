use crate::wire::PurchaseOrderItem;
use onion_erp_stock_transfers::infrastructure::adjustment::{self, ReceiptLine};
use std::collections::{BTreeMap, HashMap};
#[derive(Debug)]
pub enum Error {
    Missing,
    Reference,
    CurrencyDisabled,
    Received,
    Approved,
    SelfApproval,
    NotDraft,
    /// The order total, with its stored tax, would not fit its column.
    TooLarge,
    Invalid,
    Quantity(String),
    Stock(adjustment::Error),
    Storage,
}
impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
impl From<adjustment::Error> for Error {
    fn from(e: adjustment::Error) -> Self {
        Self::Stock(e)
    }
}
pub struct Actor<'a> {
    pub business: i64,
    pub id: i64,
    pub ip: &'a str,
}
pub fn transition(old: &str, next: &str, approving: bool) -> Result<bool, Error> {
    if approving && old == "approved" {
        return Err(Error::Approved);
    }
    if old == next {
        return Ok(false);
    }
    if old == "received" {
        return Err(Error::Received);
    }
    if matches!(
        (old, next),
        ("draft", "sent" | "approved" | "cancelled")
            | ("sent", "approved" | "cancelled")
            | ("approved" | "partial", "cancelled")
    ) || approving && old == "partial" && next == "approved"
    {
        return Ok(true);
    }
    Err(Error::Invalid)
}
pub struct Plan {
    pub updates: Vec<(i64, f64)>,
    pub lines: BTreeMap<i64, ReceiptLine>,
    pub status: &'static str,
}
pub fn plan(stored: &[PurchaseOrderItem], submitted: &[PurchaseOrderItem]) -> Result<Plan, Error> {
    let mut input = HashMap::new();
    for line in submitted {
        if line.quantity_received < 0. {
            return Err(Error::Quantity(format!(
                "item {} must not be negative",
                line.id
            )));
        }
        input.insert(line.id, line.quantity_received);
    }
    let mut out = Plan {
        updates: vec![],
        lines: BTreeMap::new(),
        status: "received",
    };
    let mut ordered: Vec<_> = stored.iter().collect();
    ordered.sort_by_key(|item| item.product_id);
    for line in ordered {
        let id = line.id;
        let qty = if submitted.is_empty() {
            line.quantity_ordered
        } else {
            *input
                .get(&id)
                .ok_or_else(|| Error::Quantity(format!("missing quantity for item {id}")))?
        };
        if qty > line.quantity_ordered {
            return Err(Error::Quantity(format!(
                "item {id} cannot exceed the ordered quantity {}",
                line.quantity_ordered
            )));
        }
        if qty < line.quantity_ordered {
            out.status = "partial"
        }
        let delta = qty - line.quantity_received;
        if delta < 0. {
            return Err(Error::Quantity(format!(
                "item {id} cannot decrease from {}",
                line.quantity_received
            )));
        }
        out.updates.push((id, qty));
        if delta == 0. {
            continue;
        }
        let r = out.lines.entry(line.product_id).or_insert(ReceiptLine {
            product: line.product_id,
            quantity: 0.,
            cost: 0.,
        });
        let total = r.quantity * r.cost + delta * line.unit_cost;
        r.quantity += delta;
        r.cost = total / r.quantity;
    }
    Ok(out)
}

/// How the order page names a recorded change. Receiving that leaves lines short is a
/// partial receipt; a status change the page has no name for is `other`.
pub fn history_kind(action: &str, status: Option<&str>) -> &'static str {
    match (action, status) {
        ("created", _) => "created",
        ("items_changed", _) => "edited",
        ("approved", _) | ("status_changed", Some("approved")) => "approved",
        ("received", Some("partial")) => "partially_received",
        ("received", _) => "received",
        ("status_changed", Some("sent")) => "sent",
        ("status_changed", Some("cancelled")) => "cancelled",
        _ => "other",
    }
}
