use super::Store;
use crate::domain::{
    fields::{Error, Field},
    hierarchy::task_date,
    Caller,
};
use sqlx::{types::Json, MySqlConnection, QueryBuilder};
use std::collections::{HashMap, HashSet};
use voxie_contracts::contracts::flow::task::v2::types::{CreateTaskRequest, TaskFieldValueInput};

/// A task to import and the titles of its subtasks.
pub struct ImportRow {
    pub task: CreateTaskRequest,
    pub subtasks: Vec<String>,
}
/// What an import stored. `stopped` means a row failed and the rest were skipped.
#[derive(Default)]
pub struct Imported {
    pub parents: Vec<(i64, i64)>,
    pub subtasks: Vec<(i64, String)>,
    pub stopped: bool,
}
type Status = (i64, String);

impl Store {
    /// Creates the tasks in order, in one transaction. A row that fails ends
    /// the import, and the tasks before it are kept.
    pub async fn import_tasks(
        &self,
        c: Caller,
        p: i64,
        rows: &[ImportRow],
        writes: Vec<(&Field, TaskFieldValueInput)>,
    ) -> Result<Imported, Error> {
        let b = c.business;
        let mut tx = self.0.begin().await?;
        Self::lock_open_project(&mut tx, b, p).await?;
        let plain = Self::pick_status(&mut tx, b, p, None, "todo").await?;
        let mut statuses = HashMap::new();
        let mut members = HashSet::new();
        let mut done = Imported::default();
        for row in rows {
            if let Err(e) = import_row(
                &mut tx,
                c,
                row,
                &plain,
                &mut statuses,
                &mut members,
                &mut done,
            )
            .await
            {
                // A deadlock undoes the whole transaction, not only this row.
                if e.as_database_error()
                    .is_some_and(|e| e.code().as_deref() == Some("40001"))
                {
                    return Err(e.into());
                }
                eprintln!("Flow import stopped: {e}");
                done.stopped = true;
                break;
            }
        }
        let parents: Vec<i64> = done.parents.iter().map(|(id, _)| *id).collect();
        if rows.iter().any(|r| !r.subtasks.is_empty()) && !parents.is_empty() {
            done.subtasks = sqlx::query_as("SELECT t.id,t.title FROM JSON_TABLE(?,'$[*]' COLUMNS(id BIGINT PATH '$')) j JOIN flow_tasks t ON t.parent_task_id=j.id WHERE t.business_id=? ORDER BY t.id")
                .bind(Json(&parents)).bind(b).fetch_all(&mut *tx).await?;
        }
        let mut ids = parents;
        ids.extend(done.subtasks.iter().map(|(id, _)| *id));
        ids.sort_unstable();
        Self::persist_values(&mut tx, b, p, &ids, writes).await?;
        tx.commit().await?;
        if ids.is_empty() {
            return Ok(done);
        }
        if let Err(e) = sqlx::query("INSERT INTO flow_task_activity(task_id,user_id,action,old_value,new_value) SELECT t.id,?,'created_task','',t.title FROM JSON_TABLE(?,'$[*]' COLUMNS(id BIGINT PATH '$')) j JOIN flow_tasks t ON t.id=j.id ORDER BY t.id")
            .bind(c.user).bind(Json(&ids)).execute(&self.0).await {
            eprintln!("Flow task creation history failed: {e}")
        }
        Ok(done)
    }
}

async fn import_row(
    tx: &mut MySqlConnection,
    c: Caller,
    row: &ImportRow,
    plain: &Option<Status>,
    statuses: &mut HashMap<i64, Option<Status>>,
    members: &mut HashSet<i64>,
    done: &mut Imported,
) -> sqlx::Result<()> {
    let f = &row.task;
    let (b, p) = (c.business, f.project_id);
    if let Some(user) = f.assignee_id.filter(|user| members.insert(*user)) {
        Store::grant_assignment(&mut *tx, c, p, Some(user)).await?;
    }
    let status = match f.section_id {
        None => plain.clone(),
        Some(section) => {
            let found = match statuses.get(&section) {
                Some(found) => found.clone(),
                None => {
                    let found =
                        Store::pick_status(&mut *tx, b, p, Some(section), &f.status).await?;
                    statuses.insert(section, found.clone());
                    found
                }
            };
            // The column was deleted after the import was checked.
            Some(found.ok_or(sqlx::Error::RowNotFound)?)
        }
    };
    let parent = NewTask {
        parent: None,
        title: &f.title,
        details: Some(f),
        status: status.as_ref(),
    };
    let id = insert(&mut *tx, c, p, &[parent]).await?;
    done.parents.push((id, f.assignee_id.unwrap_or_default()));
    let subtasks: Vec<_> = row
        .subtasks
        .iter()
        .map(|title| NewTask {
            parent: Some(id),
            title,
            details: None,
            status: plain.as_ref(),
        })
        .collect();
    if subtasks.is_empty() || insert(&mut *tx, c, p, &subtasks).await.is_ok() {
        return Ok(());
    }
    // One of them was refused. Keep those before it.
    for subtask in subtasks {
        insert(&mut *tx, c, p, &[subtask]).await?;
    }
    Ok(())
}

struct NewTask<'a> {
    parent: Option<i64>,
    title: &'a str,
    details: Option<&'a CreateTaskRequest>,
    status: Option<&'a Status>,
}

/// Returns the ID of the first task.
async fn insert(
    tx: &mut MySqlConnection,
    c: Caller,
    p: i64,
    tasks: &[NewTask<'_>],
) -> sqlx::Result<i64> {
    let mut q = QueryBuilder::new("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,parent_task_id,title,description,priority,assignee_id,reporter_id,due_date,labels,section_id,status_id,status,effort_minutes,completed_at,task_type) ");
    q.push_values(tasks, |mut row, t| {
        let f = t.details;
        let column = t.status.map(|s| s.0);
        // A task placed in a column takes that column's status.
        let status = match (f.and_then(|f| f.section_id), t.status) {
            (Some(_), Some((_, status))) => status.as_str(),
            _ => "todo",
        };
        let text = |value: Option<&'_ String>| value.filter(|v| !v.is_empty()).cloned();
        row.push_bind(p)
            .push("0")
            .push_bind(c.user)
            .push_bind(c.business)
            .push_bind(t.parent)
            .push_bind(t.title)
            .push_bind(text(f.map(|f| &f.description)))
            .push_bind(text(f.map(|f| &f.priority)).unwrap_or_else(|| "none".into()))
            .push_bind(f.and_then(|f| f.assignee_id))
            .push_bind(c.user)
            .push_bind(f.and_then(|f| task_date(&f.due_date).ok().flatten()))
            .push("JSON_ARRAY()")
            .push_bind(column)
            .push_bind(column)
            .push_bind(status.to_owned())
            .push_bind(f.and_then(|f| f.effort_minutes).filter(|n| *n > 0))
            .push(if status == "done" { "NOW()" } else { "NULL" })
            .push("'task'");
    });
    Ok(q.build().execute(tx).await?.last_insert_id() as i64)
}
