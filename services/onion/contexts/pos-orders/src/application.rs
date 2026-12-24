use crate::domain::settlement::{PaymentRequest, Settlement};
use crate::domain::{direct_status, OrderError, Snapshot};
use onion_platform::backplane::Backplane;
use onion_platform::{
    auth::AuthUser,
    authorization::{APP_MENU, APP_POS},
};
use std::{collections::HashMap, sync::Arc};

pub fn can_edit_items(user: &AuthUser) -> bool {
    user.has_app_permission(APP_POS, "pos:orders:create") && user.has_any_app_scope(APP_POS)
}
pub fn can_manage_orders(user: &AuthUser) -> bool {
    can_edit_items(user) || user.has_app_permission(APP_MENU, "menu:menus:edit")
}

#[async_trait::async_trait]
pub trait OrderObserver: Send + Sync {
    async fn menu_ticket(&self, business: i64, id: i64, mode: &str) -> Option<String>;
    async fn changed(&self, business: i64, id: i64);
}

#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    async fn deliver(&self, business: i64, id: i64) -> Result<(), String>;
    async fn pay(
        &self,
        business: i64,
        recorder: i64,
        request: PaymentRequest<'_>,
    ) -> Result<Settlement, crate::domain::resume::Failure>;
    async fn refresh_sales(
        &self,
        business: i64,
        session: i64,
    ) -> Result<(), crate::domain::resume::Failure>;
    async fn reverse(
        &self,
        change: resume::Change<'_, crate::domain::settlement::Reversal>,
    ) -> Result<Option<i64>, crate::domain::resume::Failure>;
    async fn adjust(
        &self,
        change: resume::Change<'_, crate::domain::adjustments::Adjustment>,
    ) -> Result<Vec<i64>, crate::domain::resume::Failure>;
    async fn set_driver(
        &self,
        change: resume::Change<'_, crate::domain::driver::DriverChange>,
    ) -> Result<(Option<crate::domain::driver::Driver>, bool), crate::domain::resume::Failure>;
    async fn register_sale(
        &self,
        business: i64,
        user: i64,
        sale: &crate::domain::resume::RegisterSale,
        compat: bool,
    ) -> Result<(i64, String), crate::domain::resume::Failure>;
    async fn resume(
        &self,
        change: resume::Change<'_>,
    ) -> Result<(), crate::domain::resume::Failure>;
    async fn on_roster(
        &self,
        business: i64,
        location: i64,
        user: i64,
        roster: i64,
    ) -> Result<bool, sqlx::Error>;
    async fn checkout_allowed(
        &self,
        business: i64,
        location: i64,
        table: i64,
    ) -> Result<bool, sqlx::Error>;
    /// `None` when any of the products cannot be sold at the location.
    async fn products(
        &self,
        business: i64,
        location: i64,
        ids: &[i64],
    ) -> Result<Option<HashMap<i64, checkout::Product>>, sqlx::Error>;
    async fn payment_redirect(&self, business: i64, location: i64) -> Option<String>;
    async fn after_checkout(&self, sale: &crate::domain::PublicSale<'_>, id: i64);
    async fn insert_public(
        &self,
        sale: &crate::domain::PublicSale<'_>,
    ) -> Result<(i64, String), OrderError>;
    async fn public_status(&self, business: i64, id: i64) -> Result<(String, String), OrderError>;
    async fn held(&self, business: i64) -> Result<Vec<crate::domain::Order>, OrderError>;
    async fn hold(&self, business: i64, id: i64, reason: &str) -> Result<(), OrderError>;
    async fn detail(&self, business: i64, id: i64) -> Result<crate::domain::Order, OrderError>;
    async fn list(
        &self,
        business: i64,
        query: &crate::domain::ListOrdersRequest,
    ) -> Result<crate::domain::ListOrdersResponse, OrderError>;
    async fn set_item(
        &self,
        business: i64,
        id: i64,
        item: i64,
        status: &str,
    ) -> Result<(), OrderError>;
    async fn snapshot(&self, business: i64, id: i64) -> Result<Snapshot, OrderError>;
    async fn set_status(&self, business: i64, id: i64, status: &str) -> Result<(), OrderError>;
}

#[derive(Clone)]
pub struct Orders {
    pub repository: Arc<dyn Repository>,
    pub backplane: Arc<Backplane>,
}

fn public_token_key(business: i64, id: i64) -> String {
    format!("pos:public-order-token:{business}:{id}")
}
pub(crate) fn delivery_keys(b: i64) -> [String; 5] {
    [
        format!("cache:customer:{b}:*"),
        format!("crm:dashboard:{b}|domain=v2"),
        format!("cache:product:{b}:*"),
        format!("cache:menu:{b}:*"),
        format!("cache:invoices:{b}:*"),
    ]
}

impl Orders {
    async fn deliver(&self, business: i64, id: i64) {
        if self.repository.deliver(business, id).await.is_err() {
            eprintln!("POS settlement delivery failed; pending facts will be retried");
        }
        self.backplane.invalidate(&delivery_keys(business)).await;
    }
    /// Takes the sale out of stock without keeping the cashier waiting. The payment is already
    /// saved together with this work, so if the server stops first, the worker does it.
    fn deliver_later(&self, business: i64, id: i64) {
        let orders = self.clone();
        tokio::spawn(async move { orders.deliver(business, id).await });
    }
    pub async fn pay(
        &self,
        business: i64,
        recorder: i64,
        request: PaymentRequest<'_>,
        observer: &dyn OrderObserver,
    ) -> Result<(), crate::domain::resume::Failure> {
        let Settlement::Recorded(session) =
            self.repository.pay(business, recorder, request).await?
        else {
            return Ok(());
        };
        let p = request.payment();
        self.backplane
            .publish(
                &format!("business:{business}"),
                "pos:order:paid",
                p.order_id,
            )
            .await;
        self.backplane
            .invalidate(&[format!("cache:order:{business}:*")])
            .await;
        let totals = async {
            match session {
                Some(id) => self.repository.refresh_sales(business, id).await,
                None => Ok(()),
            }
        };
        if p.payment_method == "on_account" {
            // The customer's invoice is there when the cashier moves on.
            self.deliver(business, p.order_id).await;
        } else {
            self.deliver_later(business, p.order_id);
        }
        let (refresh, ()) = tokio::join!(totals, observer.changed(business, p.order_id));
        if let Err(error) = refresh {
            eprintln!("payment recorded but session sales refresh failed");
            if matches!(request, PaymentRequest::WithGift(_)) {
                return Err(error);
            }
        }
        Ok(())
    }
    async fn commit_public_sale(
        &self,
        sale: &crate::domain::PublicSale<'_>,
    ) -> Result<(i64, String, String), OrderError> {
        let business = sale.request.owner_id;
        let (id, number) = self.repository.insert_public(sale).await?;
        self.created(business, id).await;
        let token = self.issue_public_token(business, id).await;
        Ok((id, number, token))
    }
    pub async fn register_sale(
        &self,
        business: i64,
        user: i64,
        sale: &crate::domain::resume::RegisterSale,
        compat: bool,
    ) -> Result<(i64, String), crate::domain::resume::Failure> {
        let (id, number) = self
            .repository
            .register_sale(business, user, sale, compat)
            .await?;
        self.created(business, id).await;
        Ok((id, number))
    }
    async fn created(&self, business: i64, id: i64) {
        self.backplane
            .invalidate(&[format!("cache:order:{business}:*")])
            .await;
        self.backplane
            .publish(&format!("business:{business}"), "pos:order:created", id)
            .await;
    }
    async fn issue_public_token(&self, business: i64, id: i64) -> String {
        let token = uuid::Uuid::new_v4().to_string();
        self.backplane
            .cache_string(
                &public_token_key(business, id),
                &token,
                std::time::Duration::from_secs(30 * 24 * 60 * 60),
            )
            .await;
        token
    }
    pub async fn public_status(
        &self,
        business: i64,
        id: i64,
        token: &str,
    ) -> Result<(String, String), OrderError> {
        use subtle::ConstantTimeEq;
        let key = public_token_key(business, id);
        let expected = self
            .backplane
            .cached_string(&key)
            .await
            .ok_or(OrderError::Missing)?;
        if token.is_empty() || !bool::from(expected.as_bytes().ct_eq(token.as_bytes())) {
            return Err(OrderError::Missing);
        }
        self.repository.public_status(business, id).await
    }
    pub async fn set_item(
        &self,
        business: i64,
        id: i64,
        item: i64,
        status: &str,
    ) -> Result<(), OrderError> {
        if !matches!(
            status,
            "pending" | "preparing" | "ready" | "served" | "cancelled"
        ) {
            return Err(OrderError::InvalidStatus);
        }
        self.repository.set_item(business, id, item, status).await?;
        self.backplane
            .publish(
                &format!("business:{business}"),
                "pos:kds:item:updated",
                item,
            )
            .await;
        Ok(())
    }
    pub async fn set_status(&self, business: i64, id: i64, status: &str) -> Result<(), OrderError> {
        direct_status(status)?;
        self.repository.set_status(business, id, status).await?;
        self.updated(business, id).await;
        Ok(())
    }
    pub async fn hold(&self, business: i64, id: i64, reason: &str) -> Result<(), OrderError> {
        self.repository.hold(business, id, reason).await?;
        self.updated(business, id).await;
        Ok(())
    }
    async fn updated(&self, business: i64, id: i64) {
        self.backplane
            .invalidate(&[format!("cache:order:{business}:*")])
            .await;
        self.backplane
            .publish(&format!("business:{business}"), "pos:order:updated", id)
            .await;
    }
}
pub mod checkout;
pub mod resume;
pub fn can_view(user: &AuthUser) -> bool {
    can_view_pos(user) || user.has_app_permission(APP_MENU, "menu:orders:view")
}
pub fn can_view_pos(user: &AuthUser) -> bool {
    user.has_app_permission(APP_POS, "pos:orders:view") && user.has_any_app_scope(APP_POS)
}
