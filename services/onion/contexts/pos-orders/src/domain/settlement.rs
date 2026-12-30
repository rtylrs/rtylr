use super::resume::{Failure, Refusal};
use onion_platform::auth::PosLocationScope;

pub struct Tender {
    pub paid: f64,
    pub change: f64,
    pub drawer: f64,
}

/// The name an order stores for the payment method a till sends. A till says "qr"
/// for QR Pay, which is online, and "other" for the largest part of a payment in
/// several parts, which is stored as split, as with a gift card.
pub fn stored_method(sent: &str) -> Result<&'static str, Failure> {
    // The column takes capitals and spaces at the end too.
    match sent.trim_end_matches(' ').to_ascii_lowercase().as_str() {
        "cash" => Ok("cash"),
        "card" => Ok("card"),
        "online" | "qr" => Ok("online"),
        "split" | "other" => Ok("split"),
        "on_account" => Ok("on_account"),
        _ => Err(Failure::Invalid("Unsupported payment method")),
    }
}

/// An amount in cents, rounded the way an order's total is stored: a till may add
/// up prices and tax to 1.665 where the order says 1.67.
fn cents(amount: f64) -> f64 {
    format!("{amount:.2}").parse().unwrap_or(amount)
}

pub fn tender(
    status: &str,
    payment: &str,
    total: f64,
    method: &str,
    paid: f64,
    cash: Option<f64>,
) -> Result<Tender, Failure> {
    if payment == "paid" || status == "paid" {
        return Err(Failure::Conflict("Order is already paid"));
    }
    if payment == "refunded" || matches!(status, "voided" | "cancelled" | "refunded") {
        return Err(Failure::Internal);
    }
    let mismatch = Failure::Invalid("Cash part does not match the payment method");
    if method == "on_account" {
        if total < 0.005 {
            return Err(Failure::Invalid(
                "This order owes nothing, so there is nothing to put on account",
            ));
        }
        if cash.unwrap_or_default() != 0.0 {
            return Err(mismatch);
        }
        return Ok(Tender {
            paid: 0.0,
            change: 0.0,
            drawer: 0.0,
        });
    }
    if cash.is_some_and(|n| n < 0.0) {
        return Err(Failure::Internal);
    }
    let (paid, cash) = (cents(paid), cash.map(cents));
    if paid < total {
        return Err(Failure::Invalid("Amount paid is less than order total"));
    }
    let drawer = match cash {
        None if method == "cash" => total,
        None => 0.0,
        Some(n) if n > total + 0.005 => {
            return Err(Failure::Invalid("Cash part is more than the order total"))
        }
        Some(n)
            if (method == "cash" && n <= 0.0) || (method != "cash" && n > total / 2.0 + 0.005) =>
        {
            return Err(mismatch)
        }
        Some(n) => n,
    };
    Ok(Tender {
        paid,
        change: paid - total,
        drawer,
    })
}

pub struct Reversal {
    pub reason: String,
    pub note: String,
    pub refund: Option<Refund>,
    /// "override" or "approved" when a manager's permission allowed it.
    pub approval: &'static str,
    /// Where the caller holds the action's permission.
    pub scope: PosLocationScope,
}
impl Reversal {
    /// A void or refund the operator makes on their own authority, not one a
    /// manager approves or overrides: a PIN user's Team role must allow it.
    pub fn own(&self) -> bool {
        self.approval.is_empty()
    }
    pub fn authorize(&self, location: i64) -> Result<(), Failure> {
        within(&self.scope, location)
    }
}
/// A location-limited caller may only act on orders at one of their locations.
pub(super) fn within(scope: &PosLocationScope, location: i64) -> Result<(), Failure> {
    match scope {
        PosLocationScope::Restricted(ids) if location <= 0 || !ids.contains(&location) => {
            Err(Failure::Actor(Refusal::Denied))
        }
        _ => Ok(()),
    }
}
pub struct Refund {
    pub amount: f64,
    /// The part handed back in cash; `None` when the till does not say.
    pub cash: Option<f64>,
    /// The till's Idempotency-Key: a retry with it returns the refund already recorded.
    pub key: Option<String>,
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
pub const CASH_LEFT: &str = "The cash part is more than the cash left to refund on this order";
impl Refund {
    pub fn cents(&self) -> i64 {
        (self.amount * 100.0).round() as i64
    }
    pub fn cash_cents(&self) -> Option<i64> {
        self.cash.map(|cash| (cash * 100.0).round() as i64)
    }
    /// Cash leaves a drawer, so one must be open.
    pub fn needs_drawer(&self, method: &str) -> bool {
        self.cash_cents().map_or(method == "cash", |cash| cash > 0)
    }
    /// Cash goes back only for cash the order took. A card order took none, so
    /// none of it is refunded in cash, while a cash order can go back another way.
    pub fn check_cash(&self, paid: i64, refunded: i64) -> Result<(), Failure> {
        let Some(cash) = self.cash_cents() else {
            return Ok(());
        };
        if cash < 0 || cash > self.cents() {
            return Err(Failure::Invalid("Cash part is more than the refund"));
        }
        if cash > paid.saturating_sub(refunded).max(0) {
            return Err(Failure::Conflict(CASH_LEFT));
        }
        Ok(())
    }
    pub fn check(
        &self,
        total: i64,
        paid: i64,
        change: i64,
        prior: i64,
    ) -> Result<(i64, bool), Failure> {
        let cap = total.max(paid.checked_sub(change).ok_or(Failure::Internal)?);
        let cents = self.cents();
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
#[derive(Clone, Copy)]
pub enum PaymentRequest<'a> {
    Standard(&'a super::cash::Payment, &'a PosLocationScope),
    WithGift(&'a GiftPayment),
}

impl<'a> PaymentRequest<'a> {
    pub fn payment(self) -> &'a super::cash::Payment {
        match self {
            Self::Standard(p, _) => p,
            Self::WithGift(gift) => &gift.payment,
        }
    }

    pub fn authorize(self, location: i64) -> Result<(), Failure> {
        let scopes = match self {
            Self::Standard(_, scope) => std::slice::from_ref(scope),
            Self::WithGift(gift) => gift.scopes.as_slice(),
        };
        scopes.iter().try_for_each(|scope| within(scope, location))
    }
}

pub enum Settlement {
    Recorded(Option<i64>),
    Replay,
}

pub struct GiftPayment {
    scopes: [PosLocationScope; 2],
    pub payment: super::cash::Payment,
    pub total_cents: i64,
    pub subtotals: std::collections::BTreeMap<String, i64>,
    pub gifts: Vec<(String, i64)>,
    pub history_key: String,
    pub fingerprint: String,
    pub replay_only: bool,
}

impl GiftPayment {
    pub fn from_request(
        mut request: voxie_contracts::contracts::pos::orders::payments::v2::types::SettleGiftPaymentRequest,
        recorder: i64,
        key: &str,
        scopes: [PosLocationScope; 2],
    ) -> Result<Self, Failure> {
        use sha2::{Digest, Sha256};
        let invalid = || Failure::Invalid("Invalid gift card tender");
        request.validate().map_err(|_| invalid())?;
        let mut total_cents = 0;
        let mut gifts = Vec::new();
        let mut totals = std::collections::BTreeMap::new();
        for line in &request.tenders {
            match line.method.as_str() {
                "gift_card" => {
                    let code = line
                        .code
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(invalid)?;
                    gifts.push((code.to_owned(), line.amount_cents));
                }
                "card" | "cash" | "other" if line.code.is_none() => {}
                _ => return Err(invalid()),
            }
            total_cents += line.amount_cents;
            *totals.entry(line.method.clone()).or_insert(0_i64) += line.amount_cents;
        }
        if gifts.is_empty() || total_cents > 9_999_999_999 {
            return Err(invalid());
        }
        let mut method = "split";
        let mut largest = 0;
        for line in &request.tenders {
            let amount = totals[line.method.as_str()];
            if amount > largest {
                largest = amount;
                method = match line.method.as_str() {
                    "cash" => "cash",
                    "card" => "card",
                    _ => "split",
                };
            }
        }
        // Recovery changes the allowed operation, never the original tender proof.
        let replay_only = request.replay_only.take().unwrap_or(false);
        let payload = serde_json::to_vec(&(key, &request)).map_err(|error| {
            eprintln!("cannot encode gift card payment: {error}");
            Failure::Internal
        })?;
        Ok(Self {
            scopes,
            payment: super::cash::Payment {
                order_id: request.order_id,
                payment_method: method.into(),
                amount_paid: Some(total_cents as f64 / 100.0),
                cash_amount: Some(totals.get("cash").copied().unwrap_or(0) as f64 / 100.0),
                ..Default::default()
            },
            total_cents,
            subtotals: totals,
            gifts,
            history_key: format!(
                "gift_card.settled:{recorder}:{:x}",
                Sha256::digest(key.as_bytes())
            ),
            fingerprint: format!("{:x}", Sha256::digest(payload)),
            replay_only,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawer_excludes_change_and_account_credit() {
        let sale = |method, cash| tender("pending", "unpaid", 15.0, method, 20.0, cash);
        let cash = sale("cash", None).ok().unwrap();
        assert_eq!((cash.paid, cash.change, cash.drawer), (20.0, 5.0, 15.0));
        let credit = sale("on_account", None).ok().unwrap();
        assert_eq!((credit.paid, credit.change, credit.drawer), (0.0, 0.0, 0.0));
        assert!(sale("card", Some(7.51)).is_err());
        assert!(sale("card", Some(7.50)).is_ok());
        assert!(sale("cash", Some(0.0)).is_err());
        assert!(sale("on_account", Some(1.0)).is_err());
        assert!(tender("voided", "unpaid", 15.0, "cash", 20.0, None).is_err());
        assert!(tender("pending", "unpaid", 15.0, "cash", 14.99, None).is_err());
    }
    #[test]
    fn every_name_a_till_sends_has_a_stored_one() {
        for (sent, stored) in [
            ("cash", "cash"),
            ("card", "card"),
            ("online", "online"),
            ("split", "split"),
            ("on_account", "on_account"),
            ("qr", "online"),
            ("other", "split"),
            ("Cash ", "cash"),
            ("QR", "online"),
        ] {
            assert_eq!(stored_method(sent).ok(), Some(stored), "{sent}");
        }
        for sent in ["", " ", " cash", "gift_card", "cheque", "1"] {
            assert!(
                matches!(
                    stored_method(sent),
                    Err(Failure::Invalid("Unsupported payment method"))
                ),
                "{sent}"
            );
        }
    }
    #[test]
    fn a_payment_is_compared_and_recorded_in_cents() {
        let sale = |total, method, paid, cash| {
            tender("pending", "unpaid", total, method, paid, cash)
                .ok()
                .map(|t| [t.paid, t.change, t.drawer].map(|n| format!("{n:.2}")))
        };
        for (total, method, paid, cash, stored) in [
            (1.67, "cash", 1.665, None, ["1.67", "0.00", "1.67"]),
            (1.67, "card", 1.665, None, ["1.67", "0.00", "0.00"]),
            (
                8.13,
                "cash",
                8.129_999_999_999_999,
                None,
                ["8.13", "0.00", "8.13"],
            ),
            // The two nearest numbers to 1.005 lie on either side of the half.
            (1.0, "cash", 1.005, None, ["1.00", "0.00", "1.00"]),
            (
                1.01,
                "cash",
                1.005_000_000_000_000_1,
                None,
                ["1.01", "0.00", "1.01"],
            ),
            // An exact half goes to the even cent, as in the stored total.
            (4.12, "cash", 4.125, None, ["4.12", "0.00", "4.12"]),
            (4.12, "cash", 4.135, None, ["4.13", "0.01", "4.12"]),
            // The cash part of a payment in several parts.
            (
                1.05,
                "cash",
                1.049_999_999_999_999_8,
                Some(0.689_999_999_999_999_9),
                ["1.05", "0.00", "0.69"],
            ),
            (
                16650.0,
                "cash",
                20000.0,
                None,
                ["20000.00", "3350.00", "16650.00"],
            ),
        ] {
            assert_eq!(
                sale(total, method, paid, cash),
                Some(stored.map(String::from)),
                "{paid} for {total}"
            );
        }
        for (total, method, paid, cash) in [
            (1.67, "cash", 1.664, None),
            (15.0, "card", 14.99, None),
            (15.0, "card", 14.994, None),
            (4.13, "cash", 4.125, None),
            (1.01, "cash", 1.005, None),
            (1.67, "cash", 1.67, Some(1.676)),
            (1.67, "cash", 1.67, Some(-0.001)),
        ] {
            assert_eq!(sale(total, method, paid, cash), None, "{paid} for {total}");
        }
    }
    #[test]
    fn refunds_compare_the_stored_cent_amount_against_net_tender() {
        let refund = Refund {
            amount: 0.27,
            cash: None,
            key: None,
        };
        assert_eq!(refund.check(30, 100, 70, 3).ok(), Some((27, true)));
        assert_eq!(refund.check(30, 100, 69, 3).ok(), Some((27, false)));
        assert!(refund.check(30, 100, 70, 4).is_err());
        assert!(Refund {
            amount: 0.004,
            cash: None,
            key: None,
        }
        .check(30, 30, 0, 0)
        .is_err());
    }
    #[test]
    fn the_cash_part_stays_within_the_refund_and_the_cash_left() {
        let refund = |cash| Refund {
            amount: 100.0,
            cash,
            key: None,
        };
        assert!(refund(None).check_cash(0, 0).is_ok());
        assert!(refund(Some(0.0)).check_cash(0, 0).is_ok());
        assert!(refund(Some(40.0)).check_cash(4000, 0).is_ok());
        for (cash, paid, refunded) in [(40.01, 4000, 0), (40.0, 4000, 1), (0.01, 4000, 9000)] {
            assert!(matches!(
                refund(Some(cash)).check_cash(paid, refunded),
                Err(Failure::Conflict(CASH_LEFT))
            ));
        }
        for cash in [-1.0, 100.01, f64::MAX] {
            assert!(matches!(
                refund(Some(cash)).check_cash(i64::MAX, 0),
                Err(Failure::Invalid(_))
            ));
        }
    }
    #[test]
    fn only_a_refund_that_pays_cash_needs_a_drawer() {
        let needs = |cash, method| {
            Refund {
                amount: 10.0,
                cash,
                key: None,
            }
            .needs_drawer(method)
        };
        assert!(needs(None, "cash") && !needs(None, "card"));
        assert!(needs(Some(4.0), "card") && !needs(Some(0.0), "cash"));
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
