use super::Store;
use crate::{
    domain::{reports::ScheduleOrder, Ranking},
    reports::*,
};
use sqlx::{mysql::MySqlRow, Row};
const SELECT:&str="SELECT id,template_id,cadence,channel,recipient,is_active,DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ') FROM insights_scheduled_reports WHERE business_id=?";
fn decode(r: MySqlRow) -> sqlx::Result<ScheduledReport> {
    let template_name: String = r.try_get(1)?;
    Ok(ScheduledReport {
        id: r.try_get(0)?,
        template_id: template_name.parse().unwrap_or_default(),
        template_name,
        frequency: r.try_get(2)?,
        channel: r.try_get(3)?,
        recipient_email: r.try_get(4)?,
        is_active: r.try_get(5)?,
        created_at: r.try_get(6)?,
        ..Default::default()
    })
}
impl Store {
    pub async fn schedules(
        &self,
        b: i64,
        p: Ranking,
        order: ScheduleOrder,
    ) -> sqlx::Result<ListScheduledReportsResponse> {
        let page = format!("{SELECT} ORDER BY {} LIMIT ? OFFSET ?", order.sql());
        let (total, reports) = tokio::try_join!(
            sqlx::query_scalar(
                "SELECT COUNT(*) FROM insights_scheduled_reports WHERE business_id=?",
            )
            .bind(b)
            .fetch_one(&self.0),
            sqlx::query(sqlx::AssertSqlSafe(page))
                .bind(b)
                .bind(p.limit)
                .bind(p.offset())
                .fetch_all(&self.0),
        )?;
        let reports = reports
            .into_iter()
            .map(decode)
            .collect::<sqlx::Result<_>>()?;
        Ok(ListScheduledReportsResponse {
            reports,
            pagination: Some(Box::new(p.pagination(total))),
        })
    }
    pub async fn schedule(
        &self,
        b: i64,
        id: Option<i64>,
        f: CreateScheduledReportRequest,
        active: Option<bool>,
    ) -> sqlx::Result<ScheduledReport> {
        let id = if let Some(id) = id {
            let result=sqlx::query("UPDATE insights_scheduled_reports SET template_id=?,cadence=?,channel=?,recipient=?,is_active=COALESCE(?,is_active) WHERE business_id=? AND id=?").bind(f.template_slug).bind(f.frequency).bind(f.channel).bind(f.recipient_email).bind(active).bind(b).bind(id).execute(&self.0).await?;
            if result.rows_affected() == 0 {
                return Err(sqlx::Error::RowNotFound);
            }
            id
        } else {
            sqlx::query("INSERT INTO insights_scheduled_reports(owner_id,business_id,template_id,cadence,channel,recipient,is_active) VALUES(?,?,?,?,?,?,?)").bind(b).bind(b).bind(f.template_slug).bind(f.frequency).bind(f.channel).bind(f.recipient_email).bind(active.unwrap_or(true)).execute(&self.0).await?.last_insert_id() as i64
        };
        decode(
            sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=?")))
                .bind(b)
                .bind(id)
                .fetch_one(&self.0)
                .await?,
        )
    }
    pub async fn delete_schedule(&self, b: i64, id: i64) -> sqlx::Result<()> {
        if sqlx::query("DELETE FROM insights_scheduled_reports WHERE business_id=? AND id=?")
            .bind(b)
            .bind(id)
            .execute(&self.0)
            .await?
            .rows_affected()
            == 0
        {
            return Err(sqlx::Error::RowNotFound);
        }
        Ok(())
    }
}
