use super::Store;
use crate::domain::{
    fields::{Error, Field},
    hierarchy::{task_date, Node},
    statuses, Caller,
};
use sqlx::{types::Json, Row};
use voxie_contracts::contracts::flow::task::v2::types::{CreateTaskRequest, TaskFieldValueInput};
impl Store {
    pub(super) async fn grant_assignment(
        tx: &mut sqlx::MySqlConnection,
        c: Caller,
        p: i64,
        assignee: Option<i64>,
    ) -> sqlx::Result<()> {
        if let Some(user) = assignee.filter(|v| *v > 0 && *v != c.user) {
            sqlx::query("INSERT INTO flow_project_members(project_id,user_id,role)
                SELECT p.id,?,'member' FROM flow_projects p WHERE p.id=? AND p.business_id=? AND ? NOT IN (p.owner_id,p.created_by)
                AND NOT EXISTS(SELECT 1 FROM flow_workspace_members wm WHERE wm.workspace_id=p.workspace_id AND wm.user_id=?)
                ON DUPLICATE KEY UPDATE role=flow_project_members.role")
                .bind(user).bind(p).bind(c.business).bind(user).bind(user).execute(tx).await?;
        }
        Ok(())
    }
    pub async fn status_project(&self, b: i64, id: i64) -> sqlx::Result<i64> {
        sqlx::query_scalar("SELECT project_id FROM flow_statuses WHERE business_id=? AND id=?")
            .bind(b)
            .bind(id)
            .fetch_one(&self.0)
            .await
    }
    pub async fn cycle_scope(&self, b: i64, id: i64) -> sqlx::Result<Option<(Option<i64>, bool)>> {
        sqlx::query_as("SELECT project_id,COALESCE(status='completed',FALSE) FROM flow_cycles WHERE business_id=? AND id=?").bind(b).bind(id).fetch_optional(&self.0).await
    }
    async fn append_cycle(
        &self,
        b: i64,
        p: i64,
        task: i64,
        cycle: i64,
    ) -> sqlx::Result<(String, i64)> {
        let mut tx = self.0.begin().await?;
        let result = Self::place_in_cycle(&mut tx, b, p, task, cycle).await?;
        tx.commit().await?;
        Ok(result)
    }
    pub(super) async fn place_in_cycle(
        tx: &mut sqlx::MySqlConnection,
        b: i64,
        p: i64,
        task: i64,
        cycle: i64,
    ) -> sqlx::Result<(String, i64)> {
        let name=sqlx::query_scalar("SELECT name FROM flow_cycles WHERE business_id=? AND project_id=? AND id=? AND COALESCE(status,'upcoming')<>'completed' FOR UPDATE")
            .bind(b).bind(p).bind(cycle).fetch_one(&mut *tx).await?;
        let rank=sqlx::query_scalar::<_,i64>("SELECT CAST(COALESCE(MAX(sort_rank),0)+1024 AS SIGNED) FROM flow_cycle_tasks WHERE cycle_id=?")
            .bind(cycle).fetch_one(&mut *tx).await?;
        sqlx::query("INSERT INTO flow_cycle_tasks(cycle_id,task_id,sort_rank) VALUES(?,?,?)")
            .bind(cycle)
            .bind(task)
            .bind(rank)
            .execute(&mut *tx)
            .await?;
        Ok((name, rank))
    }
    pub async fn attach_new_task(
        &self,
        b: i64,
        t: &mut voxie_contracts::contracts::flow::task::v2::types::FlowTask,
        milestone: Option<i64>,
        cycle: Option<i64>,
        points: Option<i32>,
    ) {
        if let Some(id) = milestone {
            match sqlx::query("INSERT INTO flow_milestone_tasks(milestone_id,task_id) SELECT id,? FROM flow_milestones WHERE id=? AND project_id=? AND business_id IN (0,?)")
                .bind(t.id).bind(id).bind(t.project_id).bind(b).execute(&self.0).await{
                Ok(r) if r.rows_affected()==1=>t.milestone_id=Some(id),
                Err(e)=>eprintln!("Flow milestone link failed: {e}"),
                _=>{}
            }
        }
        if let Some(id) = cycle {
            match self.append_cycle(b, t.project_id, t.id, id).await {
                Ok((name, rank)) => {
                    t.cycle_id = Some(id);
                    t.cycle_name = name;
                    t.plan_rank = Some(rank);
                }
                Err(e) => eprintln!("Flow cycle placement failed: {e}"),
            }
        }
        if let Some(n) = points.filter(|n| *n != 0) {
            match sqlx::query("UPDATE flow_tasks SET story_points=? WHERE business_id=? AND id=? AND project_id=?")
                .bind(n).bind(b).bind(t.id).bind(t.project_id).execute(&self.0).await{
                Ok(r) if r.rows_affected()==1=>t.story_points=Some(n),
                Err(e)=>eprintln!("Flow points update failed: {e}"),
                _=>{}
            }
        }
    }
    pub async fn parent_scope(&self, b: i64, id: i64) -> sqlx::Result<(i64, i64)> {
        sqlx::query_as(
            "SELECT project_id,workspace_id FROM flow_tasks WHERE business_id=? AND id=?",
        )
        .bind(b)
        .bind(id)
        .fetch_one(&self.0)
        .await
    }
    /// Locks the project new tasks go into, unless it is in the recycle bin.
    pub(super) async fn lock_open_project(
        tx: &mut sqlx::MySqlConnection,
        b: i64,
        p: i64,
    ) -> Result<(), Error> {
        let archived: bool = sqlx::query_scalar(
            "SELECT archived_at IS NOT NULL FROM flow_projects WHERE business_id=? AND id=? FOR UPDATE",
        )
        .bind(b)
        .bind(p)
        .fetch_optional(tx)
        .await?
        .ok_or(Error::Denied)?;
        if archived {
            return Err(Error::Conflict(
                "This project is in the recycle bin. Restore it to add tasks.",
            ));
        }
        Ok(())
    }
    /// The chosen column, or the project's first column for the status.
    pub(super) async fn pick_status(
        tx: &mut sqlx::MySqlConnection,
        b: i64,
        p: i64,
        section: Option<i64>,
        status: &str,
    ) -> sqlx::Result<Option<(i64, String)>> {
        sqlx::query_as::<_,(i64,String)>("SELECT id,legacy_status FROM flow_statuses WHERE project_id=? AND business_id=? AND
            IF(? IS NOT NULL,id=?,legacy_status=? OR bucket=CASE ? WHEN 'todo' THEN 'backlog' WHEN 'in_progress' THEN 'active' WHEN 'in_review' THEN 'active' ELSE ? END)
            ORDER BY (legacy_status=?) DESC,sort_order,id LIMIT 1")
            .bind(p).bind(b).bind(section).bind(section).bind(status).bind(status).bind(status).bind(status).fetch_optional(tx).await
    }
    pub async fn insert_task(
        &self,
        c: Caller,
        w: i64,
        f: &CreateTaskRequest,
        writes: Vec<(&Field, TaskFieldValueInput)>,
    ) -> Result<i64, Error> {
        let b = c.business;
        let p = f.project_id;
        let mut tx = self.0.begin().await?;
        Self::lock_open_project(&mut tx, b, p).await?;
        if !Self::valid_labels(&mut tx, b, &f.labels.iter().copied().collect()).await? {
            return Err(Error::Invalid("One or more labels were not found".into()));
        }
        let (parent, epic) = if let Some(id) = f.parent_task_id.filter(|v| *v != 0) {
            let row=sqlx::query("SELECT project_id,task_type,parent_task_id FROM flow_tasks WHERE business_id=? AND id=? FOR UPDATE").bind(b).bind(id).fetch_optional(&mut *tx).await?.ok_or(Error::Missing)?;
            let target = Node {
                id,
                project: row.try_get(0)?,
                epic: row.try_get::<&str, _>(1)? == "epic",
                parent: row.try_get(2)?,
            };
            Node {
                id: 0,
                project: p,
                epic: f.task_type == "epic",
                parent: None,
            }
            .place(&target, false)
            .map_err(|e| match e {
                statuses::Error::Invalid(v) => Error::Invalid(v.into()),
                _ => Error::Storage,
            })?
        } else {
            (None, None)
        };
        Self::grant_assignment(&mut tx, c, p, f.assignee_id).await?;
        let status = Self::pick_status(&mut tx, b, p, f.section_id, &f.status).await?;
        if f.section_id.is_some() && status.is_none() {
            return Err(Error::Invalid(
                "Column must belong to the selected project".into(),
            ));
        }
        let legacy = if f.section_id.is_some() {
            status.as_ref().map(|v| &v.1).unwrap_or(&f.status)
        } else {
            &f.status
        };
        let column = status.as_ref().map(|v| v.0);
        let due = task_date(&f.due_date).map_err(|_| Error::Invalid("Invalid due_date".into()))?;
        let start =
            task_date(&f.start_date).map_err(|_| Error::Invalid("Invalid start_date".into()))?;
        let id=sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,parent_task_id,title,description,priority,assignee_id,reporter_id,due_date,start_date,estimated_hours,labels,section_id,status_id,status,effort_minutes,completed_at,task_type,epic_id,epic_color)
          VALUES(?,?,?,?,?,?,NULLIF(?,''),?,?,?,?,?,?,?,?,?,?,?,IF(?='done',NOW(),NULL),?,?,NULLIF(?,''))")
          .bind(p).bind(w).bind(c.user).bind(b).bind(parent).bind(&f.title).bind(&f.description).bind(&f.priority).bind(f.assignee_id).bind(c.user).bind(due).bind(start).bind(f.estimated_hours.map(|v|format!("{v:.2}"))).bind(Json(&f.labels)).bind(column).bind(column).bind(legacy).bind(f.effort_minutes.filter(|v|*v>0)).bind(legacy).bind(&f.task_type).bind(epic).bind(&f.epic_color).execute(&mut *tx).await?.last_insert_id() as i64;
        Self::persist_values(&mut tx, b, p, &[id], writes).await?;
        tx.commit().await?;
        if let Err(e)=sqlx::query("INSERT INTO flow_task_activity(task_id,user_id,action,old_value,new_value) VALUES(?,?,'created_task','',?)").bind(id).bind(c.user).bind(&f.title).execute(&self.0).await{eprintln!("Flow task creation history failed: {e}")}
        Ok(id)
    }
}
