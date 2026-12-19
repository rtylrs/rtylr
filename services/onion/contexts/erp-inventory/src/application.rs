use crate::{infrastructure::Store, wire::AdjustInventoryRequest};
use onion_erp_stock_transfers::infrastructure::adjustment;
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
pub struct Inventory {
    pub store: Store,
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
}
impl Inventory {
    pub async fn adjust(
        &self,
        b: i64,
        req: AdjustInventoryRequest,
        change: f64,
    ) -> Result<(), adjustment::Error> {
        adjustment::adjust(
            &self.store.0,
            b,
            req.product_id.unwrap_or_default(),
            req.warehouse_id.unwrap_or_default(),
            &req.r#type,
            change,
            &req.notes,
        )
        .await?;
        self.backplane
            .invalidate(&[format!("cache:product:{b}:*"), format!("cache:menu:{b}:*")])
            .await;
        match self.store.report(b, true, 100, 0).await {
            Ok((items, total, _)) if !items.is_empty() => {
                eprintln!("erp: {total} low stock products after adjustment")
            }
            Err(_) => eprintln!("erp: failed to check low stock after adjustment"),
            _ => {}
        }
        Ok(())
    }
}
