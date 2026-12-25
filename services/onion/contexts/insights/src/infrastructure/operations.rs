use super::{cents, major, Range, Store};
use chrono::{Datelike, Days, NaiveDate};
use voxie_contracts::contracts::insights::operation::v1::types::*;
impl Store {
    pub async fn operations(&self, b: i64) -> sqlx::Result<GetOperationsSummaryResponse> {
        let (active_staff,shifts_this_week,pending_time_off,open_leave_requests)=sqlx::query_as("SELECT
            (SELECT COUNT(*) FROM hr_employees WHERE business_id=? AND status='active'),
            (SELECT COUNT(*) FROM hr_shift_assignments WHERE business_id=? AND status<>'cancelled' AND date>=DATE_SUB(CURDATE(),INTERVAL WEEKDAY(CURDATE()) DAY) AND date<DATE_ADD(DATE_SUB(CURDATE(),INTERVAL WEEKDAY(CURDATE()) DAY),INTERVAL 7 DAY)),
            COUNT(IF(status='pending',1,NULL)),COUNT(IF(status NOT IN ('rejected','cancelled','completed'),1,NULL)) FROM hr_leave_requests WHERE business_id=?").bind(b).bind(b).bind(b).fetch_one(&self.0).await?;
        Ok(GetOperationsSummaryResponse {
            active_staff,
            shifts_this_week,
            pending_time_off,
            open_leave_requests,
        })
    }
    async fn employees(&self, b: i64, day: NaiveDate) -> sqlx::Result<i64> {
        sqlx::query_scalar("SELECT COUNT(*) FROM hr_employees WHERE business_id=? AND (start_date IS NULL OR start_date<=?) AND (end_date IS NULL OR end_date>?)").bind(b).bind(day).bind(day).fetch_one(&self.0).await
    }
    pub async fn headcount(&self, b: i64, r: Range) -> sqlx::Result<GetHeadcountMetricsResponse> {
        let before = r.start - Days::new(1);
        let (prior,current,hired,left)=sqlx::query_as::<_,(i64,i64,i64,i64)>("SELECT
            COUNT(IF((start_date IS NULL OR start_date<=?) AND (end_date IS NULL OR end_date>?),1,NULL)),
            COUNT(IF((start_date IS NULL OR start_date<=?) AND (end_date IS NULL OR end_date>?),1,NULL)),
            COUNT(IF(start_date BETWEEN ? AND ?,1,NULL)),COUNT(IF(end_date BETWEEN ? AND ?,1,NULL)) FROM hr_employees WHERE business_id=?").bind(before).bind(before).bind(r.end).bind(r.end).bind(r.start).bind(r.end).bind(r.start).bind(r.end).bind(b).fetch_one(&self.0).await?;
        let metrics = HeadcountMetrics {
            current: current as i32,
            hired_this_period: hired as i32,
            departed_this_period: left as i32,
            turnover_rate: if prior > 0 {
                left as f64 / prior as f64 * 100.
            } else {
                0.
            },
            ..Default::default()
        };
        Ok(GetHeadcountMetricsResponse {
            metrics: Some(Box::new(metrics)),
        })
    }
    pub async fn shifts(&self, b: i64, r: Range) -> sqlx::Result<GetShiftMetricsResponse> {
        let (all,complete,missed)=sqlx::query_as::<_,(i64,i64,i64)>("SELECT COUNT(IF(status<>'cancelled',1,NULL)),COUNT(IF(status='completed',1,NULL)),COUNT(IF(status='no_show',1,NULL)) FROM hr_shift_assignments WHERE business_id=? AND date BETWEEN ? AND ?").bind(b).bind(r.start).bind(r.end).fetch_one(&self.0).await?;
        let metrics = ShiftMetrics {
            total_shifts: all as i32,
            covered: complete as i32,
            missed: missed as i32,
            coverage_rate: if all > 0 {
                complete as f64 / all as f64 * 100.
            } else {
                0.
            },
            ..Default::default()
        };
        Ok(GetShiftMetricsResponse {
            metrics: Some(Box::new(metrics)),
        })
    }
    pub async fn leave(&self, b: i64, r: Range) -> sqlx::Result<GetTimeOffMetricsResponse> {
        let (pending,approved)=sqlx::query_as::<_,(i64,i64)>("SELECT COUNT(IF(status='pending',1,NULL)),COUNT(IF(status='approved',1,NULL)) FROM hr_leave_requests WHERE business_id=? AND start_date BETWEEN ? AND ?").bind(b).bind(r.start).bind(r.end).fetch_one(&self.0).await?;
        let metrics = TimeOffMetrics {
            pending: pending as i32,
            approved: approved as i32,
            total_requests: (pending + approved) as i32,
            ..Default::default()
        };
        Ok(GetTimeOffMetricsResponse {
            metrics: Some(Box::new(metrics)),
        })
    }
    pub async fn utilization(&self, b: i64, r: Range) -> sqlx::Result<GetUtilizationResponse> {
        let hours = async {
            sqlx::query_scalar::<_,f64>("SELECT CAST(COALESCE(SUM(TIME_TO_SEC(STR_TO_DATE(s.end_time,'%H:%i'))-TIME_TO_SEC(STR_TO_DATE(s.start_time,'%H:%i')))/3600,0) AS DOUBLE)
            FROM hr_shift_assignments a JOIN hr_shifts s ON s.id=a.shift_id AND s.business_id=a.business_id
            WHERE a.business_id=? AND a.status<>'cancelled' AND a.date BETWEEN ? AND ?").bind(b).bind(r.start).bind(r.end).fetch_one(&self.0).await
        };
        let (active, hours) = tokio::try_join!(self.employees(b, r.end), hours)?;
        let workdays = r
            .start
            .iter_days()
            .take_while(|d| *d <= r.end)
            .filter(|d| d.weekday().num_days_from_monday() < 5)
            .count();
        let available_hours = active as f64 * workdays as f64 * 8.;
        let total_hours = major(cents(hours));
        let metrics = UtilizationMetrics {
            available_hours,
            total_hours,
            avg_utilization: if available_hours > 0. {
                total_hours / available_hours * 100.
            } else {
                0.
            },
            ..Default::default()
        };
        Ok(GetUtilizationResponse {
            metrics: Some(Box::new(metrics)),
        })
    }
}
