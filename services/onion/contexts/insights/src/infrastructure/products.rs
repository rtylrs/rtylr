use super::{cents, major, Range, Store};
use chrono::{Days, NaiveDateTime};
use voxie_contracts::contracts::insights::product::v1::types::*;
struct Sale {
    product: i64,
    name: String,
    category: i64,
    label: String,
    units: f64,
    revenue: i64,
}
impl Store {
    pub async fn performance(&self, b: i64) -> sqlx::Result<GetProductPerformanceResponse> {
        let (total_skus,active_skus,out_of_stock,margin)=sqlx::query_as::<_,(i64,i64,i64,Option<f64>)>("SELECT COUNT(*),COUNT(IF(is_active,1,NULL)),COUNT(IF(track_inventory AND stock_quantity<=0,1,NULL)),CAST(AVG(IF(is_active AND sale_price>0,(sale_price-cost_price)/sale_price*100,NULL)) AS DOUBLE) FROM erp_products WHERE business_id=?").bind(b).fetch_one(&self.0).await?;
        Ok(GetProductPerformanceResponse {
            total_skus,
            active_skus,
            out_of_stock,
            avg_margin_pct: margin.map(|m| major(cents(m))),
        })
    }
    async fn product_sales(
        &self,
        b: i64,
        start: NaiveDateTime,
        end: Option<NaiveDateTime>,
    ) -> sqlx::Result<Vec<Sale>> {
        let rows=sqlx::query_as::<_,(i64,String,i64,String,f64,f64)>("SELECT p.id,p.name,COALESCE(c.id,0),COALESCE(c.name,'Uncategorised'),CAST(COALESCE(SUM(i.quantity),0) AS DOUBLE),CAST(COALESCE(SUM(i.total),0) AS DOUBLE)
            FROM pos_order_items i JOIN pos_orders o ON o.id=i.order_id
            JOIN erp_products p ON p.business_id=o.business_id AND p.id=i.menu_item_id
            LEFT JOIN erp_categories c ON c.business_id=p.business_id AND c.id=p.category_id
            WHERE o.business_id=? AND o.payment_status='paid' AND i.status<>'cancelled' AND o.created_at>=? AND (? IS NULL OR o.created_at<=?)
            GROUP BY p.id,p.name,c.id,c.name").bind(b).bind(start).bind(end).bind(end).fetch_all(&self.0).await?;
        Ok(rows
            .into_iter()
            .map(|(product, name, category, label, units, value)| Sale {
                product,
                name,
                category,
                label,
                units,
                revenue: cents(value),
            })
            .collect())
    }
    pub async fn best(
        &self,
        b: i64,
        now: NaiveDateTime,
        limit: i32,
    ) -> sqlx::Result<GetBestSellersResponse> {
        let mut products = self
            .product_sales(b, now - Days::new(30), None)
            .await?
            .into_iter()
            .map(|s| BestSeller {
                product_id: s.product,
                name: s.name,
                units_sold: major(cents(s.units)),
                revenue_minor_units: s.revenue,
            })
            .collect::<Vec<_>>();
        products.sort_by(|a, b| {
            b.units_sold
                .total_cmp(&a.units_sold)
                .then(a.product_id.cmp(&b.product_id))
        });
        products.truncate(if limit < 1 {
            10
        } else {
            limit.min(100) as usize
        });
        Ok(GetBestSellersResponse { products })
    }
    pub async fn categories(
        &self,
        b: i64,
        now: NaiveDateTime,
    ) -> sqlx::Result<GetCategoryPerformanceResponse> {
        let start = Range::new("month".into(), &now.date().to_string())
            .start
            .and_time(chrono::NaiveTime::MIN);
        let mut groups = std::collections::HashMap::new();
        for s in self.product_sales(b, start, Some(now)).await? {
            let row = groups.entry(s.category).or_insert_with(|| CategorySales {
                category_id: s.category,
                category_name: s.label,
                ..Default::default()
            });
            row.units_sold += s.units;
            row.revenue_minor_units += s.revenue;
        }
        let mut categories = groups.into_values().collect::<Vec<_>>();
        for c in &mut categories {
            c.units_sold = major(cents(c.units_sold))
        }
        categories.sort_by(|a, b| {
            b.revenue_minor_units
                .cmp(&a.revenue_minor_units)
                .then(a.category_id.cmp(&b.category_id))
        });
        Ok(GetCategoryPerformanceResponse { categories })
    }
    pub async fn slow(
        &self,
        b: i64,
        now: NaiveDateTime,
        days: i32,
    ) -> sqlx::Result<GetSlowMoversResponse> {
        let cutoff = now - Days::new(if days < 1 { 60 } else { days.min(365) as u64 });
        let products=sqlx::query_as::<_,(i64,String,f64)>("SELECT p.id,p.name,CAST(COALESCE(p.stock_quantity,0) AS DOUBLE) FROM erp_products p WHERE p.business_id=? AND p.is_active AND NOT EXISTS(SELECT 1 FROM pos_order_items i JOIN pos_orders o ON o.id=i.order_id WHERE o.business_id=p.business_id AND i.menu_item_id=p.id AND o.created_at>=?) ORDER BY p.name,p.id LIMIT 500").bind(b).bind(cutoff).fetch_all(&self.0).await?.into_iter().map(|(product_id,name,stock)|SlowMover{product_id,name,stock_quantity:major(cents(stock))}).collect();
        Ok(GetSlowMoversResponse { products })
    }
    pub async fn buckets(&self, b: i64) -> sqlx::Result<Vec<MarginBucket>> {
        let rows=sqlx::query_as::<_,(i64,i64)>("SELECT CAST(CASE WHEN margin<0 THEN 0 WHEN margin<10 THEN 1 WHEN margin<25 THEN 2 WHEN margin<50 THEN 3 WHEN margin<75 THEN 4 ELSE 5 END AS SIGNED) bucket,COUNT(*) FROM
            (SELECT (sale_price-cost_price)/sale_price*100 margin FROM erp_products WHERE business_id=? AND is_active AND sale_price>0) m WHERE margin>=-1000 AND margin<1000 GROUP BY bucket").bind(b).fetch_all(&self.0).await?;
        let mut counts = [0; 6];
        for (idx, count) in rows {
            counts[idx as usize] = count
        }
        let bounds = [
            ("<0%", -1000., 0.),
            ("0-10%", 0., 10.),
            ("10-25%", 10., 25.),
            ("25-50%", 25., 50.),
            ("50-75%", 50., 75.),
            ("75%+", 75., 1000.),
        ];
        Ok(bounds
            .into_iter()
            .zip(counts)
            .map(
                |((label, lower_pct, upper_pct), product_count)| MarginBucket {
                    label: label.into(),
                    lower_pct,
                    upper_pct,
                    product_count,
                },
            )
            .collect())
    }
    pub async fn margins(&self, b: i64) -> sqlx::Result<Vec<ProductMargin>> {
        // The lifetime table includes unpaid and cancelled lines.
        // Added up per product first, so each product is looked up once and not once per line sold.
        let rows = sqlx::query_as::<_, (i64, String, f64, i64, Option<i64>)>(
            "SELECT p.id,p.name,CAST(sold.units AS DOUBLE),CAST(COALESCE(sold.total,0)*100 AS SIGNED) revenue,NULLIF(CAST(p.cost_price*100 AS SIGNED),0)
            FROM (SELECT i.menu_item_id,SUM(i.quantity) units,SUM(i.total) total FROM pos_orders o JOIN pos_order_items i ON i.order_id=o.id
                WHERE o.business_id=? GROUP BY i.menu_item_id HAVING units>0) sold
            JOIN erp_products p ON p.id=sold.menu_item_id AND p.business_id=? ORDER BY revenue DESC,p.id LIMIT 200",
        )
        .bind(b)
        .bind(b)
        .fetch_all(&self.0)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(product_id, name, units_sold, revenue_minor_units, cost_minor_units)| {
                    ProductMargin {
                        product_id,
                        name,
                        units_sold,
                        revenue_minor_units,
                        cost_minor_units,
                    }
                },
            )
            .collect())
    }
}
