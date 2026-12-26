use super::{validate_assignee, SalesError};
use crate::domain::work::{add_notes, next, Change};
use onion_follow_ups::refresh;
use onion_platform::database::begin_read_committed;
use sqlx::{Executor, MySql, MySqlConnection, MySqlPool, QueryBuilder, Row};
use voxie_contracts::contracts::crm::sales::v1::types::{
    Activity, LogActivityRequest, LogActivityResponse, SalesTask, SalesTaskFields,
};

/// The Work tasks linked to some tasks (`id`), or to the tasks of leads (`lead_id`) or deals (`deal_id`).
pub(super) async fn linked(
    c: impl Executor<'_, Database = MySql>,
    b: i64,
    key: &str,
    ids: &[i64],
    lock: bool,
) -> sqlx::Result<Vec<i64>> {
    let mut q = QueryBuilder::new("SELECT flow_task_id FROM crm_tasks WHERE business_id=");
    q.push_bind(b).push(format!(" AND {key} IN ("));
    let mut args = q.separated(",");
    for id in ids {
        args.push_bind(*id);
    }
    q.push(")").push(if lock { " FOR UPDATE" } else { "" });
    let tasks: Vec<Option<i64>> = q.build_query_scalar().fetch_all(c).await?;
    Ok(tasks.into_iter().flatten().collect())
}
/// How often deleting a lead or deal starts over when one of its tasks gets a Work task meanwhile.
/// The Work task has to be locked first, so it cannot be added to a delete that is under way.
pub(super) const DELETE_TRIES: usize = 3;
type Links = (Option<i64>, Option<i64>, Option<i64>);
/// Locks a task for a change and returns its lead, deal and Work task. A linked task is locked
/// through its Work task alone, because the change starts there.
async fn lock(c: &mut MySqlConnection, b: i64, id: i64) -> Result<Links, SalesError> {
    let sql = "SELECT lead_id,deal_id,flow_task_id FROM crm_tasks WHERE business_id=? AND id=?";
    let locked = format!("{sql} FOR UPDATE");
    let (mut lead, mut deal, mut task) = row(c, sql, b, id).await?;
    let mut work = onion_follow_ups::lock_tasks(c, b, task.as_slice()).await?;
    if work.is_empty() {
        let found = task;
        onion_follow_ups::lock_records(c, b, lead, deal).await?;
        (lead, deal, task) = row(c, &locked, b, id).await?;
        if task != found {
            work = onion_follow_ups::lock_tasks(c, b, task.as_slice()).await?;
        }
    } else {
        // Its lead may have been deleted before the Work task was locked.
        row(c, sql, b, id).await?;
    }
    Ok((lead, deal, work.pop()))
}
async fn row(c: &mut MySqlConnection, sql: &str, b: i64, id: i64) -> Result<Links, SalesError> {
    sqlx::query_as::<_, Links>(sqlx::AssertSqlSafe(sql))
        .bind(b)
        .bind(id)
        .fetch_optional(c)
        .await?
        .ok_or(SalesError::MissingTask)
}
/// Adds the Work task of a new follow-up. Call it before anything locks the lead or deal: whether
/// they exist is checked afterwards, and undoes this when they do not.
async fn work_task(
    c: &mut MySqlConnection,
    b: i64,
    actor: i64,
    project: i64,
    t: &SalesTaskFields,
) -> sqlx::Result<i64> {
    let fields = (t.title.as_str(), t.due_date.as_str(), t.assigned_to);
    onion_follow_ups::create_task(c, b, actor, project, fields).await
}
/// Adds a follow-up to its lead and deal, linked to its Work task.
async fn insert(
    c: &mut MySqlConnection,
    b: i64,
    actor: i64,
    t: &SalesTaskFields,
    work: i64,
) -> Result<i64, SalesError> {
    for (table, id, err) in [
        ("crm_leads", t.lead_id, SalesError::Missing),
        ("crm_deals", t.deal_id, SalesError::MissingDeal),
    ] {
        if let Some(id) = id {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT id FROM {table} WHERE business_id=? AND id=? FOR UPDATE"
            )))
            .bind(b)
            .bind(id)
            .fetch_optional(&mut *c)
            .await?
            .ok_or(err)?;
        }
    }
    let result=sqlx::query("INSERT INTO crm_tasks(business_id,owner_id,lead_id,deal_id,title,type,due_date,assigned_to,created_by,flow_task_id) VALUES(?,?,?,?,?,?,?,?,?,?)")
        .bind(b).bind(actor).bind(t.lead_id).bind(t.deal_id).bind(&t.title).bind(&t.r#type).bind(&t.due_date).bind(t.assigned_to).bind(actor).bind(work).execute(&mut *c).await?;
    refresh(c, b, t.lead_id, t.deal_id).await?;
    result
        .last_insert_id()
        .try_into()
        .map_err(|_| SalesError::Storage)
}
const TASK:&str="SELECT t.*,DATE_FORMAT(t.due_date,'%Y-%m-%d') due,CAST(UNIX_TIMESTAMP(t.completed_at) AS SIGNED) completed,CAST(UNIX_TIMESTAMP(t.created_at) AS SIGNED) created";
async fn read(c: &mut MySqlConnection, b: i64, id: i64) -> Result<SalesTask, SalesError> {
    let r = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{TASK} FROM crm_tasks t WHERE business_id=? AND id=?"
    )))
    .bind(b)
    .bind(id)
    .fetch_optional(c)
    .await?
    .ok_or(SalesError::MissingTask)?;
    record(&r)
}
fn record(r: &sqlx::mysql::MySqlRow) -> Result<SalesTask, SalesError> {
    Ok(SalesTask {
        id: r.try_get("id")?,
        lead_id: r.try_get("lead_id")?,
        deal_id: r.try_get("deal_id")?,
        title: r.try_get("title")?,
        r#type: r.try_get("type")?,
        due_date: r.try_get("due")?,
        assigned_to: r.try_get("assigned_to")?,
        completed_at: r.try_get("completed")?,
        created_at: r.try_get("created")?,
        ..Default::default()
    })
}
use voxie_contracts::contracts::crm::sales::v1::types::{
    ListSalesTasksRequest, ListSalesTasksResponse,
};
pub async fn list(
    pool: &MySqlPool,
    b: i64,
    f: ListSalesTasksRequest,
) -> Result<ListSalesTasksResponse, SalesError> {
    use crate::domain::{
        timeline::Cursor,
        work::{date, today},
    };
    let cursor = Cursor::decode(&f.cursor, &f.scope)?;
    let mut q = sqlx::QueryBuilder::<sqlx::MySql>::new(TASK);
    q.push(",TRIM(CONCAT_WS(' ',l.first_name,l.last_name)) lead_name,COALESCE(l.company_name,'') company_name,COALESCE(l.phone,'') phone,COALESCE(d.title,'') deal_title FROM crm_tasks t LEFT JOIN crm_leads l ON l.business_id=t.business_id AND l.id=t.lead_id LEFT JOIN crm_deals d ON d.business_id=t.business_id AND d.id=t.deal_id WHERE t.business_id=").push_bind(b);
    for (column, v) in [
        ("COALESCE(t.assigned_to,0)", f.assigned_to),
        ("t.lead_id", f.lead_id),
        ("t.deal_id", f.deal_id),
    ] {
        if let Some(v) = v {
            q.push(" AND ").push(column).push("=").push_bind(v);
        }
    }
    let completed = f.scope == "completed";
    if completed {
        q.push(" AND t.completed_at IS NOT NULL");
        if let Some(c) = cursor {
            q.push(" AND (t.completed_at,t.id)<(")
                .push_bind(c.at()?)
                .push(",")
                .push_bind(c.id)
                .push(")");
        }
        q.push(" ORDER BY t.completed_at DESC,t.id DESC");
    } else {
        q.push(" AND t.completed_at IS NULL");
        let op = match f.due.as_str() {
            "overdue" => Some("<"),
            "due" => Some("<="),
            "today" => Some("="),
            "upcoming" => Some(">"),
            _ => None,
        };
        if let Some(op) = op {
            q.push(" AND t.due_date")
                .push(op)
                .push_bind(today(&f.today));
        }
        if f.due == "scheduled" {
            q.push(" AND t.due_date>='1000-01-01'");
        }
        if let Some(c) = cursor {
            q.push(" AND (t.due_date,t.id)>(")
                .push_bind(date(&c.v).ok_or_else(|| SalesError::Invalid("Invalid cursor".into()))?)
                .push(",")
                .push_bind(c.id)
                .push(")");
        }
        q.push(" ORDER BY t.due_date,t.id");
    }
    let rows = q
        .push(" LIMIT ")
        .push_bind(f.limit + 1)
        .build()
        .fetch_all(pool)
        .await?;
    let mut page = ListSalesTasksResponse::default();
    for r in rows {
        if page.tasks.len() == f.limit as usize {
            let last = page.tasks.last().ok_or(SalesError::Storage)?;
            let value = if completed {
                chrono::DateTime::from_timestamp(last.completed_at.ok_or(SalesError::Storage)?, 0)
                    .ok_or(SalesError::Storage)?
                    .format("%Y-%m-%dT%H:%M:%SZ")
                    .to_string()
            } else {
                last.due_date.clone()
            };
            page.next_cursor = Cursor::encode(&f.scope, value, last.id);
            break;
        }
        page.tasks.push(SalesTask {
            lead_name: r.try_get("lead_name")?,
            company_name: r.try_get("company_name")?,
            phone: r.try_get("phone")?,
            deal_title: r.try_get("deal_title")?,
            ..record(&r)?
        });
    }
    Ok(page)
}
pub async fn task(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    change: Change,
) -> Result<Option<SalesTask>, SalesError> {
    let project = match &change {
        Change::Create(_) => Some(onion_follow_ups::project(pool, b).await?),
        _ => None,
    };
    let mut tx = begin_read_committed(pool).await?;
    if let Change::Create(t) | Change::Edit(_, t) = &change {
        validate_assignee(&mut tx, b, t.assigned_to).await?;
    }
    let result = match change {
        Change::Create(t) => {
            let project = project.ok_or(SalesError::Storage)?;
            let work = work_task(&mut tx, b, actor, project, &t).await?;
            Some(insert(&mut tx, b, actor, &t, work).await?)
        }
        Change::Edit(id, _) | Change::Complete(id, _) | Change::Delete(id) => {
            let (lead, deal, work) = lock(&mut tx, b, id).await?;
            match (&change, work) {
                (Change::Edit(_, t), Some(work)) => {
                    let fields = (t.title.as_str(), t.due_date.as_str(), t.assigned_to);
                    onion_follow_ups::edit_task(&mut tx, b, actor, work, fields).await?;
                    sqlx::query("UPDATE crm_tasks SET type=? WHERE business_id=? AND id=?")
                        .bind(&t.r#type)
                        .bind(b)
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                }
                (Change::Complete(_, done), Some(work)) => {
                    onion_follow_ups::set_done(&mut tx, b, actor, work, *done).await?;
                }
                (Change::Delete(_), Some(work)) => {
                    onion_follow_ups::tasks_deleted(&mut tx, b, &[work]).await?;
                    onion_follow_ups::release(&mut tx, b, &[work]).await?;
                }
                (_, _) => {
                    let query=match &change{
                        Change::Edit(_,t)=>sqlx::query("UPDATE crm_tasks SET title=?,type=?,due_date=?,assigned_to=? WHERE business_id=? AND id=?").bind(&t.title).bind(&t.r#type).bind(&t.due_date).bind(t.assigned_to),
                        Change::Complete(_,done)=>sqlx::query("UPDATE crm_tasks SET completed_at=IF(?,CURRENT_TIMESTAMP,NULL) WHERE business_id=? AND id=?").bind(*done),
                        Change::Delete(_)=>sqlx::query("DELETE FROM crm_tasks WHERE business_id=? AND id=?"),
                        Change::Create(_)=>unreachable!()
                    };
                    query.bind(b).bind(id).execute(&mut *tx).await?;
                    refresh(&mut tx, b, lead, deal).await?;
                }
            }
            (!matches!(change, Change::Delete(_))).then_some(id)
        }
    };
    let task = match result {
        Some(id) => Some(read(&mut tx, b, id).await?),
        None => None,
    };
    tx.commit().await?;
    Ok(task)
}
/// The call logged for a task.
async fn task_call(
    c: &mut MySqlConnection,
    b: i64,
    task: i64,
) -> Result<Option<Activity>, SalesError> {
    let row = sqlx::query("SELECT id,lead_id,deal_id,type,outcome,COALESCE(notes,'') notes,duration_seconds,created_by,CAST(UNIX_TIMESTAMP(occurred_at) AS SIGNED) occurred
        FROM crm_touchpoints WHERE business_id=? AND task_id=? FOR UPDATE")
        .bind(b)
        .bind(task)
        .fetch_optional(c)
        .await?;
    row.map(|r| {
        Ok(Activity {
            id: r.try_get("id")?,
            lead_id: r.try_get("lead_id")?,
            deal_id: r.try_get("deal_id")?,
            r#type: r.try_get("type")?,
            outcome: r.try_get("outcome")?,
            notes: r.try_get("notes")?,
            duration_seconds: r.try_get("duration_seconds")?,
            created_by: r.try_get("created_by")?,
            occurred_at: r.try_get("occurred")?,
            ..Default::default()
        })
    })
    .transpose()
}
/// Finishes a call task, unless it already is, and saves how the call went. Finishing a linked task
/// logs its call, so this fills in that one. It returns the call and who the lead or deal is with.
async fn finish_call(
    c: &mut MySqlConnection,
    b: i64,
    actor: i64,
    task: i64,
    a: &LogActivityRequest,
    time: chrono::NaiveDateTime,
) -> Result<(Activity, Option<i64>), SalesError> {
    let (lead, deal, work) = lock(c, b, task).await?;
    // The call of a linked task that was done has been counted, even if it was deleted since.
    let counted = if let Some(work) = work {
        onion_follow_ups::set_done(c, b, actor, work, true).await?
    } else {
        sqlx::query("UPDATE crm_tasks SET completed_at=COALESCE(completed_at,CURRENT_TIMESTAMP) WHERE business_id=? AND id=?")
            .bind(b)
            .bind(task)
            .execute(&mut *c)
            .await?;
        refresh(c, b, lead, deal).await?;
        false
    };
    let row = sqlx::query("SELECT t.type,t.lead_id,t.deal_id,l.status,l.assigned_to lead_rep,d.assigned_to deal_rep,COALESCE(d.customer_id,l.customer_id) customer_id
        FROM crm_tasks t LEFT JOIN crm_leads l ON l.id=t.lead_id AND l.business_id=t.business_id
        LEFT JOIN crm_deals d ON d.id=t.deal_id AND d.business_id=t.business_id WHERE t.business_id=? AND t.id=?")
        .bind(b)
        .bind(task)
        .fetch_one(&mut *c)
        .await?;
    let (lead, deal): (Option<i64>, Option<i64>) =
        (row.try_get("lead_id")?, row.try_get("deal_id")?);
    if row.try_get::<&str, _>("type")? != "call" {
        return Err(SalesError::Invalid("this task is not a call".into()));
    }
    if (a.lead_id.is_some() && a.lead_id != lead) || (a.deal_id.is_some() && a.deal_id != deal) {
        return Err(SalesError::MissingTask);
    }
    let call = task_call(c, b, task).await?;
    let logged = call.is_some();
    if let Some(call) = call {
        sqlx::query("UPDATE crm_touchpoints SET outcome=?,notes=COALESCE(?,notes),duration_seconds=COALESCE(?,duration_seconds) WHERE business_id=? AND task_id=?")
            .bind(&a.outcome).bind(add_notes(&call.notes, &a.notes)?).bind(a.duration_seconds).bind(b).bind(task).execute(&mut *c).await?;
    } else {
        let customer: Option<i64> = row.try_get("customer_id")?;
        sqlx::query("INSERT INTO crm_touchpoints(owner_id,business_id,lead_id,deal_id,customer_id,type,outcome,notes,duration_seconds,created_by,occurred_at,task_id) VALUES(?,?,?,?,?,'call',?,NULLIF(?,''),?,?,?,?)")
            .bind(actor).bind(b).bind(lead).bind(deal).bind(customer).bind(&a.outcome).bind(&a.notes).bind(a.duration_seconds).bind(actor).bind(time).bind(task).execute(&mut *c).await?;
    }
    let active = (!logged).then_some(time);
    if let Some(status) = row.try_get::<Option<&str>, _>("status")? {
        sqlx::query("UPDATE crm_leads SET status=?,attempt_count=attempt_count+?,last_activity_at=COALESCE(GREATEST(COALESCE(last_activity_at,?),?),last_activity_at) WHERE business_id=? AND id=?")
            .bind(next(status, a)).bind(i32::from(!logged && !counted)).bind(active).bind(active).bind(b).bind(lead).execute(&mut *c).await?;
    }
    sqlx::query("UPDATE crm_deals SET last_activity_at=COALESCE(GREATEST(COALESCE(last_activity_at,?),?),last_activity_at) WHERE business_id=? AND id=?")
        .bind(active).bind(active).bind(b).bind(deal).execute(&mut *c).await?;
    let call = task_call(c, b, task).await?.ok_or(SalesError::Storage)?;
    let rep = if a.lead_id.is_some() {
        row.try_get("lead_rep")?
    } else {
        row.try_get("deal_rep")?
    };
    Ok((call, rep))
}
pub async fn log(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    mut a: LogActivityRequest,
    at: i64,
) -> Result<LogActivityResponse, SalesError> {
    let next_task = match a.follow_up.take() {
        Some(t) => Some((onion_follow_ups::project(pool, b).await?, t)),
        None => None,
    };
    let mut tx = begin_read_committed(pool).await?;
    validate_assignee(
        &mut tx,
        b,
        next_task.as_ref().and_then(|(_, t)| t.assigned_to),
    )
    .await?;
    let time = chrono::DateTime::from_timestamp(at, 0)
        .ok_or(SalesError::Storage)?
        .naive_utc();
    let next_task = match next_task {
        Some((project, t)) => Some((work_task(&mut tx, b, actor, project, &t).await?, t)),
        None => None,
    };
    let (activity, assigned) = match a.task_id {
        Some(task) => finish_call(&mut tx, b, actor, task, &a, time).await?,
        None => insert_activity(&mut tx, b, actor, a, time).await?,
    };
    let follow_up = if let Some((work, mut t)) = next_task {
        // Who has the lead or deal is only certain now that it is locked.
        if let (None, Some(rep)) = (t.assigned_to, assigned.filter(|rep| *rep > 0)) {
            onion_follow_ups::assign(&mut tx, b, work, rep).await?;
            t.assigned_to = Some(rep);
        }
        let task_id = insert(&mut tx, b, actor, &t, work).await?;
        Some(Box::new(read(&mut tx, b, task_id).await?))
    } else {
        None
    };
    tx.commit().await?;
    Ok(LogActivityResponse {
        activity: Some(Box::new(activity)),
        follow_up,
    })
}
/// Logs a touch on a lead or deal. It returns the touch and who the lead or deal is with.
async fn insert_activity(
    c: &mut MySqlConnection,
    b: i64,
    actor: i64,
    a: LogActivityRequest,
    time: chrono::NaiveDateTime,
) -> Result<(Activity, Option<i64>), SalesError> {
    let (table, id, missing) = if let Some(id) = a.lead_id {
        ("crm_leads", id, SalesError::Missing)
    } else {
        (
            "crm_deals",
            a.deal_id.ok_or(SalesError::MissingDeal)?,
            SalesError::MissingDeal,
        )
    };
    let row=sqlx::query(sqlx::AssertSqlSafe(format!("SELECT status,customer_id,assigned_to FROM {table} WHERE business_id=? AND id=? FOR UPDATE"))).bind(b).bind(id).fetch_optional(&mut *c).await?.ok_or(missing)?;
    let customer: Option<i64> = row.try_get("customer_id")?;
    let assigned: Option<i64> = row.try_get("assigned_to")?;
    if a.lead_id.is_some() {
        let status: String = row.try_get("status")?;
        sqlx::query("UPDATE crm_leads SET status=?,attempt_count=attempt_count+?,last_activity_at=GREATEST(COALESCE(last_activity_at,?),?) WHERE business_id=? AND id=?")
            .bind(next(&status,&a)).bind(i32::from(a.r#type=="call")).bind(time).bind(time).bind(b).bind(id).execute(&mut *c).await?;
    } else {
        sqlx::query("UPDATE crm_deals SET last_activity_at=GREATEST(COALESCE(last_activity_at,?),?) WHERE business_id=? AND id=?").bind(time).bind(time).bind(b).bind(id).execute(&mut *c).await?;
    }
    let result=sqlx::query("INSERT INTO crm_touchpoints(owner_id,business_id,lead_id,deal_id,customer_id,type,outcome,notes,duration_seconds,created_by,occurred_at) VALUES(?,?,?,?,?,?,?,NULLIF(?,''),?,?,?)")
        .bind(actor).bind(b).bind(a.lead_id).bind(a.deal_id).bind(customer).bind(&a.r#type).bind(&a.outcome).bind(&a.notes).bind(a.duration_seconds).bind(actor).bind(time).execute(&mut *c).await?;
    let id = result
        .last_insert_id()
        .try_into()
        .map_err(|_| SalesError::Storage)?;
    let activity = Activity {
        id,
        lead_id: a.lead_id,
        deal_id: a.deal_id,
        r#type: a.r#type,
        outcome: a.outcome,
        notes: a.notes,
        duration_seconds: a.duration_seconds,
        created_by: actor,
        occurred_at: time.and_utc().timestamp(),
        ..Default::default()
    };
    Ok((activity, assigned))
}
