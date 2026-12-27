use crate::{domain, wire::*};
use sqlx::{mysql::MySqlRow, MySql, MySqlPool, QueryBuilder, Row};
pub struct Store(pub MySqlPool);
pub mod writes;
const BASE:&str="SELECT p.id,p.owner_id,p.business_id,p.category_id,p.supplier_id,p.name,p.sku,p.barcode,p.description,p.unit,
CAST(p.cost_price AS DOUBLE) cost,CAST(p.sale_price AS DOUBLE) sale,CAST(p.stock_quantity AS DOUBLE) stock,
CAST(p.low_stock_threshold AS DOUBLE) threshold,CAST(p.reorder_quantity AS DOUBLE) reorder_qty,p.is_active,p.track_inventory,p.is_supply,
DATE_FORMAT(p.created_at,'%Y-%m-%dT%H:%i:%sZ') created,DATE_FORMAT(p.updated_at,'%Y-%m-%dT%H:%i:%sZ') updated";
const DETAIL:&str=",p.brand_id,CAST(p.compare_at_price AS DOUBLE) compare_price,CAST(p.tax_rate AS DOUBLE) tax,p.currency,
CAST(p.weight AS DOUBLE) weight,p.weight_unit,CAST(p.length AS DOUBLE) length,CAST(p.width AS DOUBLE) width,CAST(p.height AS DOUBLE) height,
p.dimension_unit,p.country_of_origin,p.hs_code,p.allow_backorder,p.lead_time_days FROM erp_products p WHERE p.business_id=?";
fn product(r: MySqlRow, list: bool) -> sqlx::Result<Product> {
    let text = |key: &str| {
        r.try_get::<Option<String>, _>(key)
            .map(Option::unwrap_or_default)
    };
    let mut p = Product {
        id: r.try_get("id")?,
        owner_id: r.try_get("owner_id")?,
        business_id: r.try_get("business_id")?,
        category_id: r
            .try_get::<Option<i64>, _>("category_id")?
            .unwrap_or_default(),
        supplier_id: r
            .try_get::<Option<i64>, _>("supplier_id")?
            .unwrap_or_default(),
        name: text("name")?,
        sku: text("sku")?,
        barcode: text("barcode")?,
        description: text("description")?,
        unit: text("unit")?,
        cost_price: r.try_get("cost")?,
        sale_price: r.try_get("sale")?,
        stock_quantity: r.try_get("stock")?,
        low_stock_threshold: r
            .try_get::<Option<f64>, _>("threshold")?
            .unwrap_or_default(),
        reorder_quantity: r
            .try_get::<Option<f64>, _>("reorder_qty")?
            .unwrap_or_default(),
        is_active: r
            .try_get::<Option<bool>, _>("is_active")?
            .unwrap_or_default(),
        track_inventory: r
            .try_get::<Option<bool>, _>("track_inventory")?
            .unwrap_or_default(),
        is_supply: r.try_get("is_supply")?,
        created_at: text("created")?,
        updated_at: text("updated")?,
        ..Default::default()
    };
    if list {
        p.image_url = text("image_url")?;
    } else {
        p.brand_id = r.try_get::<Option<i64>, _>("brand_id")?.unwrap_or_default();
        p.compare_at_price = r.try_get("compare_price")?;
        p.tax_rate = r.try_get("tax")?;
        p.currency = text("currency")?;
        p.weight = r.try_get("weight")?;
        p.weight_unit = text("weight_unit")?;
        p.length = r.try_get("length")?;
        p.width = r.try_get("width")?;
        p.height = r.try_get("height")?;
        p.dimension_unit = text("dimension_unit")?;
        p.country_of_origin = text("country_of_origin")?;
        p.hs_code = text("hs_code")?;
        p.allow_backorder = r.try_get("allow_backorder")?;
        p.lead_time_days = r.try_get("lead_time_days")?;
    }
    Ok(p)
}
fn filters(q: &mut QueryBuilder<MySql>, b: i64, search: &str, category: i64) {
    q.push(" FROM erp_products p WHERE p.business_id=")
        .push_bind(b)
        .push(" AND TRIM(COALESCE(p.name,''))<>''");
    if !search.is_empty() {
        // FULLTEXT can omit short words and splits hyphenated SKUs into tokens.
        let pattern = onion_platform::search::pattern(search);
        q.push(" AND (p.barcode=")
            .push_bind(search.to_owned())
            .push(" OR p.sku LIKE ")
            .push_bind(pattern.clone())
            .push(" OR p.name LIKE ")
            .push_bind(pattern);
        let prefix = onion_platform::search::prefix(search);
        if !prefix.is_empty() {
            q.push(" OR MATCH(p.name,p.sku,p.barcode) AGAINST (")
                .push_bind(prefix)
                .push(" IN BOOLEAN MODE)");
        }
        q.push(")");
    }
    if category > 0 {
        q.push(" AND p.category_id=").push_bind(category);
    }
}
impl Store {
    pub async fn list(
        &self,
        b: i64,
        search: &str,
        category: i64,
        page: i64,
        page_size: i64,
    ) -> sqlx::Result<ListProductsResponse> {
        let mut q = QueryBuilder::new(BASE);
        q.push(",(SELECT url FROM erp_product_images img WHERE img.business_id=p.business_id AND img.product_id=p.id ORDER BY is_primary DESC,position,id LIMIT 1) image_url");
        filters(&mut q, b, search, category);
        q.push(" ORDER BY p.name,p.id LIMIT ")
            .push_bind(page_size + 1)
            .push(" OFFSET ")
            .push_bind((page - 1) * page_size);
        let mut count = QueryBuilder::new("SELECT COUNT(*)");
        filters(&mut count, b, search, category);
        let (mut rows, total) = tokio::try_join!(
            q.build().fetch_all(&self.0),
            count.build_query_scalar().fetch_one(&self.0),
        )?;
        let has_more = rows.len() > page_size as usize;
        rows.truncate(page_size as usize);
        let products = rows
            .into_iter()
            .map(|r| product(r, true))
            .collect::<sqlx::Result<_>>()?;
        Ok(ListProductsResponse {
            products,
            has_more,
            page,
            page_size,
            total,
        })
    }
    pub async fn get(&self, b: i64, id: Option<i64>, code: Option<&str>) -> sqlx::Result<Product> {
        let code = code.map(str::trim);
        if code == Some("") {
            return Err(sqlx::Error::RowNotFound);
        }
        let sql = format!("{BASE}{DETAIL} AND (p.id=? OR p.barcode=?) LIMIT 1");
        product(
            sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                .bind(b)
                .bind(id)
                .bind(code)
                .fetch_one(&self.0)
                .await?,
            false,
        )
    }
    pub async fn attributes(&self, b: i64, id: i64) -> sqlx::Result<Vec<ProductAttribute>> {
        let rows=sqlx::query_as::<_,(i64,String,String,i32)>("SELECT id,name,value,position FROM erp_product_attributes WHERE business_id=? AND product_id=? ORDER BY position,id").bind(b).bind(id).fetch_all(&self.0).await?;
        Ok(rows
            .into_iter()
            .map(|(id, name, value, position)| ProductAttribute {
                id,
                name,
                value,
                position,
            })
            .collect())
    }
    async fn low(&self, b: i64, reorder: bool) -> sqlx::Result<Vec<(DashboardLowStockItem, f64)>> {
        let tail = if reorder {
            "id LIMIT 101"
        } else {
            "stock_quantity,id LIMIT 5"
        };
        let sql=format!("SELECT id,name,COALESCE(sku,''),CAST(stock_quantity AS DOUBLE),CAST(low_stock_threshold AS DOUBLE),CAST(COALESCE(reorder_quantity,0) AS DOUBLE) FROM erp_products WHERE business_id=? AND is_active AND track_inventory AND stock_quantity<=low_stock_threshold ORDER BY stock_quantity-low_stock_threshold,{tail}");
        let rows = sqlx::query_as::<_, (i64, String, String, f64, f64, f64)>(sqlx::AssertSqlSafe(
            sql.as_str(),
        ))
        .bind(b)
        .fetch_all(&self.0)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(product_id, name, sku, current_stock, reorder_point, n)| {
                (
                    DashboardLowStockItem {
                        product_id,
                        name,
                        sku,
                        current_stock,
                        reorder_point,
                        warehouse_name: String::new(),
                    },
                    n,
                )
            })
            .collect())
    }
    pub async fn reorder(&self, b: i64) -> sqlx::Result<ListReorderSuggestionsResponse> {
        let items = self.low(b, true).await?;
        Ok(ListReorderSuggestionsResponse {
            has_more: items.len() > 100,
            suggestions: items
                .into_iter()
                .take(100)
                .map(|(item, n)| domain::suggestion(item, n))
                .collect(),
            ..Default::default()
        })
    }
    pub async fn dashboard(&self, b: i64) -> sqlx::Result<GetDashboardResponse> {
        let totals = async {
            sqlx::query_as::<_,(i64,i64,i64,i64)>("SELECT COUNT(*),COUNT(IF(track_inventory AND stock_quantity<=low_stock_threshold,1,NULL)),
        (SELECT COUNT(*) FROM erp_purchase_orders WHERE business_id=? AND status IN ('draft','sent','partial')),
        (SELECT COUNT(*) FROM erp_suppliers WHERE business_id=? AND is_active) FROM erp_products WHERE business_id=? AND is_active").bind(b).bind(b).bind(b).fetch_one(&self.0).await
        };
        let orders = async {
            // The dashboard reports every order in business currency.
            sqlx::query_as::<_,(i64,String,String,String,f64,String)>("SELECT po.id,po.po_number,COALESCE(s.name,'Unknown'),COALESCE(po.status,''),CAST(COALESCE(po.total,0) AS DOUBLE)/po.exchange_rate,COALESCE(DATE_FORMAT(po.created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM erp_purchase_orders po LEFT JOIN erp_suppliers s ON s.id=po.supplier_id AND s.business_id=po.business_id WHERE po.business_id=? ORDER BY po.created_at DESC,po.id DESC LIMIT 5").bind(b).fetch_all(&self.0).await
        };
        // Count per category first, so each category is looked up once and not once per product.
        let categories = async {
            sqlx::query_as::<_,(String,i64)>("SELECT COALESCE(c.name,'Uncategorized'),CAST(SUM(p.n) AS SIGNED) n
            FROM (SELECT category_id,COUNT(*) n FROM erp_products WHERE business_id=? AND is_active GROUP BY category_id) p
            LEFT JOIN erp_categories c ON c.id=p.category_id AND c.business_id=? GROUP BY c.id,c.name ORDER BY n DESC,c.id LIMIT 5").bind(b).bind(b).fetch_all(&self.0).await
        };
        // Valued like the Valuation page and the Balance Sheet: by cost layer, not cost_price.
        let inventory = onion_erp_inventory::infrastructure::Store(self.0.clone());
        let ((products, low, pending, suppliers), value, low_stock, orders, categories) = tokio::try_join!(
            totals,
            inventory.total_value(b),
            self.low(b, false),
            orders,
            categories
        )?;
        let low_stock_items = low_stock.into_iter().map(|(i, _)| i).collect();
        let recent_orders = orders
            .into_iter()
            .map(
                |(id, po_number, supplier_name, status, total, created_at)| DashboardRecentOrder {
                    id,
                    po_number,
                    supplier_name,
                    status,
                    total,
                    created_at,
                },
            )
            .collect();
        let top_categories = categories
            .into_iter()
            .map(|(name, n)| DashboardTopCategory {
                name,
                product_count: n as i32,
            })
            .collect();
        Ok(GetDashboardResponse {
            total_products: products as i32,
            low_stock_count: low as i32,
            pending_orders: pending as i32,
            total_suppliers: suppliers as i32,
            inventory_value: value,
            low_stock_items,
            recent_orders,
            top_categories,
        })
    }
}
