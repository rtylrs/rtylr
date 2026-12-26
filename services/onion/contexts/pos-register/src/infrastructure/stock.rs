use super::Catalog;
use onion_erp_stock_transfers::infrastructure::pos::lookup_location;
use sqlx::Row;
use voxie_contracts::contracts::pos::stock::v1::types::{BranchInventory, StockMovement};

fn timestamp(at: Option<chrono::NaiveDateTime>) -> String {
    at.map(|v| v.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".into())
}
impl Catalog {
    /// Whether this roster entry of the location belongs to the user and is no longer active.
    pub async fn left_roster(
        &self,
        b: i64,
        location: i64,
        user: i64,
        roster: i64,
    ) -> sqlx::Result<bool> {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM pos_users WHERE business_id=? AND location_id=? AND user_id=? AND id=? AND is_active=FALSE")
            .bind(b).bind(location).bind(user).bind(roster).fetch_one(&self.0).await
            .map(|found| found > 0)
    }
    pub async fn movements(
        &self,
        b: i64,
        branch: i64,
        product: i64,
    ) -> sqlx::Result<Vec<StockMovement>> {
        let mut conn = self.0.acquire().await?;
        let location = lookup_location(&mut conn, b, branch).await?;
        if location == 0 {
            return Ok(Vec::new());
        }
        let rows=sqlx::query("SELECT id,entry_type,CAST(quantity_change AS DOUBLE) quantity,reference_id,reference_type,note,employee_id,CAST(created_at AS DATETIME) created_at,
            (SELECT CAST(u.use_kind AS CHAR) FROM pos_stock_uses u WHERE stock_ledger.reference_type='pos_stock_use' AND u.business_id=stock_ledger.business_id AND u.id=stock_ledger.reference_id) use_kind FROM stock_ledger
            WHERE business_id=? AND location_id=? AND product_id=? AND channel='pos' ORDER BY stock_ledger.created_at DESC, stock_ledger.id DESC LIMIT 100")
            .bind(b).bind(location).bind(product).fetch_all(&mut *conn).await?;
        rows.into_iter()
            .map(|r| {
                // The ledger calls every use at the till waste; the entry says which one it was.
                let use_kind = r.try_get::<Option<String>, _>("use_kind")?;
                let kind = match r.try_get::<&str, _>("entry_type")? {
                    "purchase" => "receive",
                    "adjustment" => "adjust",
                    other => use_kind.as_deref().unwrap_or(other),
                };
                Ok(StockMovement {
                    id: r.try_get("id")?,
                    business_id: b,
                    branch_id: branch,
                    product_id: product,
                    r#type: kind.into(),
                    quantity: r.try_get("quantity")?,
                    reference_id: r.try_get("reference_id")?,
                    reference_type: r.try_get("reference_type")?,
                    note: r.try_get("note")?,
                    employee_id: r.try_get("employee_id")?,
                    created_at: timestamp(r.try_get("created_at")?),
                })
            })
            .collect()
    }
    pub async fn inventory(
        &self,
        b: i64,
        branch: i64,
        low: bool,
    ) -> sqlx::Result<Vec<BranchInventory>> {
        let mut conn = self.0.acquire().await?;
        let location = lookup_location(&mut conn, b, branch).await?;
        let suffix = if low {
            "AND COALESCE(sl.on_hand,0)<=COALESCE(sl.reorder_point,p.low_stock_threshold) ORDER BY COALESCE(sl.on_hand,0),p.name"
        } else {
            "ORDER BY p.name"
        };
        let rows=sqlx::query(sqlx::AssertSqlSafe(format!("SELECT p.id,p.name,p.sku,p.unit,CAST(COALESCE(sl.on_hand,0) AS DOUBLE) qty,
            CAST(COALESCE(sl.reorder_point,p.low_stock_threshold,0) AS DOUBLE) rp,CAST(COALESCE(sl.reorder_quantity,p.reorder_quantity,0) AS DOUBLE) rq,
            CAST(COALESCE(p.low_stock_threshold,0) AS DOUBLE) threshold,CAST(COALESCE(sl.updated_at,p.updated_at) AS DATETIME) updated_at
            FROM erp_products p LEFT JOIN stock_levels sl ON sl.business_id=p.business_id AND sl.location_id=? AND sl.product_id=p.id
            WHERE p.business_id=? AND p.is_active=TRUE AND p.track_inventory=TRUE {suffix}")))
            .bind(location).bind(b).fetch_all(&mut *conn).await?;
        rows.into_iter()
            .map(|r| {
                let id = r.try_get("id")?;
                let quantity = r.try_get("qty")?;
                Ok(BranchInventory {
                    id,
                    business_id: b,
                    branch_id: branch,
                    product_id: id,
                    item_id: id,
                    name: r.try_get("name")?,
                    sku: r.try_get::<Option<String>, _>("sku")?.unwrap_or_default(),
                    unit: r
                        .try_get::<Option<String>, _>("unit")?
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| "units".into()),
                    quantity,
                    current_qty: quantity,
                    reorder_point: r.try_get("rp")?,
                    reorder_quantity: r.try_get("rq")?,
                    low_stock_threshold: r.try_get("threshold")?,
                    updated_at: timestamp(r.try_get("updated_at")?),
                })
            })
            .collect()
    }
}
