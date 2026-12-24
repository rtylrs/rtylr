use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Receipt, ReceiptError};

#[async_trait]
pub trait ReceiptRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        date_from: &str,
        date_to: &str,
    ) -> Result<Vec<Receipt>, String>;
    async fn get(&self, business_id: i64, id: i64) -> Result<Option<Receipt>, String>;
}

#[derive(Debug, Clone)]
pub struct ReceiptEmail {
    pub to: String,
    pub subject: String,
    pub html: String,
    pub text: String,
}

/// Outbound receipt email port. The default implementation mirrors the
/// backend's best-effort delivery without making the HTTP response depend on
/// an external email provider.
#[async_trait]
pub trait ReceiptEmailSender: Send + Sync {
    async fn send_receipt_email(&self, email: ReceiptEmail) -> Result<(), String>;
}

pub struct ReceiptsService {
    repository: Arc<dyn ReceiptRepository>,
    tenant: Arc<dyn TenantResolver>,
    email_sender: Arc<dyn ReceiptEmailSender>,
}

impl ReceiptsService {
    pub fn new(
        repository: Arc<dyn ReceiptRepository>,
        tenant: Arc<dyn TenantResolver>,
        email_sender: Arc<dyn ReceiptEmailSender>,
    ) -> Self {
        Self {
            repository,
            tenant,
            email_sender,
        }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(
        &self,
        business_id: i64,
        date_from: &str,
        date_to: &str,
    ) -> Result<Vec<Receipt>, String> {
        self.repository.list(business_id, date_from, date_to).await
    }

    pub async fn get(&self, business_id: i64, id: i64) -> Result<Option<Receipt>, String> {
        self.repository.get(business_id, id).await
    }

    pub async fn email_receipt(
        &self,
        business_id: i64,
        id: i64,
        to_email: &str,
    ) -> Result<(), ReceiptError> {
        let receipt = match self.repository.get(business_id, id).await {
            Ok(Some(receipt)) => receipt,
            Ok(None) => return Err(ReceiptError::NotFound),
            Err(error) => return Err(ReceiptError::Other(error)),
        };
        let subject = format!("Your receipt for order {}", receipt.order_number);
        let payment = receipt.payment_line();
        let html = format!(
            "<p>Hello {},</p><p>Thank you for your order <strong>{}</strong>.</p>\
             <p>Total: <strong>{:.2}</strong></p>\
             <p>{}</p>",
            receipt.customer_name, receipt.order_number, receipt.total, payment
        );
        let text = format!(
            "Receipt for order {}\nTotal: {:.2}\n{}\n",
            receipt.order_number, receipt.total, payment
        );
        self.email_sender
            .send_receipt_email(ReceiptEmail {
                to: to_email.to_string(),
                subject,
                html,
                text,
            })
            .await
            .map_err(ReceiptError::Other)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use chrono::NaiveDate;

    use super::*;
    use crate::domain::PaymentStatus;

    struct OneReceipt(Receipt);

    #[async_trait]
    impl ReceiptRepository for OneReceipt {
        async fn list(&self, _: i64, _: &str, _: &str) -> Result<Vec<Receipt>, String> {
            Ok(vec![self.0.clone()])
        }
        async fn get(&self, _: i64, _: i64) -> Result<Option<Receipt>, String> {
            Ok(Some(self.0.clone()))
        }
    }

    struct SameBusiness;

    #[async_trait]
    impl TenantResolver for SameBusiness {
        async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
            Ok(business_id)
        }
    }

    #[derive(Default)]
    struct KeptEmails(Mutex<Vec<ReceiptEmail>>);

    #[async_trait]
    impl ReceiptEmailSender for KeptEmails {
        async fn send_receipt_email(&self, email: ReceiptEmail) -> Result<(), String> {
            self.0.lock().unwrap().push(email);
            Ok(())
        }
    }

    async fn email_for(receipt: Receipt) -> ReceiptEmail {
        let sent = Arc::new(KeptEmails::default());
        let service = ReceiptsService::new(
            Arc::new(OneReceipt(receipt)),
            Arc::new(SameBusiness),
            sent.clone(),
        );
        service
            .email_receipt(1, 7, "guest@example.com")
            .await
            .unwrap();
        let mut sent = sent.0.lock().unwrap();
        assert_eq!(sent.len(), 1);
        sent.remove(0)
    }

    #[tokio::test]
    async fn the_receipt_email_says_whether_the_order_is_paid() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 17).and_then(|day| day.and_hms_opt(10, 30, 0));
        let order = |method: &str, status, paid: f64, change: f64, recorded| Receipt {
            id: 7,
            order_number: "ORD-7".to_string(),
            total: 50.5,
            payment_method: method.to_string(),
            payment_status: status,
            amount_paid: paid,
            change_due: change,
            paid_at: date,
            paid_at_recorded: recorded,
            ..Receipt::default()
        };
        use PaymentStatus::*;
        let cases = [
            (
                "unpaid order with the default cash method",
                order("cash", Unpaid, 0.0, 0.0, false),
                vec!["not paid yet"],
                vec!["Paid on", "cash", "2026-12-17"],
            ),
            (
                "partly paid order",
                order("cash", Partial, 25.0, 5.0, false),
                vec!["partly paid", "20.00", "30.50"],
                vec!["Paid on", "25.00", "2026-12-17"],
            ),
            (
                "partly paid order with no money recorded",
                order("cash", Partial, 0.0, 0.0, false),
                vec!["not paid yet"],
                vec!["partly", "cash"],
            ),
            (
                "order paid in cash with change",
                order("cash", Paid, 60.0, 9.5, true),
                vec!["Paid on 2026-12-17 10:30 via cash"],
                vec!["not paid", "60.00"],
            ),
            (
                "paid order with no payment date",
                order("card", Paid, 50.5, 0.0, false),
                vec!["Paid via card."],
                vec!["2026-12-17"],
            ),
            (
                "order paid online, which leaves the default cash method",
                order("cash", Paid, 0.0, 0.0, true),
                vec!["Paid on 2026-12-17 10:30."],
                vec!["cash"],
            ),
            (
                "order put on account",
                order("on_account", Paid, 0.0, 0.0, true),
                vec!["Put on your account on 2026-12-17 10:30."],
                vec!["Paid", "on_account"],
            ),
            (
                "refunded order",
                order("cash", Refunded, 50.5, 0.0, true),
                vec!["refunded"],
                vec!["Paid on", "2026-12-17"],
            ),
        ];
        for (name, receipt, want, never) in cases {
            let email = email_for(receipt).await;
            for (part, body) in [("html", &email.html), ("text", &email.text)] {
                assert!(
                    body.contains("ORD-7") && body.contains("50.50"),
                    "{name}: {part} lost the order number or total: {body}"
                );
                for phrase in &want {
                    assert!(
                        body.contains(phrase),
                        "{name}: {part} does not say {phrase:?}: {body}"
                    );
                }
                for phrase in &never {
                    assert!(
                        !body.contains(phrase),
                        "{name}: {part} says {phrase:?}: {body}"
                    );
                }
            }
        }
    }
}
