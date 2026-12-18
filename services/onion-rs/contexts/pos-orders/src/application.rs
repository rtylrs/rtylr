use crate::domain::{direct_status, OrderError, Snapshot};
use onion_platform::backplane::Backplane;
use onion_platform::{
    auth::AuthUser,
    authorization::{APP_MENU, APP_POS},
};
use std::sync::Arc;

pub fn can_edit_items(user: &AuthUser) -> bool {
    user.has_app_permission(APP_POS, "pos:orders:create") && user.has_any_app_scope(APP_POS)
}
pub fn can_manage_orders(user: &AuthUser) -> bool {
    can_edit_items(user) || user.has_app_permission(APP_MENU, "menu:menus:edit")
}

#[async_trait::async_trait]
pub trait OrderObserver: Send + Sync {
    async fn changed(&self, business: i64, id: i64);
}

#[async_trait::async_trait]
pub trait Repository: Send + Sync {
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

impl Orders {
    pub async fn public_status(
        &self,
        business: i64,
        id: i64,
        token: &str,
    ) -> Result<(String, String), OrderError> {
        use subtle::ConstantTimeEq;
        let key = format!("pos:public-order-token:{business}:{id}");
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
pub fn can_view(user: &AuthUser) -> bool {
    can_view_pos(user) || user.has_app_permission(APP_MENU, "menu:orders:view")
}
pub fn can_view_pos(user: &AuthUser) -> bool {
    user.has_app_permission(APP_POS, "pos:orders:view") && user.has_any_app_scope(APP_POS)
}
