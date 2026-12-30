use crate::domain::settlement::{PaymentRequest, Settlement};
use crate::{
    application::Repository,
    domain::{OrderError, Snapshot},
};
use sqlx::MySqlPool;
use std::collections::HashMap;
mod adjustments;
#[cfg(test)]
mod batch_tests;
mod checkout;
pub use checkout::menu_addons;
mod create;
pub mod delivery;
mod driver;
mod history;
mod payment;
pub use payment::load_quotes;
mod reads;
mod refund_cash;
mod resume;
mod settlement;
mod spend;

pub struct SqlOrders(pub MySqlPool);

#[async_trait::async_trait]
impl Repository for SqlOrders {
    async fn deliver(&self, business: i64, id: i64) -> Result<(), String> {
        delivery::deliver(&self.0, business, id)
            .await
            .map_err(|e| e.to_string())
    }
    async fn pay(
        &self,
        business: i64,
        recorder: i64,
        request: PaymentRequest<'_>,
    ) -> Result<Settlement, crate::domain::resume::Failure> {
        payment::settle(&self.0, business, recorder, request).await
    }
    async fn refresh_sales(
        &self,
        business: i64,
        session: i64,
    ) -> Result<(), crate::domain::resume::Failure> {
        payment::refresh(&self.0, business, session).await
    }
    async fn reverse(
        &self,
        change: crate::application::resume::Change<'_, crate::domain::settlement::Reversal>,
    ) -> Result<Option<i64>, crate::domain::resume::Failure> {
        settlement::reverse(self, change).await
    }
    async fn adjust(
        &self,
        change: crate::application::resume::Change<'_, crate::domain::adjustments::Adjustment>,
    ) -> Result<Vec<i64>, crate::domain::resume::Failure> {
        adjustments::apply(self, change).await
    }
    async fn set_driver(
        &self,
        change: crate::application::resume::Change<'_, crate::domain::driver::DriverChange>,
    ) -> Result<(Option<crate::domain::driver::Driver>, bool), crate::domain::resume::Failure> {
        driver::set(self, change).await
    }
    async fn register_sale(
        &self,
        business: i64,
        user: i64,
        sale: &crate::domain::resume::RegisterSale,
        compat: bool,
    ) -> Result<(i64, String), crate::domain::resume::Failure> {
        use crate::domain::resume::Failure;
        for _ in 0..5 {
            match create::register(&self.0, business, user, sale, compat).await {
                Err(Failure::Duplicate) => continue,
                other => return other,
            }
        }
        Err(Failure::Internal)
    }
    async fn resume(
        &self,
        change: crate::application::resume::Change<'_>,
    ) -> Result<(), crate::domain::resume::Failure> {
        resume::save(self, change).await
    }
    async fn on_roster(
        &self,
        business: i64,
        location: i64,
        user: i64,
        roster: i64,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query("SELECT id FROM pos_users WHERE business_id=? AND location_id=? AND user_id=? AND id=? AND is_active=TRUE")
            .bind(business).bind(location).bind(user).bind(roster).fetch_optional(&self.0).await.map(|row| row.is_some())
    }
    async fn checkout_allowed(
        &self,
        business: i64,
        location: i64,
        table: i64,
    ) -> sqlx::Result<bool> {
        checkout::allowed(&self.0, business, location, table).await
    }
    async fn products(
        &self,
        business: i64,
        location: i64,
        ids: &[i64],
    ) -> sqlx::Result<Option<HashMap<i64, crate::application::checkout::Product>>> {
        checkout::products(&self.0, business, location, ids).await
    }
    async fn payment_redirect(&self, business: i64, location: i64) -> Option<String> {
        checkout::redirect(&self.0, business, location).await
    }
    async fn after_checkout(&self, sale: &crate::domain::PublicSale<'_>, id: i64) {
        checkout::callbacks(&self.0, sale, id).await
    }
    async fn insert_public(
        &self,
        sale: &crate::domain::PublicSale<'_>,
    ) -> Result<(i64, String), OrderError> {
        for attempt in 1..=5 {
            match create::insert_public(&self.0, sale).await {
                Ok(result) => return Ok(result),
                Err(sqlx::Error::Database(e)) if e.is_unique_violation() && attempt < 5 => continue,
                Err(_) => return Err(OrderError::Internal),
            }
        }
        Err(OrderError::Internal)
    }
    async fn public_status(&self, business: i64, id: i64) -> Result<(String, String), OrderError> {
        let (number, status) = sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT order_number,status FROM pos_orders WHERE business_id=? AND id=? LIMIT 1",
        )
        .bind(business)
        .bind(id)
        .fetch_optional(&self.0)
        .await
        .map_err(|_| OrderError::Internal)?
        .ok_or(OrderError::Missing)?;
        Ok((number, status.unwrap_or_default()))
    }
    async fn held(&self, business: i64) -> Result<Vec<crate::domain::Order>, OrderError> {
        reads::held(&self.0, business)
            .await
            .map_err(|_| OrderError::Internal)
    }
    async fn hold(&self, business: i64, id: i64, reason: &str) -> Result<(), OrderError> {
        let result=sqlx::query("UPDATE pos_orders SET status='held',notes=CONCAT(COALESCE(notes,''),?) WHERE id=? AND business_id=?")
            .bind(format!(" [Held: {reason}]")).bind(id).bind(business).execute(&self.0).await.map_err(|_|OrderError::Internal)?;
        if result.rows_affected() == 0 {
            return Err(OrderError::Missing);
        }
        Ok(())
    }
    async fn detail(&self, business: i64, id: i64) -> Result<crate::domain::Order, OrderError> {
        reads::detail(&self.0, business, id).await
    }
    async fn list(
        &self,
        business: i64,
        query: &crate::domain::ListOrdersRequest,
    ) -> Result<crate::domain::ListOrdersResponse, OrderError> {
        reads::list(&self.0, business, query)
            .await
            .map_err(|_| OrderError::Internal)
    }
    async fn set_item(
        &self,
        business: i64,
        id: i64,
        item: i64,
        status: &str,
    ) -> Result<(), OrderError> {
        let result=sqlx::query("UPDATE pos_order_items i JOIN pos_orders o ON i.order_id=o.id SET i.status=? WHERE o.business_id=? AND o.id=? AND i.id=?")
            .bind(status).bind(business).bind(id).bind(item).execute(&self.0).await.map_err(|_|OrderError::Internal)?;
        if result.rows_affected() == 0 {
            return Err(OrderError::Missing);
        }
        Ok(())
    }
    async fn snapshot(&self, business: i64, id: i64) -> Result<Snapshot, OrderError> {
        let (location,number,status,payment_status)=sqlx::query_as::<_,(Option<i64>,String,Option<String>,Option<String>)>(
            "SELECT location_id,order_number,status,payment_status FROM pos_orders WHERE business_id=? AND id=?")
            .bind(business).bind(id).fetch_optional(&self.0).await.map_err(|_|OrderError::Internal)?.ok_or(OrderError::Missing)?;
        let items = sqlx::query_as::<_, (Option<i64>, Option<String>)>(
            "SELECT i.menu_item_id,i.status FROM pos_order_items i
            JOIN pos_orders o ON o.id=i.order_id WHERE o.business_id=? AND o.id=?",
        )
        .bind(business)
        .bind(id)
        .fetch_all(&self.0)
        .await
        .map_err(|_| OrderError::Internal)?;
        Ok(Snapshot {
            id,
            location: location.unwrap_or_default(),
            number,
            status: status.unwrap_or_default(),
            payment_status: payment_status.unwrap_or_default(),
            menu_items: items
                .iter()
                .filter_map(|(item, _)| item.filter(|i| *i > 0))
                .collect(),
            item_statuses: items
                .into_iter()
                .map(|(_, status)| status.unwrap_or_default())
                .collect(),
        })
    }
    async fn set_status(&self, business: i64, id: i64, status: &str) -> Result<(), OrderError> {
        // The rule sits in the UPDATE, so a payment that commits first is always seen.
        // A refund that closed the order stays visible as "refunded".
        let result = sqlx::query(
            "UPDATE pos_orders SET status=? WHERE business_id=? AND id=?
            AND (?<>'cancelled' OR status='cancelled' OR COALESCE(payment_status,'unpaid')='unpaid'
                OR (payment_status='refunded' AND status<>'refunded'))",
        )
        .bind(status)
        .bind(business)
        .bind(id)
        .bind(status)
        .execute(&self.0)
        .await
        .map_err(|_| OrderError::Internal)?;
        // SQLx uses CLIENT_FOUND_ROWS, so resending the same status still matches.
        if result.rows_affected() > 0 {
            return Ok(());
        }
        let known =
            sqlx::query_scalar::<_, i64>("SELECT id FROM pos_orders WHERE business_id=? AND id=?")
                .bind(business)
                .bind(id)
                .fetch_optional(&self.0)
                .await
                .map_err(|_| OrderError::Internal)?;
        Err(match known {
            Some(_) => OrderError::RequiresWorkflow,
            None => OrderError::Missing,
        })
    }
}
