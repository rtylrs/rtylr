//! The Work side of a follow-up, for changes that start in CRM.
use super::{ids_in, tasks_changed, tasks_deleted, BUCKET};
use sqlx::MySqlConnection;

/// Locks those of `tasks` that exist in this business. A link to any other task counts as no link.
pub async fn lock_tasks(
    c: &mut MySqlConnection,
    business: i64,
    tasks: &[i64],
) -> sqlx::Result<Vec<i64>> {
    if tasks.is_empty() {
        return Ok(vec![]);
    }
    let sql = "SELECT id FROM flow_tasks FORCE INDEX (PRIMARY) WHERE business_id=";
    ids_in(sql, business, tasks, ") ORDER BY id FOR UPDATE")
        .build_query_scalar()
        .fetch_all(c)
        .await
}

/// The linked tasks that are in one status, locked. Their bucket changes with it.
pub async fn tasks_in_status(
    c: &mut MySqlConnection,
    business: i64,
    status: i64,
) -> sqlx::Result<Vec<i64>> {
    let linked = sqlx::query_scalar::<_, i64>(
        "SELECT t.id FROM crm_tasks c JOIN flow_tasks t ON t.id=c.flow_task_id AND t.business_id=c.business_id
        WHERE c.business_id=? AND t.status_id=?",
    )
    .bind(business)
    .bind(status)
    .fetch_all(&mut *c)
    .await?;
    lock_tasks(c, business, &linked).await
}

/// Saves what CRM can edit on a linked task that is already locked.
pub async fn edit_task(
    c: &mut MySqlConnection,
    business: i64,
    actor: i64,
    task: i64,
    (title, due, assignee): (&str, &str, Option<i64>),
) -> sqlx::Result<()> {
    // CRM shows at most 255 characters, so an unchanged title must not shorten a longer one.
    sqlx::query("UPDATE flow_tasks SET title=IF(LEFT(title,255)=BINARY ?,title,?),due_date=?,assignee_id=? WHERE business_id=? AND id=?")
        .bind(title)
        .bind(title)
        .bind(due)
        .bind(assignee)
        .bind(business)
        .bind(task)
        .execute(&mut *c)
        .await?;
    tasks_changed(c, business, actor, &[task]).await
}

/// Locks the status a finished task goes to, or the one where new and reopened tasks start.
pub(super) async fn lock_status(
    c: &mut MySqlConnection,
    business: i64,
    project: i64,
    done: bool,
) -> sqlx::Result<(Option<i64>, String)> {
    let (buckets, fallback) = if done {
        ("'done'", "done")
    } else {
        ("'backlog','active'", "todo")
    };
    let first = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM flow_statuses WHERE business_id=? AND project_id=? AND bucket IN ({buckets})
        ORDER BY is_default DESC,sort_order,id LIMIT 1"
    )))
    .bind(business)
    .bind(project)
    .fetch_optional(&mut *c)
    .await?;
    // Only this one is locked, and it may have been removed or have changed bucket since.
    let status = sqlx::query_as::<_, (i64, String)>(sqlx::AssertSqlSafe(format!(
        "SELECT id,legacy_status FROM flow_statuses WHERE id=? AND business_id=? AND project_id=?
        AND bucket IN ({buckets}) FOR SHARE"
    )))
    .bind(first)
    .bind(business)
    .bind(project)
    .fetch_optional(&mut *c)
    .await?;
    Ok(match status {
        Some((id, status)) => (Some(id), status),
        None => (None, fallback.into()),
    })
}

/// Adds the Work task of a new follow-up to the project from [`project`](super::project). Call it
/// before anything locks the lead or deal.
pub async fn create_task(
    c: &mut MySqlConnection,
    business: i64,
    actor: i64,
    project: i64,
    (title, due, assignee): (&str, &str, Option<i64>),
) -> sqlx::Result<i64> {
    let (column, status) = lock_status(c, business, project, false).await?;
    let id = sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,assignee_id,reporter_id,due_date,labels,section_id,status_id,status) VALUES(?,0,?,?,?,?,?,?,JSON_ARRAY(),?,?,?)")
        .bind(project)
        .bind(actor)
        .bind(business)
        .bind(title)
        .bind(assignee)
        .bind(actor)
        .bind(due)
        .bind(column)
        .bind(column)
        .bind(status)
        .execute(c)
        .await?
        .last_insert_id();
    Ok(id as i64)
}

/// Gives a Work task to somebody, before its CRM task exists.
pub async fn assign(
    c: &mut MySqlConnection,
    business: i64,
    task: i64,
    assignee: i64,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE flow_tasks SET assignee_id=? WHERE business_id=? AND id=?")
        .bind(assignee)
        .bind(business)
        .bind(task)
        .execute(c)
        .await
        .map(|_| ())
}

/// Finishes or reopens a linked task that is already locked, unless it already is. Returns whether
/// it was done before.
pub async fn set_done(
    c: &mut MySqlConnection,
    business: i64,
    actor: i64,
    task: i64,
    done: bool,
) -> sqlx::Result<bool> {
    let (project, bucket) = sqlx::query_as::<_, (i64, String)>(sqlx::AssertSqlSafe(format!(
        "SELECT t.project_id,{BUCKET} FROM flow_tasks t LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id
        WHERE t.business_id=? AND t.id=?"
    )))
    .bind(business)
    .bind(task)
    .fetch_one(&mut *c)
    .await?;
    let closed = matches!(bucket.as_str(), "done" | "cancelled");
    if if done { bucket != "done" } else { closed } {
        let (id, status) = lock_status(c, business, project, done).await?;
        sqlx::query("UPDATE flow_tasks SET status_id=?,section_id=?,status=?,completed_at=IF(?,COALESCE(completed_at,CURRENT_TIMESTAMP),NULL) WHERE business_id=? AND id=?")
            .bind(id).bind(id).bind(status).bind(done).bind(business).bind(task).execute(&mut *c).await?;
    }
    tasks_changed(c, business, actor, &[task]).await?;
    Ok(bucket == "done")
}

/// Deletes one Work task, its CRM task and the rows that only describe it. Returns how many tasks
/// lost their epic, or nothing when there is no such task.
pub async fn delete_task(
    c: &mut MySqlConnection,
    business: i64,
    task: i64,
) -> sqlx::Result<Option<u64>> {
    if sqlx::query("DELETE FROM flow_tasks WHERE id=? AND business_id=?")
        .bind(task)
        .bind(business)
        .execute(&mut *c)
        .await?
        .rows_affected()
        == 0
    {
        return Ok(None);
    }
    for sql in ["DELETE FROM flow_task_field_values WHERE task_id=? AND business_id=?",
        "DELETE ct FROM flow_cycle_tasks ct JOIN flow_cycles cy ON cy.id=ct.cycle_id WHERE ct.task_id=? AND cy.business_id=?",
        "DELETE FROM flow_cycle_carryovers WHERE task_id=? AND business_id=?",
        "DELETE FROM flow_task_client_keys WHERE task_id=? AND business_id=?"] {
        sqlx::query(sql).bind(task).bind(business).execute(&mut *c).await?;
    }
    let detached =
        sqlx::query("UPDATE flow_tasks SET epic_id=NULL WHERE epic_id=? AND business_id=?")
            .bind(task)
            .bind(business)
            .execute(&mut *c)
            .await?
            .rows_affected();
    tasks_deleted(c, business, &[task]).await?;
    Ok(Some(detached))
}

/// Deletes locked Work tasks whose CRM tasks are gone. One that holds anything people added, such
/// as time, comments, files, links, field values, notes or subtasks, stays as an ordinary task.
pub async fn release(c: &mut MySqlConnection, business: i64, tasks: &[i64]) -> sqlx::Result<()> {
    if tasks.is_empty() {
        return Ok(());
    }
    let sql = "SELECT id FROM flow_tasks t WHERE NOT EXISTS(SELECT 1 FROM flow_time_logs WHERE task_id=t.id)
        AND NOT EXISTS(SELECT 1 FROM hr_time_entries WHERE task_id=t.id AND business_id=t.business_id)
        AND NOT EXISTS(SELECT 1 FROM flow_task_comments WHERE task_id=t.id)
        AND NOT EXISTS(SELECT 1 FROM flow_task_attachments WHERE task_id=t.id)
        AND NOT EXISTS(SELECT 1 FROM flow_task_links WHERE task_id=t.id AND business_id=t.business_id)
        AND NOT EXISTS(SELECT 1 FROM flow_task_field_values WHERE task_id=t.id AND business_id=t.business_id)
        AND NOT EXISTS(SELECT 1 FROM flow_tasks sub WHERE sub.parent_task_id=t.id)
        AND COALESCE(t.description,'')='' AND COALESCE(t.decision_note,'')=''
        AND t.business_id=";
    let empty = ids_in(sql, business, tasks, ") ORDER BY id")
        .build_query_scalar::<i64>()
        .fetch_all(&mut *c)
        .await?;
    for task in empty {
        delete_task(c, business, task).await?;
    }
    Ok(())
}
