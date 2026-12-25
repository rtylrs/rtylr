mod lines;
pub(super) use lines::{readable, visible_tasks};
mod team;
use super::Store;
use crate::{
    domain::{clocked, Page},
    old::{WorkDay, WorkDayLine},
    time::UpsertWorkDayRequest,
};
use chrono::NaiveDate;
use sqlx::{mysql::MySqlRow, Row};

const DAY:&str="SELECT d.id,d.employee_id,CAST(d.date AS CHAR),d.timezone,d.work_mode,NULLIF(d.start_time,''),NULLIF(d.end_time,''),d.break_minutes,d.status,NULLIF(d.logged_by,0),NULLIF(d.approved_by,0),DATE_FORMAT(d.approved_at,'%Y-%m-%dT%H:%i:%sZ'),NULLIF(d.reopened_by,0),DATE_FORMAT(d.reopened_at,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(d.created_at,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(d.updated_at,'%Y-%m-%dT%H:%i:%sZ')";
fn day(r: MySqlRow) -> sqlx::Result<WorkDay> {
    let start_time: Option<String> = r.try_get(5)?;
    let end_time: Option<String> = r.try_get(6)?;
    let break_minutes = r.try_get(7)?;
    let clocked_minutes = clocked(
        start_time.as_deref().unwrap_or_default(),
        end_time.as_deref().unwrap_or_default(),
        break_minutes,
    );
    let logged_minutes = r.try_get::<i64, _>(16)? as i32;
    Ok(WorkDay {
        id: r.try_get(0)?,
        employee_id: r.try_get(1)?,
        user_id: None,
        date: r.try_get(2)?,
        timezone: r.try_get(3)?,
        work_mode: r.try_get(4)?,
        start_time,
        end_time,
        break_minutes,
        status: r.try_get(8)?,
        logged_by: r.try_get(9)?,
        approved_by: r.try_get(10)?,
        approved_at: r.try_get(11)?,
        reopened_by: r.try_get(12)?,
        reopened_at: r.try_get(13)?,
        created_at: r.try_get(14)?,
        updated_at: r.try_get(15)?,
        clocked_minutes,
        logged_minutes,
        gap_minutes: clocked_minutes.wrapping_sub(logged_minutes),
    })
}
const LINE:&str="SELECT id,work_day_id,NULLIF(project_id,0),NULLIF(task_id,0),NULLIF(work_type_id,0),NULLIF(work_mode,''),COALESCE(description,''),duration_minutes,is_billable,status,COALESCE(client_key,''),NULLIF(logged_by,0),DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ') FROM hr_time_entries WHERE owner_id=? AND business_id=? AND source='flow'";
fn line(r: MySqlRow) -> sqlx::Result<WorkDayLine> {
    Ok(WorkDayLine {
        id: r.try_get(0)?,
        work_day_id: r.try_get(1)?,
        project_id: r.try_get(2)?,
        task_id: r.try_get(3)?,
        work_type_id: r.try_get(4)?,
        work_mode: r.try_get(5)?,
        description: r.try_get(6)?,
        duration_minutes: r.try_get(7)?,
        is_billable: r.try_get(8)?,
        status: r.try_get(9)?,
        client_key: r.try_get(10)?,
        logged_by: r.try_get(11)?,
        created_at: r.try_get(12)?,
        updated_at: r.try_get(13)?,
    })
}
impl Store {
    pub async fn work_day(
        &self,
        b: i64,
        user: i64,
        date: NaiveDate,
    ) -> sqlx::Result<(Option<WorkDay>, Vec<WorkDayLine>)> {
        let Some(mut d)=sqlx::query(sqlx::AssertSqlSafe(format!("{DAY},CAST(0 AS SIGNED) FROM flow_work_days d WHERE business_id=? AND employee_id=? AND date=?"))).bind(b).bind(user).bind(date).try_map(day).fetch_optional(&self.0).await? else{return Ok((None,vec![]))};
        let lines = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{LINE} AND work_day_id=? ORDER BY id"
        )))
        .bind(b)
        .bind(b)
        .bind(d.id)
        .try_map(line)
        .fetch_all(&self.0)
        .await?;
        d.logged_minutes = lines
            .iter()
            .fold(0i32, |sum, l| sum.wrapping_add(l.duration_minutes));
        d.gap_minutes = d.clocked_minutes.wrapping_sub(d.logged_minutes);
        Ok((Some(d), lines))
    }
    pub async fn save_day(
        &self,
        b: i64,
        user: i64,
        date: NaiveDate,
        f: UpsertWorkDayRequest,
    ) -> sqlx::Result<Option<WorkDay>> {
        let mut tx = self.0.begin().await?;
        let status=sqlx::query_scalar::<_,String>("SELECT status FROM flow_work_days WHERE business_id=? AND employee_id=? AND date=? FOR UPDATE").bind(b).bind(user).bind(date).fetch_optional(&mut *tx).await?;
        if status.as_deref() == Some("approved") {
            return Ok(None);
        }
        sqlx::query("INSERT INTO flow_work_days(business_id,employee_id,date,timezone,work_mode,start_time,end_time,break_minutes,logged_by)
            VALUES(?,?,?,?,?,NULLIF(?,''),NULLIF(?,''),?,?) ON DUPLICATE KEY UPDATE timezone=VALUES(timezone),work_mode=VALUES(work_mode),start_time=VALUES(start_time),end_time=VALUES(end_time),break_minutes=VALUES(break_minutes),updated_at=CURRENT_TIMESTAMP")
            .bind(b).bind(user).bind(date).bind(f.timezone).bind(f.work_mode).bind(f.start_time).bind(f.end_time).bind(f.break_minutes).bind(user).execute(&mut *tx).await?;
        tx.commit().await?;
        self.work_day(b, user, date).await.map(|v| v.0)
    }
    pub async fn days(
        &self,
        b: i64,
        user: i64,
        from: NaiveDate,
        to: NaiveDate,
        p: &Page,
    ) -> sqlx::Result<(Vec<WorkDay>, i64)> {
        let filter=" FROM flow_work_days d WHERE d.business_id=? AND d.employee_id=? AND d.date BETWEEN ? AND ?";
        let total = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*){filter}")))
            .bind(b)
            .bind(user)
            .bind(from)
            .bind(to)
            .fetch_one(&self.0)
            .await?;
        let rows=sqlx::query(sqlx::AssertSqlSafe(format!("{DAY},CAST(COALESCE((SELECT SUM(duration_minutes) FROM hr_time_entries e WHERE e.business_id=d.business_id AND e.work_day_id=d.id AND e.source='flow'),0) AS SIGNED){filter} ORDER BY d.date DESC LIMIT ? OFFSET ?"))).bind(b).bind(user).bind(from).bind(to).bind(p.limit).bind(p.offset().min(i32::MAX.into())).try_map(day).fetch_all(&self.0).await?;
        Ok((rows, total))
    }
}
