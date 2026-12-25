use super::Store;
use crate::domain::{fields::Error, hierarchy::task_date, Caller};
use sqlx::{types::Json, Row};
use voxie_contracts::contracts::flow::task::v2::types::UpdateTaskBody;
const OPEN_FOLLOW_UP: Error = Error::Conflict(
    "This task is an open CRM follow-up, so it cannot be archived. Finish or cancel it first.",
);
impl Store {
    /// Whether archiving the task is refused, for a request that writes something else first.
    pub async fn check_archive(&self, b: i64, id: i64) -> Result<(), Error> {
        let mut db = self.0.acquire().await?;
        let archived = sqlx::query_scalar::<_, bool>(
            "SELECT COALESCE(archived,FALSE) FROM flow_tasks WHERE id=? AND business_id=?",
        )
        .bind(id)
        .bind(b)
        .fetch_optional(&mut *db)
        .await?;
        if archived == Some(false) && onion_follow_ups::open(&mut db, b, id).await? {
            return Err(OPEN_FOLLOW_UP);
        }
        Ok(())
    }
    pub async fn edit_task(
        &self,
        c: Caller,
        id: i64,
        p: i64,
        f: &UpdateTaskBody,
        labels: bool,
    ) -> Result<(), Error> {
        let b = c.business;
        let mut tx = self.0.begin().await?;
        let row=sqlx::query("SELECT t.task_type,t.parent_task_id,t.epic_id,t.labels,COALESCE(t.archived,FALSE),p.archived_at IS NOT NULL
          FROM flow_tasks t LEFT JOIN flow_projects p ON p.id=t.project_id AND p.business_id=t.business_id
          WHERE t.id=? AND t.business_id=? AND t.project_id=? FOR UPDATE").bind(id).bind(b).bind(p).fetch_optional(&mut *tx).await?.ok_or(Error::Denied)?;
        if f.archived == Some(false) && row.try_get::<bool, _>(4)? && row.try_get::<bool, _>(5)? {
            return Err(Error::Conflict(
                "This project is in the recycle bin. Restore it first.",
            ));
        }
        if f.archived == Some(true)
            && !row.try_get::<bool, _>(4)?
            && onion_follow_ups::open(&mut tx, b, id).await?
        {
            return Err(OPEN_FOLLOW_UP);
        }
        let old = row.try_get::<&str, _>(0)?;
        let kind = if f.task_type.is_empty() {
            old
        } else {
            &f.task_type
        };
        if old != kind {
            crate::domain::task_type(kind).map_err(|v| Error::Invalid(v.into()))?;
            if kind == "epic" {
                if row.try_get::<Option<i64>, _>(1)?.is_some()
                    || row.try_get::<Option<i64>, _>(2)?.is_some()
                {
                    return Err(Error::Invalid("an epic cannot have a parent".into()));
                }
                if sqlx::query(
                    "SELECT id FROM flow_tasks WHERE parent_task_id=? AND business_id=? LIMIT 1",
                )
                .bind(id)
                .bind(b)
                .fetch_optional(&mut *tx)
                .await?
                .is_some()
                {
                    return Err(Error::Invalid(
                        "a task that has subtasks cannot become an epic".into(),
                    ));
                }
            } else if old == "epic"
                && sqlx::query(
                    "SELECT id FROM flow_tasks WHERE epic_id=? AND business_id=? LIMIT 1",
                )
                .bind(id)
                .bind(b)
                .fetch_optional(&mut *tx)
                .await?
                .is_some()
            {
                return Err(Error::Invalid(
                    "an epic that has tasks cannot change type".into(),
                ));
            }
        }
        let color = f.epic_color.as_deref().map(str::trim);
        if color.is_some_and(|v| v.len() > 20) {
            return Err(Error::Invalid(
                "epic_color must be at most 20 characters".into(),
            ));
        }
        if kind != "epic" && color.is_some_and(|v| !v.is_empty()) {
            return Err(Error::Invalid(
                "epic_color can only be set on an epic".into(),
            ));
        }
        if labels {
            let previous = row
                .try_get::<Option<Json<Vec<i64>>>, _>(3)?
                .map(|v| v.0)
                .unwrap_or_default();
            let added = f
                .labels
                .iter()
                .copied()
                .filter(|v| !previous.contains(v))
                .collect();
            if !Self::valid_labels(&mut tx, b, &added).await? {
                return Err(Error::Invalid("One or more labels were not found".into()));
            }
        }
        Self::grant_assignment(&mut tx, c, p, f.assignee_id).await?;
        let due = task_date(f.due_date.as_deref().unwrap_or_default())
            .map_err(|_| Error::Invalid("Invalid due_date".into()))?;
        let start = task_date(f.start_date.as_deref().unwrap_or_default())
            .map_err(|_| Error::Invalid("Invalid start_date".into()))?;
        if f.due_date.is_some() && due.is_none() && onion_follow_ups::linked(&mut tx, b, id).await?
        {
            return Err(Error::Invalid(
                "This task is a CRM follow-up, so it needs a due date.".into(),
            ));
        }
        sqlx::query("UPDATE flow_tasks SET title=COALESCE(NULLIF(?,''),title),description=COALESCE(?,description),priority=COALESCE(NULLIF(?,''),priority),
            assignee_id=IF(?,NULLIF(?,0),assignee_id),due_date=IF(?,?,due_date),start_date=IF(?,?,start_date),labels=IF(?,?,labels),archived=COALESCE(?,archived),
            effort_minutes=IF(?,NULLIF(?,0),effort_minutes),estimated_hours=IF(?,?,estimated_hours),waiting_on=IF(?,NULLIF(?,''),waiting_on),decision_note=IF(?,NULLIF(?,''),decision_note),
            task_type=?,epic_color=IF(?,NULLIF(?,''),epic_color) WHERE business_id=? AND id=?")
            .bind(&f.title).bind(&f.description).bind(&f.priority).bind(f.assignee_id.is_some()).bind(f.assignee_id)
            .bind(f.due_date.is_some()).bind(due).bind(f.start_date.is_some()).bind(start).bind(labels).bind(Json(&f.labels)).bind(f.archived)
            .bind(f.effort_minutes.is_some()).bind(f.effort_minutes).bind(f.estimated_hours.is_some()).bind(f.estimated_hours.filter(|v|*v!=0.).map(|v|format!("{v:.2}")))
            .bind(f.waiting_on.is_some()).bind(&f.waiting_on).bind(f.decision_note.is_some()).bind(&f.decision_note)
            .bind(kind).bind(color.is_some()||(old!=kind&&kind!="epic")).bind(color).bind(b).bind(id).execute(&mut *tx).await?;
        if let Some(pin) = f.focus_pin {
            let sql = if pin {
                "INSERT IGNORE INTO flow_task_focus_pins(business_id,task_id,user_id) VALUES(?,?,?)"
            } else {
                "DELETE FROM flow_task_focus_pins WHERE business_id=? AND task_id=? AND user_id=?"
            };
            sqlx::query(sql)
                .bind(b)
                .bind(id)
                .bind(c.user)
                .execute(&mut *tx)
                .await?;
        }
        onion_follow_ups::tasks_changed(&mut tx, b, c.user, &[id]).await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn edit_memberships(
        &self,
        b: i64,
        id: i64,
        p: i64,
        f: &UpdateTaskBody,
    ) -> sqlx::Result<()> {
        let mut tx = self.0.begin().await?;
        if let Some(mid) = f.milestone_id {
            sqlx::query("DELETE FROM flow_milestone_tasks WHERE task_id=?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            if mid != 0 {
                sqlx::query("INSERT INTO flow_milestone_tasks(milestone_id,task_id) SELECT id,? FROM flow_milestones WHERE id=? AND project_id=? AND business_id IN (0,?)").bind(id).bind(mid).bind(p).bind(b).execute(&mut *tx).await?;
            }
        }
        if let Some(points) = f.story_points {
            sqlx::query("UPDATE flow_tasks SET story_points=NULLIF(?,0) WHERE id=? AND business_id=? AND project_id=?").bind(points).bind(id).bind(b).bind(p).execute(&mut *tx).await?;
        }
        if let Some(cycle) = f.cycle_id {
            sqlx::query("DELETE ct FROM flow_cycle_tasks ct JOIN flow_cycles cy ON cy.id=ct.cycle_id WHERE ct.task_id=? AND cy.business_id=? AND COALESCE(cy.status,'upcoming')<>'completed'").bind(id).bind(b).execute(&mut *tx).await?;
            if cycle != 0 {
                Self::place_in_cycle(&mut tx, b, p, id, cycle).await?;
            }
        }
        tx.commit().await
    }
    pub async fn edit_history(&self, c: Caller, id: i64, action: &str, old: &str, new: &str) {
        if let Err(e)=sqlx::query("INSERT INTO flow_task_activity(task_id,user_id,action,old_value,new_value) SELECT id,?,?,?,? FROM flow_tasks WHERE id=? AND business_id=?").bind(c.user).bind(action).bind(old).bind(new).bind(id).bind(c.business).execute(&self.0).await{eprintln!("Flow edit history failed: {e}")}
    }
}
