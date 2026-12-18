use super::resume::Failure;

pub struct Reversal {
    pub reason: String,
    pub note: String,
    pub refund: Option<Refund>,
}
pub struct Refund {
    pub amount: f64,
    pub approval: &'static str,
}
pub fn voidable(status: &str, payment: &str) -> Result<bool, Failure> {
    if matches!(payment, "partial" | "paid" | "refunded") || matches!(status, "paid" | "refunded") {
        return Err(Failure::Conflict("Order is already paid"));
    }
    if status == "cancelled" {
        return Err(Failure::Conflict(
            "Order cannot be voided in its current status",
        ));
    }
    Ok(status != "voided")
}
pub fn refundable(status: &str, payment: &str, method: &str) -> Result<(), Failure> {
    if method == "on_account" {
        return Err(Failure::Conflict(
            "This order is on the customer's account, so it is not refunded from the drawer",
        ));
    }
    if matches!(status, "voided" | "cancelled") {
        return Err(Failure::Internal);
    }
    if !matches!(payment, "paid" | "refunded") {
        return Err(Failure::Conflict("Order has not been paid"));
    }
    Ok(())
}
impl Refund {
    pub fn check(
        &self,
        total: i64,
        paid: i64,
        change: i64,
        prior: i64,
    ) -> Result<(i64, bool), Failure> {
        let cap = total.max(paid.checked_sub(change).ok_or(Failure::Internal)?);
        let cents = (self.amount * 100.0).round() as i64;
        if cap <= 0 || cents <= 0 {
            return Err(Failure::Internal);
        }
        let remaining = cap.checked_sub(prior).ok_or(Failure::Internal)?;
        if cents > remaining {
            return Err(Failure::Invalid("Refund exceeds order total"));
        }
        Ok((cents, cents == remaining))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refunds_compare_the_stored_cent_amount_against_net_tender() {
        let refund = Refund {
            amount: 0.27,
            approval: "",
        };
        assert_eq!(refund.check(30, 100, 70, 3).ok(), Some((27, true)));
        assert_eq!(refund.check(30, 100, 69, 3).ok(), Some((27, false)));
        assert!(refund.check(30, 100, 70, 4).is_err());
        assert!(Refund {
            amount: 0.004,
            approval: ""
        }
        .check(30, 30, 0, 0)
        .is_err());
    }
    #[test]
    fn closed_orders_cannot_be_paid_out_twice() {
        assert!(refundable("voided", "paid", "cash").is_err());
        assert!(refundable("paid", "paid", "on_account").is_err());
        assert!(voidable("pending", "partial").is_err());
        assert!(voidable("paid", "unpaid").is_err());
        assert_eq!(voidable("voided", "unpaid").ok(), Some(false));
    }
}
