use crate::{infrastructure::Store, wire::*};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
pub struct Catalog {
    pub store: Store,
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
}
impl Catalog {
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[format!("cache:product:{b}:*"), format!("cache:menu:{b}:*")])
            .await;
    }
    pub async fn list(
        &self,
        b: i64,
        req: ListProductsRequest,
    ) -> sqlx::Result<ListProductsResponse> {
        let size = if req.limit <= 0 {
            50
        } else {
            req.limit.min(500)
        };
        let page = req.offset.clamp(0, 10000) / size + 1;
        self.store
            .list(b, req.search.trim(), req.category_id, page, size)
            .await
    }
}
