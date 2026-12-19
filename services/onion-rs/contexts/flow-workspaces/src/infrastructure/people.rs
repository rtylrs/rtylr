use super::Store;
use onion_hr_leave::{application::LeaveRepository, infrastructure::SqlxLeaveRepository};
use voxie_contracts::contracts::flow::{
    presence::v1::types::{GetPresenceResponse, PresenceEntry},
    profile::v1::types::ProfileProject,
};
impl Store {
    pub async fn presence(
        &self,
        b: i64,
        user: i64,
        date: &str,
    ) -> sqlx::Result<Option<GetPresenceResponse>> {
        let hr = SqlxLeaveRepository::new(self.0.clone());
        let Ok(employee) = hr.get_employee_id_by_user_id(b, user).await else {
            return Ok(None);
        };
        if employee <= 0
            || !hr
                .has_permission(b, employee, "view_directory")
                .await
                .unwrap_or(false)
        {
            return Ok(None);
        }
        let rows=sqlx::query_as::<_,(i64,i64,String,String,String)>("SELECT e.id,COALESCE(e.user_id,0),e.first_name,e.last_name,COALESCE(NULLIF(d.work_mode,''),'not_started')
            FROM (SELECT id,business_id,user_id,first_name,last_name,status,CAST(created_at AS DATETIME) AS created_at FROM hr_employees WHERE business_id=? ORDER BY created_at DESC LIMIT 5000) e
            LEFT JOIN flow_work_days d ON d.business_id=e.business_id AND d.employee_id=e.id AND d.date=?
            WHERE e.status IN ('active','probation') ORDER BY e.created_at DESC").bind(b).bind(date).fetch_all(&self.0).await?;
        let leave = hr
            .list_leave_calendar(b, 0, date, date)
            .await
            .map_err(|_| sqlx::Error::Protocol("leave calendar unavailable".into()))?
            .into_iter()
            .filter(|r| r.status == "approved")
            .map(|r| r.employee_id)
            .collect::<std::collections::HashSet<_>>();
        let presence = rows
            .into_iter()
            .map(|(id, user, first, last, mode)| PresenceEntry {
                employee_id: id.to_string(),
                user_id: user.to_string(),
                first_name: Some(first),
                last_name: Some(last),
                status: if leave.contains(&id) {
                    "on_leave".into()
                } else {
                    mode
                },
            })
            .collect();
        Ok(Some(GetPresenceResponse {
            presence,
            date: date.into(),
        }))
    }
    pub async fn public_projects(&self, b: i64, user: i64) -> sqlx::Result<Vec<ProfileProject>> {
        let rows=sqlx::query_as::<_,(i64,String,String,String,String,String,i64,i64)>("SELECT p.id,p.name,COALESCE(p.icon,''),COALESCE(p.color,''),COALESCE(p.description,''),COALESCE(p.status,'active'),
            COUNT(IF(t.id IS NOT NULL AND COALESCE(s.bucket,t.status,'todo')<>'cancelled',1,NULL)),COUNT(IF(COALESCE(s.bucket,t.status)='done',1,NULL))
            FROM flow_projects p LEFT JOIN flow_tasks t ON t.project_id=p.id AND t.parent_task_id IS NULL AND COALESCE(t.archived,FALSE)=FALSE
            LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id
            WHERE p.business_id=? AND p.created_by=? AND p.visibility='public' AND p.is_personal=FALSE AND p.archived_at IS NULL
            GROUP BY p.id ORDER BY p.created_at DESC,p.id DESC LIMIT 24").bind(b).bind(user).fetch_all(&self.0).await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, name, icon, color, description, status, total, done)| ProfileProject {
                    id,
                    name,
                    icon,
                    color,
                    description,
                    status,
                    task_count: total as i32,
                    completed_count: done as i32,
                },
            )
            .collect())
    }
}
