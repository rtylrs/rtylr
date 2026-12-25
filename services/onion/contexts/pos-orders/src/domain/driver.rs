use super::{resume::Failure, settlement::within};
use onion_platform::auth::PosLocationScope;

/// A staff member who takes delivery orders, as the order's location names them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Driver {
    pub user: i64,
    pub name: String,
}

pub struct DriverChange {
    /// `None` clears the driver.
    pub driver: Option<i64>,
    /// Where the caller may change orders.
    pub scope: PosLocationScope,
}

impl DriverChange {
    pub fn authorize(&self, location: i64) -> Result<(), Failure> {
        within(&self.scope, location)
    }
}

/// Only a delivery order nobody has paid yet can get, change or lose a driver.
pub fn driver_open(kind: &str, status: &str, payment: &str) -> Result<(), Failure> {
    if kind != "delivery" {
        return Err(Failure::Conflict("Only a delivery order can have a driver"));
    }
    if matches!(status, "voided" | "cancelled" | "refunded") || payment == "refunded" {
        return Err(Failure::Conflict(
            "The driver cannot change on a cancelled, voided or refunded order",
        ));
    }
    if status == "paid" || !matches!(payment, "" | "unpaid") {
        return Err(Failure::Conflict(
            "The driver cannot change once the order is paid",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unpaid_live_delivery_orders_take_a_driver() {
        for status in [
            "pending",
            "confirmed",
            "preparing",
            "ready",
            "served",
            "held",
        ] {
            assert!(
                driver_open("delivery", status, "unpaid").is_ok(),
                "{status}"
            );
        }
        for (kind, status, payment) in [
            ("takeaway", "pending", "unpaid"),
            ("online", "pending", "unpaid"),
            ("delivery", "paid", "unpaid"),
            ("delivery", "served", "paid"),
            ("delivery", "pending", "partial"),
            ("delivery", "cancelled", "unpaid"),
            ("delivery", "voided", "unpaid"),
            ("delivery", "refunded", "refunded"),
        ] {
            assert!(
                matches!(
                    driver_open(kind, status, payment),
                    Err(Failure::Conflict(_))
                ),
                "{kind} {status} {payment}"
            );
        }
    }
}
