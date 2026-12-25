use crate::wire::{InventoryReportItem, StockLevel, ValuationItem};
use sqlx::{MySql, MySqlPool, QueryBuilder, Row};
pub struct Store(pub MySqlPool);
const VALUE: &str = "CAST(stock_quantity*cost_price AS DECIMAL(18,4))";
// The one definition of inventory value: open cost layers of active, tracked products at
// active locations. A level at zero or below is worth nothing, even if a layer was left there.
const VALUED_FROM: &str = "stock_levels sl JOIN stock_locations l ON l.id=sl.location_id AND l.owner_id=sl.owner_id AND l.is_active=TRUE
JOIN erp_products p ON p.id=sl.product_id AND p.business_id=sl.business_id
LEFT JOIN (SELECT owner_id,business_id,product_id,location_id,SUM(quantity_remaining*unit_cost) cost
 FROM inventory_cost_layers WHERE business_id=? AND quantity_remaining>0 GROUP BY owner_id,business_id,product_id,location_id) cl
 ON cl.owner_id=sl.owner_id AND cl.business_id=sl.business_id AND cl.product_id=sl.product_id AND cl.location_id=sl.location_id";
const VALUED_WHERE: &str =
    "sl.business_id=? AND p.is_active=TRUE AND p.track_inventory=TRUE AND sl.on_hand>0";
fn groups() -> String {
    format!("SELECT COALESCE(c.name,'Uncategorized') category_name,l.name warehouse_name,COUNT(DISTINCT p.id) total_items,SUM(COALESCE(cl.cost,0)) total_value
FROM {VALUED_FROM} LEFT JOIN erp_categories c ON c.id=p.category_id AND c.business_id=p.business_id
WHERE {VALUED_WHERE} GROUP BY c.name,l.name")
}
impl Store {
    pub async fn levels(&self, b: i64, ids: &[i64]) -> sqlx::Result<Vec<StockLevel>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let mut q=QueryBuilder::<MySql>::new("SELECT sl.product_id,CAST(l.kind AS CHAR),w.id,COALESCE(w.name,l.name) location_name,CAST(sl.on_hand AS DOUBLE)
        FROM stock_levels sl JOIN stock_locations l ON l.id=sl.location_id AND l.business_id=sl.business_id
        LEFT JOIN erp_warehouses w ON l.source_table='erp_warehouses' AND w.id=l.source_id AND w.business_id=sl.business_id WHERE sl.business_id=");
        q.push_bind(b)
            .push(" AND sl.owner_id=")
            .push_bind(b)
            .push(" AND sl.product_id IN (");
        let mut values = q.separated(",");
        for id in ids {
            values.push_bind(*id);
        }
        q.push(") AND sl.on_hand<>0 ORDER BY sl.product_id,location_name,l.id");
        Ok(
            q.build_query_as::<(i64, String, Option<i64>, String, f64)>()
                .fetch_all(&self.0)
                .await?
                .into_iter()
                .map(
                    |(product_id, location_kind, wh, location_name, on_hand)| StockLevel {
                        product_id,
                        location_kind,
                        warehouse_id: wh.unwrap_or_default(),
                        location_name,
                        on_hand,
                    },
                )
                .collect(),
        )
    }
    pub async fn report(
        &self,
        b: i64,
        low: bool,
        limit: i64,
        offset: i64,
    ) -> sqlx::Result<(Vec<InventoryReportItem>, i64, f64)> {
        let mut filter =
            "FROM erp_products WHERE business_id=? AND track_inventory=TRUE AND is_active=TRUE"
                .to_owned();
        if low {
            filter.push_str(
                " AND low_stock_threshold IS NOT NULL AND stock_quantity<=low_stock_threshold",
            )
        }
        let order = if low { "stock_quantity" } else { "name" };
        let sql=format!("SELECT id,name,sku,unit,CAST(stock_quantity AS DOUBLE),CAST(low_stock_threshold AS DOUBLE),CAST(reorder_quantity AS DOUBLE),CAST(cost_price AS DOUBLE),CAST(sale_price AS DOUBLE),CAST({VALUE} AS DOUBLE),CAST(low_stock_threshold IS NOT NULL AND stock_quantity<=low_stock_threshold AS SIGNED) {filter} ORDER BY {order},id LIMIT ? OFFSET ?");
        let totals = format!("SELECT COUNT(*),CAST(COALESCE(SUM({VALUE}),0) AS DOUBLE) {filter}");
        let (rows, (total, value)) = tokio::try_join!(
            sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                .bind(b)
                .bind(limit)
                .bind(offset)
                .fetch_all(&self.0),
            sqlx::query_as::<_, (i64, f64)>(sqlx::AssertSqlSafe(totals.as_str()))
                .bind(b)
                .fetch_one(&self.0),
        )?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(InventoryReportItem {
                product_id: row.try_get(0)?,
                product_name: row.try_get(1)?,
                sku: row.try_get::<Option<String>, _>(2)?.unwrap_or_default(),
                unit: row.try_get::<Option<String>, _>(3)?.unwrap_or_default(),
                stock_quantity: row.try_get(4)?,
                low_stock_threshold: row.try_get::<Option<f64>, _>(5)?.unwrap_or_default(),
                reorder_quantity: row.try_get::<Option<f64>, _>(6)?.unwrap_or_default(),
                cost_price: row.try_get(7)?,
                sale_price: row.try_get(8)?,
                stock_value: row.try_get(9)?,
                is_low_stock: row.try_get::<i64, _>(10)? != 0,
            });
        }
        Ok((items, total, value))
    }
    pub async fn valuation(
        &self,
        b: i64,
        limit: i64,
        offset: i64,
    ) -> sqlx::Result<(Vec<ValuationItem>, i64, f64)> {
        let groups = groups();
        let sql=format!("SELECT category_name,warehouse_name,total_items,CAST(total_value AS DOUBLE),COUNT(*) OVER(),CAST(SUM(total_value) OVER() AS DOUBLE) FROM ({groups}) v ORDER BY v.total_value DESC,category_name,warehouse_name LIMIT ? OFFSET ?");
        let rows = sqlx::query_as::<_, (String, String, i64, f64, i64, f64)>(sqlx::AssertSqlSafe(
            sql.as_str(),
        ))
        .bind(b)
        .bind(b)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.0)
        .await?;
        // A page past the end has no row to carry the totals.
        let totals = rows.first().map(|row| (row.4, row.5));
        let items = rows
            .into_iter()
            .map(
                |(category_name, warehouse_name, total_items, total_value, ..)| ValuationItem {
                    category_name,
                    warehouse_name,
                    total_items,
                    total_value,
                    total_cost: total_value,
                },
            )
            .collect();
        if let Some((total, value)) = totals {
            return Ok((items, total, value));
        }
        let (total, value) = sqlx::query_as::<_, (i64, f64)>(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*),CAST(COALESCE(SUM(total_value),0) AS DOUBLE) FROM ({groups}) v"
        )))
        .bind(b)
        .bind(b)
        .fetch_one(&self.0)
        .await?;
        Ok((items, total, value))
    }
    /// The Valuation total in one aggregate, for screens that show only the sum.
    pub async fn total_value(&self, b: i64) -> sqlx::Result<f64> {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT CAST(COALESCE(SUM(cl.cost),0) AS DOUBLE) FROM {VALUED_FROM} WHERE {VALUED_WHERE}"
        )))
        .bind(b)
        .bind(b)
        .fetch_one(&self.0)
        .await
    }
}
