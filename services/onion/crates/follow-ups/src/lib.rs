//! Keeps a CRM follow-up (`crm_tasks`) and the Work task it is linked to the same. Every function
//! runs inside the caller's transaction, so both sides change together or not at all.
//!
//! Rows are always locked in this order: Work task, the status it is in, lead, deal, CRM
//! task. Several rows of one table are locked by ascending id. Lock the Work task before calling
//! anything here. Two callers differ: deleting a deal locks the deal and its CRM tasks before the
//! lead, and changing or removing a status locks the statuses before the Work tasks. A new follow-up
//! locks the status it starts in, and then adds its Work task, before anything else. The backfill does
//! the same, and locks no lead or deal.
use sqlx::{mysql::MySqlRow, types::Json, MySqlConnection, QueryBuilder, Row};
pub mod backfill;
mod project;
pub mod statuses;
mod work;
pub use project::project;
pub use work::{
    assign, create_task, delete_task, edit_task, lock_tasks, release, set_done, tasks_in_status,
};

/// `flow_projects.system_key` of the project that holds a business's CRM follow-ups.
pub const PROJECT_KEY: &str = "crm_follow_ups";

/// A task's bucket, with `t` as `flow_tasks` and `s` as its `flow_statuses` row.
const BUCKET: &str = "COALESCE(s.bucket,t.status,'todo')";

#[derive(Default)]
struct Links {
    tasks: Vec<i64>,
    leads: Vec<i64>,
    deals: Vec<i64>,
}

fn ids_in(sql: &str, business: i64, ids: &[i64], end: &str) -> QueryBuilder<sqlx::MySql> {
    let mut q = QueryBuilder::new(sql);
    q.push_bind(business).push(" AND id IN (");
    let mut list = q.separated(",");
    for id in ids {
        list.push_bind(*id);
    }
    q.push(end);
    q
}

fn sorted(ids: impl Iterator<Item = Option<i64>>) -> Vec<i64> {
    let ids: std::collections::BTreeSet<_> = ids.flatten().collect();
    ids.into_iter().collect()
}

async fn lock_rows(
    c: &mut MySqlConnection,
    table: &str,
    business: i64,
    ids: &[i64],
) -> sqlx::Result<()> {
    if !ids.is_empty() {
        let sql = format!("SELECT id FROM {table} FORCE INDEX (PRIMARY) WHERE business_id=");
        ids_in(&sql, business, ids, ") ORDER BY id FOR UPDATE")
            .build()
            .fetch_all(c)
            .await?;
    }
    Ok(())
}

/// Keeps the statuses of locked Work tasks as they are. Moving a Work task locks every status of its
/// project, so a status always comes before a lead.
async fn lock_statuses(c: &mut MySqlConnection, business: i64, work: &[i64]) -> sqlx::Result<()> {
    let sql = "SELECT status_id FROM flow_tasks FORCE INDEX (PRIMARY) WHERE business_id=";
    let statuses: Vec<Option<i64>> = ids_in(sql, business, work, ") FOR UPDATE")
        .build_query_scalar()
        .fetch_all(&mut *c)
        .await?;
    let statuses = sorted(statuses.into_iter());
    if !statuses.is_empty() {
        let sql = "SELECT id FROM flow_statuses FORCE INDEX (PRIMARY) WHERE business_id=";
        ids_in(sql, business, &statuses, ") ORDER BY id FOR SHARE")
            .build()
            .fetch_all(c)
            .await?;
    }
    Ok(())
}

/// Locks the CRM tasks linked to these Work tasks, after the leads and deals they belong to.
async fn lock_links(c: &mut MySqlConnection, business: i64, work: &[i64]) -> sqlx::Result<Links> {
    // Without locks first: a locking read that finds nothing would block every new CRM task.
    let found = sqlx::query_as::<_, (i64, Option<i64>, Option<i64>)>(
        "SELECT c.id,c.lead_id,c.deal_id FROM JSON_TABLE(?,'$[*]' COLUMNS(tid BIGINT PATH '$')) j
        JOIN crm_tasks c ON c.flow_task_id=j.tid WHERE c.business_id=?",
    )
    .bind(Json(work))
    .bind(business)
    .fetch_all(&mut *c)
    .await?;
    if found.is_empty() {
        return Ok(Links::default());
    }
    lock_statuses(c, business, work).await?;
    lock_rows(c, "crm_leads", business, &sorted(found.iter().map(|r| r.1))).await?;
    lock_rows(c, "crm_deals", business, &sorted(found.iter().map(|r| r.2))).await?;
    let tasks = sorted(found.iter().map(|r| Some(r.0)));
    let sql = "SELECT id,lead_id,deal_id FROM crm_tasks FORCE INDEX (PRIMARY) WHERE business_id=";
    let locked = ids_in(sql, business, &tasks, ") ORDER BY id FOR UPDATE")
        .build_query_as::<(i64, Option<i64>, Option<i64>)>()
        .fetch_all(c)
        .await?;
    Ok(Links {
        tasks: locked.iter().map(|r| r.0).collect(),
        leads: sorted(locked.iter().map(|r| r.1)),
        deals: sorted(locked.iter().map(|r| r.2)),
    })
}

/// Whether a CRM task of this business is linked to the Work task.
pub async fn linked(c: &mut MySqlConnection, business: i64, task: i64) -> sqlx::Result<bool> {
    sqlx::query("SELECT id FROM crm_tasks WHERE flow_task_id=? AND business_id=?")
        .bind(task)
        .bind(business)
        .fetch_optional(c)
        .await
        .map(|row| row.is_some())
}

/// The ones of these Work tasks that are still to do. `tasks` must not be empty.
pub async fn open_tasks(
    c: impl sqlx::Executor<'_, Database = sqlx::MySql>,
    business: i64,
    tasks: &[i64],
) -> sqlx::Result<Vec<i64>> {
    let sql = format!(
        "SELECT id FROM (SELECT t.id,t.business_id,{BUCKET} bucket FROM flow_tasks t
        LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id) t
        WHERE bucket NOT IN ('done','cancelled') AND business_id="
    );
    let mut q = ids_in(&sql, business, tasks, ")");
    q.build_query_scalar().fetch_all(c).await
}

/// The Work task a CRM task of this business is linked to.
pub async fn work_of(
    c: impl sqlx::Executor<'_, Database = sqlx::MySql>,
    business: i64,
    id: i64,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar::<_, Option<i64>>(
        "SELECT flow_task_id FROM crm_tasks WHERE business_id=? AND id=?",
    )
    .bind(business)
    .bind(id)
    .fetch_optional(c)
    .await
    .map(Option::flatten)
}

/// Whether the CRM task linked to the Work task is still open.
pub async fn open(c: &mut MySqlConnection, business: i64, task: i64) -> sqlx::Result<bool> {
    sqlx::query(
        "SELECT id FROM crm_tasks WHERE flow_task_id=? AND business_id=? AND completed_at IS NULL",
    )
    .bind(task)
    .bind(business)
    .fetch_optional(c)
    .await
    .map(|row| row.is_some())
}

/// Whether the project holds the CRM follow-ups of this business and the user has one of them.
pub async fn assigned_in(
    c: &mut MySqlConnection,
    business: i64,
    project: i64,
    user: i64,
) -> sqlx::Result<bool> {
    sqlx::query(
        "SELECT t.id FROM flow_projects p JOIN flow_tasks t ON t.project_id=p.id AND t.business_id=p.business_id
        WHERE p.id=? AND p.business_id=? AND p.system_key=? AND t.assignee_id=? LIMIT 1",
    )
    .bind(project)
    .bind(business)
    .bind(PROJECT_KEY)
    .bind(user)
    .fetch_optional(c)
    .await
    .map(|row| row.is_some())
}

/// The CRM task of a Work task, and the deal or lead it is about.
pub struct Linked {
    pub work: i64,
    pub id: i64,
    pub kind: String,
    pub deal: Option<(i64, String)>,
    pub lead: Option<(i64, String)>,
}

/// The CRM tasks linked to these Work tasks. Names are for people who may see CRM customers.
pub async fn records(
    pool: &sqlx::MySqlPool,
    business: i64,
    work: &[i64],
) -> sqlx::Result<Vec<Linked>> {
    if work.is_empty() {
        return Ok(vec![]);
    }
    sqlx::query(
        "SELECT c.flow_task_id,c.id,c.type,d.id,d.title,l.id,
        COALESCE(NULLIF(l.company_name,''),TRIM(CONCAT_WS(' ',l.first_name,l.last_name)))
        FROM JSON_TABLE(?,'$[*]' COLUMNS(tid BIGINT PATH '$')) j JOIN crm_tasks c ON c.flow_task_id=j.tid
        LEFT JOIN crm_deals d ON d.id=c.deal_id AND d.business_id=c.business_id
        LEFT JOIN crm_leads l ON l.id=c.lead_id AND l.business_id=c.business_id WHERE c.business_id=?",
    )
    .bind(Json(work))
    .bind(business)
    .try_map(|r: MySqlRow| {
        let named = |id: usize| -> sqlx::Result<Option<(i64, String)>> {
            let name: Option<String> = r.try_get(id + 1)?;
            let id: Option<i64> = r.try_get(id)?;
            Ok(id.map(|id| (id, name.unwrap_or_default())))
        };
        Ok(Linked {
            work: r.try_get(0)?,
            id: r.try_get(1)?,
            kind: r.try_get(2)?,
            deal: named(3)?,
            lead: named(5)?,
        })
    })
    .fetch_all(pool)
    .await
}

/// Sets the next follow-up date of a lead and a deal from their open CRM tasks.
pub async fn refresh(
    c: &mut MySqlConnection,
    business: i64,
    lead: Option<i64>,
    deal: Option<i64>,
) -> sqlx::Result<()> {
    lock_records(c, business, lead, deal).await?;
    // Without the index hint MySQL may read, and so lock, every open task of the business.
    for (table, key, index, id) in [
        ("crm_leads", "lead_id", "idx_crm_tasks_lead", lead),
        ("crm_deals", "deal_id", "idx_crm_tasks_deal", deal),
    ] {
        if let Some(id) = id {
            sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {table} SET next_follow_up=(SELECT MIN(due_date) FROM crm_tasks FORCE INDEX ({index}) WHERE business_id=? AND {key}=? AND completed_at IS NULL) WHERE business_id=? AND id=?")))
                .bind(business).bind(id).bind(business).bind(id).execute(&mut *c).await?;
        }
    }
    Ok(())
}

/// Changes to one lead or deal take turns, so the last refresh sees every other task change.
pub async fn lock_records(
    c: &mut MySqlConnection,
    business: i64,
    lead: Option<i64>,
    deal: Option<i64>,
) -> sqlx::Result<()> {
    lock_rows(c, "crm_leads", business, &sorted([lead].into_iter())).await?;
    lock_rows(c, "crm_deals", business, &sorted([deal].into_iter())).await
}

impl Links {
    async fn refresh(&self, c: &mut MySqlConnection, business: i64) -> sqlx::Result<()> {
        for lead in &self.leads {
            refresh(c, business, Some(*lead), None).await?;
        }
        for deal in &self.deals {
            refresh(c, business, None, Some(*deal)).await?;
        }
        Ok(())
    }
}

/// Call after Work tasks changed: copies them to their CRM tasks, and logs a finished call once.
pub async fn tasks_changed(
    c: &mut MySqlConnection,
    business: i64,
    actor: i64,
    work: &[i64],
) -> sqlx::Result<()> {
    let links = lock_links(c, business, work).await?;
    if links.tasks.is_empty() {
        return Ok(());
    }
    for id in &links.tasks {
        copy(c, business, actor, *id).await?;
    }
    links.refresh(c, business).await
}

/// Copies one Work task to its locked CRM task. It reads each row by id, so that it locks no other.
async fn copy(c: &mut MySqlConnection, business: i64, actor: i64, id: i64) -> sqlx::Result<()> {
    // A call that was already done has the same completion time on both sides.
    let row = sqlx::query_as::<_, (String, String, Option<i64>, Option<String>, bool)>(sqlx::AssertSqlSafe(format!(
        "SELECT LEFT(t.title,255),CAST(COALESCE(t.due_date,c.due_date) AS CHAR),NULLIF(t.assignee_id,0),
        CAST(IF({BUCKET} IN ('done','cancelled'),COALESCE(t.completed_at,c.completed_at,CURRENT_TIMESTAMP),NULL) AS CHAR),
        COALESCE(c.type='call' AND {BUCKET}='done' AND (c.completed_at IS NULL OR c.completed_at<>t.completed_at),FALSE)
        FROM crm_tasks c JOIN flow_tasks t ON t.id=c.flow_task_id AND t.business_id=c.business_id
        LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id
        WHERE c.id=? AND c.business_id=? FOR UPDATE OF c,t FOR SHARE OF s"
    )))
    .bind(id)
    .bind(business)
    .fetch_optional(&mut *c)
    .await?;
    let Some((title, due, assignee, completed, called)) = row else {
        return Ok(());
    };
    // My tasks hides archived tasks, so an open follow-up is never one.
    if completed.is_none() {
        sqlx::query(
            "UPDATE flow_tasks t JOIN crm_tasks c ON c.flow_task_id=t.id AND c.business_id=t.business_id
            SET t.archived=FALSE WHERE c.id=? AND c.business_id=? AND t.archived",
        )
        .bind(id)
        .bind(business)
        .execute(&mut *c)
        .await?;
    }
    sqlx::query("UPDATE crm_tasks SET title=?,due_date=?,assigned_to=?,completed_at=? WHERE id=? AND business_id=?")
        .bind(title)
        .bind(due)
        .bind(assignee)
        .bind(completed)
        .bind(id)
        .bind(business)
        .execute(&mut *c)
        .await?;
    if called {
        log_call(c, business, actor, id).await?;
    }
    Ok(())
}

/// Logs a finished call with no outcome, because ticking a task says nothing about how it went.
async fn log_call(c: &mut MySqlConnection, business: i64, actor: i64, id: i64) -> sqlx::Result<()> {
    let logged = sqlx::query(
        "INSERT IGNORE INTO crm_touchpoints(owner_id,business_id,lead_id,deal_id,customer_id,type,outcome,created_by,task_id)
        SELECT ?,c.business_id,c.lead_id,c.deal_id,COALESCE(d.customer_id,l.customer_id),'call','',?,c.id FROM crm_tasks c
        LEFT JOIN crm_leads l ON l.id=c.lead_id AND l.business_id=c.business_id
        LEFT JOIN crm_deals d ON d.id=c.deal_id AND d.business_id=c.business_id
        WHERE c.business_id=? AND c.id=? AND (c.lead_id IS NOT NULL OR c.deal_id IS NOT NULL)",
    )
    .bind(actor)
    .bind(actor)
    .bind(business)
    .bind(id)
    .execute(&mut *c)
    .await?
    .rows_affected();
    if logged == 0 {
        return Ok(());
    }
    for sql in [
        "UPDATE crm_leads l JOIN crm_tasks c ON c.lead_id=l.id AND c.business_id=l.business_id
        SET l.status=IF(l.status='new','attempting',l.status),l.attempt_count=l.attempt_count+1,
        l.last_activity_at=GREATEST(COALESCE(l.last_activity_at,CURRENT_TIMESTAMP),CURRENT_TIMESTAMP) WHERE c.business_id=? AND c.id=?",
        "UPDATE crm_deals d JOIN crm_tasks c ON c.deal_id=d.id AND c.business_id=d.business_id
        SET d.last_activity_at=GREATEST(COALESCE(d.last_activity_at,CURRENT_TIMESTAMP),CURRENT_TIMESTAMP) WHERE c.business_id=? AND c.id=?",
    ] {
        sqlx::query(sql).bind(business).bind(id).execute(&mut *c).await?;
    }
    Ok(())
}

/// Deletes the CRM tasks of Work tasks that are deleted or about to be released. A call logged for
/// one stays.
pub async fn tasks_deleted(
    c: &mut MySqlConnection,
    business: i64,
    work: &[i64],
) -> sqlx::Result<()> {
    let links = lock_links(c, business, work).await?;
    if links.tasks.is_empty() {
        return Ok(());
    }
    let sql = "DELETE FROM crm_tasks WHERE business_id=";
    ids_in(sql, business, &links.tasks, ")")
        .build()
        .execute(&mut *c)
        .await?;
    links.refresh(c, business).await
}
