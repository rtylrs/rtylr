use super::Store;
use crate::domain::{
    relations::{Edge, GROUPS},
    statuses::Error,
    Caller,
};
use sqlx::Row;
use voxie_contracts::contracts::flow::task::v2::types::RelatedTask;
impl Store {
    pub async fn add_edge(&self, c: Caller, e: &Edge, dependency: bool) -> Result<i64, Error> {
        let mut tx = self.0.begin().await?;
        let ends = sqlx::query(
            "SELECT id FROM flow_tasks WHERE business_id=? AND id IN (?,?) ORDER BY id FOR UPDATE",
        )
        .bind(c.business)
        .bind(e.task)
        .bind(e.other)
        .fetch_all(&mut *tx)
        .await?;
        if ends.len() != 2 {
            return Err(Error::Denied);
        }
        if e.kind=="blocks"{
            let mut seen=std::collections::HashSet::from([e.other]);
            let mut frontier=vec![e.other];
            while !frontier.is_empty(){
                let next=sqlx::query_scalar::<_,i64>("SELECT d.depends_on_task_id FROM flow_task_dependencies d JOIN JSON_TABLE(?,'$[*]' COLUMNS(tid BIGINT PATH '$')) j ON j.tid=d.task_id WHERE d.business_id=? AND d.link_type='blocks'")
                    .bind(sqlx::types::Json(&frontier)).bind(c.business).fetch_all(&mut *tx).await?;
                if next.contains(&e.task){return Err(Error::Conflict("This would make the tasks block each other"))}
                frontier=next.into_iter().filter(|id|seen.insert(*id)).collect();
            }
        }else if sqlx::query("SELECT 1 FROM flow_task_dependencies WHERE business_id=? AND link_type=? AND ((task_id=? AND depends_on_task_id=?) OR (task_id=? AND depends_on_task_id=?)) LIMIT 1")
            .bind(c.business).bind(&e.kind).bind(e.task).bind(e.other).bind(e.other).bind(e.task).fetch_optional(&mut *tx).await?.is_some(){return Err(Error::Duplicate)}
        let insert = if dependency {
            "INSERT IGNORE INTO flow_task_dependencies(task_id,depends_on_task_id,link_type,business_id) VALUES(?,?,?,?)"
        } else {
            "INSERT INTO flow_task_dependencies(task_id,depends_on_task_id,link_type,business_id) VALUES(?,?,?,?)"
        };
        let id = sqlx::query(insert)
            .bind(e.task)
            .bind(e.other)
            .bind(&e.kind)
            .bind(c.business)
            .execute(&mut *tx)
            .await?
            .last_insert_id();
        tx.commit().await?;
        Ok(id as i64)
    }
    pub async fn remove_dependency(&self, b: i64, id: i64, other: i64) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM flow_task_dependencies WHERE business_id=? AND task_id=? AND depends_on_task_id=? AND link_type='blocks'").bind(b).bind(id).bind(other).execute(&self.0).await?;
        Ok(())
    }
    pub async fn remove_edge(&self, b: i64, id: i64, relation: i64) -> Result<Edge, Error> {
        let mut tx = self.0.begin().await?;
        let (task,other,kind)=sqlx::query_as("SELECT task_id,depends_on_task_id,link_type FROM flow_task_dependencies WHERE business_id=? AND id=? AND (task_id=? OR depends_on_task_id=?) FOR UPDATE")
            .bind(b).bind(relation).bind(id).bind(id).fetch_optional(&mut *tx).await?.ok_or(Error::Missing)?;
        sqlx::query("DELETE FROM flow_task_dependencies WHERE business_id=? AND id=?")
            .bind(b)
            .bind(relation)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Edge { task, other, kind })
    }
    pub async fn relation_activity(&self, c: Caller, e: &Edge, added: bool) {
        for (id, other) in [(e.task, e.other), (e.other, e.task)] {
            let Some(slot) = e.group(id) else { continue };
            let label = format!("{} T-{other}", GROUPS[slot].2);
            let (action, old, new) = if added {
                ("relation_added", None, Some(label))
            } else {
                ("relation_removed", Some(label), None)
            };
            if let Err(e)=sqlx::query("INSERT INTO flow_task_activity(task_id,user_id,action,old_value,new_value) SELECT id,?,?,?,? FROM flow_tasks WHERE id=? AND business_id=?").bind(c.user).bind(action).bind(old).bind(new).bind(id).bind(c.business).execute(&self.0).await{eprintln!("Flow relation history failed: {e}")}
        }
    }
    pub async fn relations(&self, b: i64, id: i64) -> sqlx::Result<Vec<(Edge, RelatedTask)>> {
        sqlx::query("SELECT d.id,d.task_id,d.depends_on_task_id,d.link_type,o.id,o.project_id,o.title,COALESCE(o.status,'todo'),o.assignee_id,
            COALESCE(p.name,''),COALESCE(s.name,''),COALESCE(s.color,''),COALESCE(s.bucket,CASE o.status WHEN 'done' THEN 'done' WHEN 'cancelled' THEN 'cancelled' WHEN 'in_progress' THEN 'active' WHEN 'in_review' THEN 'active' ELSE 'backlog' END)
            FROM flow_task_dependencies d JOIN flow_tasks o ON o.id=IF(d.task_id=?,d.depends_on_task_id,d.task_id) AND o.business_id=d.business_id
            LEFT JOIN flow_projects p ON p.id=o.project_id AND p.business_id=d.business_id LEFT JOIN flow_statuses s ON s.id=o.status_id AND s.business_id=d.business_id
            WHERE d.business_id=? AND (d.task_id=? OR d.depends_on_task_id=?) ORDER BY d.id")
            .bind(id).bind(b).bind(id).bind(id).try_map(|r:sqlx::mysql::MySqlRow|{
                let task_id=r.try_get(4)?;
                Ok((Edge{task:r.try_get(1)?,other:r.try_get(2)?,kind:r.try_get(3)?},RelatedTask{relation_id:r.try_get(0)?,task_id,identifier:format!("T-{task_id}"),project_id:r.try_get(5)?,title:r.try_get(6)?,status:r.try_get(7)?,assignee_id:r.try_get(8)?,project_name:r.try_get(9)?,status_name:r.try_get(10)?,status_color:r.try_get(11)?,status_bucket:r.try_get(12)?,..Default::default()}))
            }).fetch_all(&self.0).await
    }
}
