use super::Store;
use crate::domain::{cents, major, Ranking};
use onion_finance_reports::domain::Range;
use voxie_contracts::contracts::insights::customer::v1::types::*;
impl Store {
    pub async fn buyers(&self, b: i64, r: &Range) -> sqlx::Result<(i64, i64)> {
        sqlx::query_as("SELECT COUNT(IF(last_paid>=?,1,NULL)),COUNT(IF(last_paid<?,1,NULL)) FROM
            (SELECT customer_id,MAX(created_at) last_paid FROM pos_orders WHERE business_id=? AND customer_id IS NOT NULL
            AND payment_status='paid' AND created_at<DATE_ADD(?,INTERVAL 1 DAY) GROUP BY customer_id) cohort")
            .bind(r.start).bind(r.start).bind(b).bind(r.end).fetch_one(&self.0).await
    }
    pub async fn customers(&self, b: i64, r: &Range) -> sqlx::Result<(i64, i64)> {
        sqlx::query_as("SELECT COUNT(*),COUNT(IF(created_at>=?,1,NULL)) FROM crm_customers WHERE business_id=? AND created_at<DATE_ADD(?,INTERVAL 1 DAY)")
            .bind(r.start).bind(b).bind(r.end).fetch_one(&self.0).await
    }
    pub async fn top(&self, b: i64, r: Range, p: Ranking) -> sqlx::Result<GetTopCustomersResponse> {
        let total = async {
            sqlx::query_scalar("SELECT COUNT(DISTINCT customer_id) FROM pos_orders WHERE business_id=? AND payment_status='paid' AND created_at>=? AND created_at<DATE_ADD(?,INTERVAL 1 DAY)").bind(b).bind(r.start).bind(r.end).fetch_one(&self.0).await
        };
        let rows = async {
            sqlx::query_as::<_,(i64,String,f64,i64,String)>("SELECT t.customer_id,IF(c.id IS NULL,t.name,CONCAT_WS(' ',c.first_name,c.last_name)),CAST(COALESCE(t.spend,0) AS DOUBLE),t.orders,DATE_FORMAT(t.last_paid,'%Y-%m-%dT%H:%i:%sZ')
            FROM (SELECT customer_id,COALESCE(MAX(customer_name),'') name,SUM(total) spend,COUNT(id) orders,MAX(created_at) last_paid
            FROM pos_orders WHERE business_id=? AND customer_id IS NOT NULL AND payment_status='paid' AND created_at>=? AND created_at<DATE_ADD(?,INTERVAL 1 DAY)
            GROUP BY customer_id) t LEFT JOIN crm_customers c ON c.business_id=? AND c.id=t.customer_id
            ORDER BY IF(?,t.orders,t.spend)*? DESC,t.customer_id LIMIT ? OFFSET ?").bind(b).bind(r.start).bind(r.end).bind(b).bind(p.by_count).bind(if p.descending{1}else{-1}).bind(p.limit).bind(p.offset()).fetch_all(&self.0).await
        };
        let (total, rows) = tokio::try_join!(total, rows)?;
        let customers = rows
            .into_iter()
            .map(
                |(id, name, spent, orders, last_order_at)| TopCustomerEntry {
                    id,
                    name: name.trim().into(),
                    total_spent: major(cents(spent)),
                    order_count: orders as i32,
                    last_order_at,
                },
            )
            .collect();
        Ok(GetTopCustomersResponse {
            customers,
            pagination: Some(Box::new(p.pagination(total))),
        })
    }
    pub async fn ltv(&self, b: i64) -> sqlx::Result<LTVAnalysis> {
        let customers = async {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM crm_customers WHERE business_id=?")
                .bind(b)
                .fetch_one(&self.0)
                .await
        };
        let rows = async {
            sqlx::query_as::<_,(i64,i64)>("SELECT CAST(CASE WHEN spend<100 THEN 0 WHEN spend<500 THEN 1 WHEN spend<1000 THEN 2 WHEN spend<5000 THEN 3 WHEN spend<10000 THEN 4 ELSE 5 END AS SIGNED) bucket,COUNT(*)
            FROM (SELECT customer_id,COALESCE(SUM(total),0) spend FROM pos_orders WHERE business_id=? AND customer_id IS NOT NULL AND payment_status='paid' GROUP BY customer_id) buyers WHERE spend>=0 GROUP BY bucket").bind(b).fetch_all(&self.0).await
        };
        let (customers, rows) = tokio::try_join!(customers, rows)?;
        let mut counts = [0i64; 6];
        for (bucket, count) in rows {
            counts[bucket as usize] = count
        }
        counts[0] += (customers - counts.iter().sum::<i64>()).max(0);
        let ranges = [
            ("0-100", 0, 100),
            ("100-500", 100, 500),
            ("500-1k", 500, 1000),
            ("1k-5k", 1000, 5000),
            ("5k-10k", 5000, 10000),
            ("10k+", 10000, 0),
        ];
        // The legacy response adds half the upper bound to the lower bound.
        let segments = ranges
            .into_iter()
            .zip(counts)
            .map(|((label, low, high), count)| LTVSegment {
                segment: label.into(),
                avg_ltv: f64::from(low + high / 2),
                customer_count: count as i32,
            })
            .collect();
        Ok(LTVAnalysis {
            segments,
            ..Default::default()
        })
    }
}
