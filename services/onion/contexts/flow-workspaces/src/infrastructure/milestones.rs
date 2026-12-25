use super::{Page, Store};
use crate::domain::Caller;
use sqlx::Row;
use voxie_contracts::contracts::flow::milestone::v2::types::{Milestone, MilestoneProject};

impl Store {
    pub async fn project_writer(&self, c: Caller, p: i64, admin: bool) -> sqlx::Result<bool> {
        let mut db = self.0.acquire().await?;
        let Some(r)=sqlx::query("SELECT p.owner_id,p.created_by,p.workspace_id,m.role,w.owner_id,wm.role FROM flow_projects p
        LEFT JOIN flow_project_members m ON m.project_id=p.id AND m.user_id=?
        LEFT JOIN flow_workspaces w ON w.id=p.workspace_id
        LEFT JOIN flow_workspace_members wm ON wm.workspace_id=w.id AND wm.user_id=?
        WHERE p.id=? AND IF(p.business_id=0 OR (p.is_personal AND p.business_id=p.owner_id),
          (w.business_id=? OR (COALESCE(w.business_id,0)=0 AND ? IN (p.owner_id,p.created_by))),p.business_id=?)")
        .bind(c.user).bind(c.user).bind(p).bind(c.business).bind(c.user).bind(c.business).fetch_optional(&mut *db).await? else{return Ok(false)};
        let owner = r.try_get::<i64, _>(0)?;
        if c.admin || owner == c.user {
            return Ok(true);
        }
        let allows = |role: &str| role == "admin" || (!admin && role == "member");
        if let Some(role) = r.try_get::<Option<&str>, _>(3)?.filter(|s| !s.is_empty()) {
            return Ok(allows(role));
        }
        if !admin
            && super::manages_project(
                &mut *db,
                c.business,
                c.user,
                owner,
                r.try_get(1)?,
                p,
                r.try_get(2)?,
            )
            .await?
        {
            return Ok(true);
        }
        Ok(r.try_get::<Option<i64>, _>(4)? == Some(c.user)
            || r.try_get::<Option<&str>, _>(5)?.is_some_and(allows))
    }
    pub async fn milestones(
        &self,
        c: Caller,
        w: Option<i64>,
        p: Option<i64>,
        page: &Page,
    ) -> sqlx::Result<(Vec<Milestone>, i64)> {
        let mut db = self.0.acquire().await?;
        let all = if let (None, Some(id)) = (w, p) {
            super::days::readable(&mut db, c, id, None).await?
        } else {
            false
        };
        let legacy = w.is_some();
        let rows=sqlx::query("SELECT m.id,m.project_id,m.name,COALESCE(m.description,''),COALESCE(m.status,IF(?,'','upcoming')),
        IF(?,m.due_date,m.target_date),m.project_name,COALESCE(m.color,''),
        COUNT(IF(?,mt.task_id,t.id)),COUNT(IF(t.status='done',1,NULL)),COUNT(IF(t.status NOT IN ('done','cancelled') AND t.due_date<CURDATE(),1,NULL))
        FROM (SELECT m.*,p.name project_name,p.color,ROW_NUMBER() OVER(ORDER BY IF(?,m.due_date,NULL),IF(?,NULL,m.created_at) DESC,m.id) seq
        FROM flow_milestones m LEFT JOIN flow_projects p ON p.id=m.project_id
        WHERE (? IS NULL OR m.project_id=?) AND
        (m.workspace_id=? OR (? IS NULL AND m.business_id=? AND (? IS NOT NULL OR p.archived_at IS NULL)
        AND (? OR ? IN (p.created_by,p.owner_id) OR EXISTS(SELECT 1 FROM flow_project_members pm WHERE pm.project_id=p.id AND pm.user_id=?))))
        ORDER BY seq LIMIT ? OFFSET ?) m
        LEFT JOIN flow_milestone_tasks mt ON mt.milestone_id=m.id
        LEFT JOIN flow_tasks t ON t.id=mt.task_id AND (? OR COALESCE(t.archived,0)=0)
        GROUP BY m.id ORDER BY MIN(m.seq)")
        .bind(legacy).bind(legacy).bind(legacy).bind(legacy).bind(legacy).bind(p).bind(p).bind(w).bind(w).bind(c.business).bind(p).bind(all).bind(c.user).bind(c.user).bind(page.limit).bind(page.offset().min(i32::MAX.into())).bind(legacy)
        .try_map(|r:sqlx::mysql::MySqlRow|{
            let name:Option<String>=r.try_get(6)?;
            let project=if legacy&&name.is_none(){None}else{Some(Box::new(MilestoneProject{name:name.unwrap_or_default(),color:r.try_get(7)?}))};
            let date:Option<chrono::NaiveDate>=r.try_get(5)?;
            let mut status:String=r.try_get(4)?;
            if legacy&&status!="completed"&&date<=Some(chrono::Utc::now().date_naive()){status="at_risk".into()}
            let task_count=r.try_get::<i64,_>(8)? as i32;
            let done_count=r.try_get::<i64,_>(9)? as i32;
            let progress=if legacy&&task_count>0{(done_count as f64/task_count as f64*100.) as i32}else{0};
            Ok(Milestone{id:r.try_get(0)?,project_id:r.try_get(1)?,name:r.try_get(2)?,description:r.try_get(3)?,status,target_date:date.map(|d|d.to_string()).unwrap_or_default(),project,task_count,done_count,progress,computed_progress:progress,overdue_count:r.try_get::<i64,_>(10)? as i32})
        }).fetch_all(&mut *db).await?;
        let total = if let Some(w) = w {
            sqlx::query_scalar("SELECT COUNT(*) FROM flow_milestones WHERE workspace_id=? AND (? IS NULL OR project_id=?)").bind(w).bind(p).bind(p).fetch_one(&mut *db).await?
        } else {
            rows.len() as i64
        };
        Ok((rows, total))
    }
    pub async fn create_milestone(
        &self,
        c: Caller,
        w: Option<i64>,
        m: &Milestone,
    ) -> sqlx::Result<i64> {
        let result=sqlx::query("INSERT INTO flow_milestones(owner_id,business_id,workspace_id,project_id,name,description,due_date,target_date,created_by,status) VALUES(?,?,?,?,?,NULLIF(?,''),?,NULLIF(?,''),?,?)")
        .bind(w.map_or(0,|_|c.user)).bind(c.business).bind(w).bind(m.project_id).bind(&m.name).bind(&m.description).bind(w.map(|_|&m.target_date)).bind(if w.is_none(){&m.target_date}else{""}).bind(w.map(|_|c.user)).bind(if w.is_some(){"upcoming"}else{"planning"}).execute(&self.0).await?;
        Ok(result.last_insert_id() as i64)
    }
    pub async fn milestone_project(&self, b: i64, id: i64) -> sqlx::Result<i64> {
        Ok(sqlx::query_scalar(
            "SELECT project_id FROM flow_milestones WHERE id=? AND business_id IN (0,?)",
        )
        .bind(id)
        .bind(b)
        .fetch_optional(&self.0)
        .await?
        .unwrap_or_default())
    }
    pub async fn update_milestone(
        &self,
        b: i64,
        m: &Milestone,
        modern: bool,
    ) -> sqlx::Result<bool> {
        let date = if modern { "target_date" } else { "due_date" };
        Ok(sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE flow_milestones SET name=?,description=COALESCE(NULLIF(?,''),description),status=COALESCE(NULLIF(?,''),status),completed_at=IF(?='completed',NOW(),completed_at),{date}=COALESCE(NULLIF(?,''),{date}) WHERE id=? AND project_id=? AND business_id IN (0,?)")))
            .bind(&m.name).bind(&m.description).bind(&m.status).bind(&m.status).bind(&m.target_date).bind(m.id).bind(m.project_id).bind(b).execute(&self.0).await?.rows_affected()>0)
    }
    pub async fn delete_milestone(&self, b: i64, p: i64, id: i64) -> sqlx::Result<bool> {
        let mut tx = self.0.begin().await?;
        if sqlx::query(
            "DELETE FROM flow_milestones WHERE id=? AND project_id=? AND business_id IN (0,?)",
        )
        .bind(id)
        .bind(p)
        .bind(b)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 0
        {
            return Ok(false);
        }
        sqlx::query("DELETE FROM flow_milestone_tasks WHERE milestone_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }
}
