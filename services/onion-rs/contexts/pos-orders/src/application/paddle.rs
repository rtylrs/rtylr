use crate::{
    application::{OrderObserver, Orders},
    domain::paddle::{PaddlePaymentError, PaddlePaymentResult},
};
use onion_platform::paddle::{create_pos_transaction, PosPaymentRequest};

impl Orders {
    pub async fn create_paddle_payment(
        &self,
        business_id: i64,
        order_id: i64,
        customer_email: &str,
        currency: &str,
    ) -> Result<PaddlePaymentResult, PaddlePaymentError> {
        let order = self
            .repository
            .paddle_order(business_id, order_id)
            .await
            .map_err(PaddlePaymentError::Storage)?;
        let Some(order) = order else {
            return Err(PaddlePaymentError::Missing);
        };
        if order.payment_status == "paid" {
            return Err(PaddlePaymentError::AlreadyPaid);
        }
        let amount_minor = (order.total * 100.0).round() as i64;
        if amount_minor <= 0 {
            return Err(PaddlePaymentError::NonPositiveTotal);
        }
        let currency = if currency.is_empty() { "USD" } else { currency };
        let description = format!("POS order {}", order.order_number);
        let idempotency_key =
            format!("order:{order_id}:{business_id}:{currency}:{customer_email}:{amount_minor}");
        let result = create_pos_transaction(&PosPaymentRequest {
            owner_id: business_id,
            order_id,
            amount_minor,
            currency,
            customer_email,
            description: &description,
            idempotency_key: &idempotency_key,
        })
        .await
        .map_err(PaddlePaymentError::Provider)?;
        self.repository
            .set_paddle_transaction_id(business_id, order_id, &result.transaction_id)
            .await
            .map_err(PaddlePaymentError::Storage)?;
        Ok(PaddlePaymentResult {
            transaction_id: result.transaction_id,
            checkout_url: result.checkout_url,
        })
    }

    pub async fn handle_paddle_transaction_completed(
        &self,
        tx_id: &str,
        event_type: &str,
        observer: &dyn OrderObserver,
    ) -> Result<(), String> {
        if tx_id.is_empty() {
            return Err("paddle transaction id required".to_string());
        }
        if self.repository.is_paddle_event_processed(tx_id).await? {
            return Ok(());
        }
        let (order_id, owner_id) = self
            .repository
            .get_order_id_by_paddle_tx(tx_id)
            .await?
            .ok_or_else(|| "sql: no rows in result set".to_string())?;
        let affected = self.repository.mark_order_paid_by_paddle_tx(tx_id).await?;
        self.repository
            .record_paddle_event_processed(tx_id, event_type, owner_id)
            .await?;
        if affected > 0 {
            self.deliver(owner_id, order_id).await;
        }
        observer.changed(owner_id, order_id).await;
        Ok(())
    }
}
