use crate::{
    domain::{Actor, Error},
    infrastructure::Store,
    wire::UpdatePurchaseOrderStatusBody,
};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
pub struct Purchases {
    pub store: Store,
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
}
impl Purchases {
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[
                format!("purchase_orders:{b}:*"),
                format!("cache:product:{b}:*"),
            ])
            .await;
    }
    pub async fn change(
        &self,
        actor: Actor<'_>,
        id: i64,
        body: UpdatePurchaseOrderStatusBody,
        approving: bool,
    ) -> Result<(), Error> {
        self.store.change(&actor, id, body, approving).await?;
        self.invalidate(actor.business).await;
        Ok(())
    }
}
