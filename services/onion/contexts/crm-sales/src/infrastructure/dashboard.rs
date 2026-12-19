use super::SqlSales;
use chrono::NaiveDateTime;
impl SqlSales {
    pub async fn pipeline_total(&self, b: i64) -> sqlx::Result<(i64, i64)> {
        sqlx::query_as("SELECT COUNT(*),CAST(COALESCE(SUM(IF(billing='monthly',value*12,value)),0)*100 AS SIGNED) FROM crm_deals WHERE business_id=? AND status='open'").bind(b).fetch_one(&self.0).await
    }
    pub async fn won_between(
        &self,
        b: i64,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> sqlx::Result<(i64, i64)> {
        sqlx::query_as("SELECT COUNT(*),CAST(COALESCE(SUM(IF(billing='monthly',value*12,value)),0)*100 AS SIGNED) FROM crm_deals WHERE business_id=? AND status='won' AND closed_at BETWEEN ? AND ?").bind(b).bind(start).bind(end).fetch_one(&self.0).await
    }
    pub async fn recurring_revenue(
        &self,
        b: i64,
        start: NaiveDateTime,
        now: NaiveDateTime,
    ) -> sqlx::Result<(i64, i64, i64)> {
        sqlx::query_as("SELECT COUNT(IF(active_now,1,NULL)),
            CAST(ROUND(COALESCE(SUM(IF(active_now,monthly,0)),0),2)*100 AS SIGNED),
            CAST(ROUND(COALESCE(SUM(IF(active_prior,monthly,0)),0),2)*100 AS SIGNED)
            FROM (SELECT signed_at<=DATE(?) AND (start_date IS NULL OR start_date<=DATE(?)) AND (end_date IS NULL OR end_date>=DATE(?)) active_now,
                signed_at<DATE(?) AND (start_date IS NULL OR start_date<DATE(?)) AND (end_date IS NULL OR end_date>=DATE(?)) active_prior,
                IF(mrr>0,mrr,IF(billing='monthly',value,value/12)) monthly
                FROM crm_contracts WHERE business_id=? AND billing IN ('monthly','yearly')) contracts")
            .bind(now).bind(now).bind(now).bind(start).bind(start).bind(start).bind(b).fetch_one(&self.0).await
    }
}
