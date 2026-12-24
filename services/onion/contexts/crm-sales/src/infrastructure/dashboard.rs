use super::SqlSales;
use chrono::NaiveDateTime;
impl SqlSales {
    pub async fn pipeline_total(&self, b: i64) -> sqlx::Result<(i64, i64)> {
        sqlx::query_as("SELECT COUNT(*),CAST(COALESCE(SUM(IF(billing='monthly',value*12,value)),0)*100 AS SIGNED) FROM crm_deals WHERE business_id=? AND status='open'").bind(b).fetch_one(&self.0).await
    }
    /// Value won in the current and prior windows, and the deals won from the start of the prior
    /// window to the end of the current one.
    pub async fn won_windows(
        &self,
        b: i64,
        [(start, end), (a, z)]: [(NaiveDateTime, NaiveDateTime); 2],
    ) -> sqlx::Result<(i64, i64, i64)> {
        sqlx::query_as(
            "SELECT CAST(COALESCE(SUM(IF(closed_at BETWEEN ? AND ?,annual,0)),0)*100 AS SIGNED),
            CAST(COALESCE(SUM(IF(closed_at BETWEEN ? AND ?,annual,0)),0)*100 AS SIGNED),COUNT(*)
            FROM (SELECT closed_at,IF(billing='monthly',value*12,value) annual FROM crm_deals
            WHERE business_id=? AND status='won' AND closed_at BETWEEN ? AND ?) won",
        )
        .bind(start)
        .bind(end)
        .bind(a)
        .bind(z)
        .bind(b)
        .bind(a)
        .bind(end)
        .fetch_one(&self.0)
        .await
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
