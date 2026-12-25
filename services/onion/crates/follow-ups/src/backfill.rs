//! Gives CRM tasks from before the link their Work task, one at a time. Nobody is told, no call is
//! logged, and only the link changes on the CRM side.
use super::{project, work::lock_status, BUCKET};
use onion_platform::database::READ_COMMITTED;
use sqlx::{
    mysql::MySqlDatabaseError, types::Json, Connection, MySqlConnection, MySqlPool, QueryBuilder,
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use tokio::{
    sync::Mutex,
    time::{sleep, Instant},
};

pub const JOB_NAME: &str = "crm.follow_ups.backfill";
/// Which businesses it is on for: empty for none, IDs like `10,1`, or `all`.
pub const BUSINESSES_ENV: &str = "CRM_FOLLOW_UP_BACKFILL_BUSINESSES";
pub const SCHEDULE_ENV: &str = "CRM_FOLLOW_UP_BACKFILL_SCHEDULE";
pub const DEFAULT_SCHEDULE: &str = "* * * * *";

/// The most tasks one run handles.
const ROWS: usize = 200;
const PAUSE: Duration = Duration::from_millis(25);
/// A run ends by itself before the worker would cut it off.
const RUN: Duration = Duration::from_secs(45);
/// How long it rests after it has seen every task. Then it tries those that failed again.
const REST: Duration = Duration::from_secs(3600);
const TRIES: usize = 3;
/// The most failed or different tasks one run describes. The rest are in the ID lists and counts.
const DETAILS: usize = 20;

/// Where the lines of the log go. They hold IDs and MySQL error numbers, never what people wrote.
pub type Log<'a> = &'a (dyn Fn(String) + Send + Sync);

enum Scope {
    All,
    These(BTreeSet<i64>),
}

impl Scope {
    /// Nothing when the setting is empty, an error when it cannot be read.
    fn parse(setting: &str) -> Result<Option<Self>, ()> {
        let setting = setting.trim();
        if setting.is_empty() {
            return Ok(None);
        }
        if setting.eq_ignore_ascii_case("all") {
            return Ok(Some(Self::All));
        }
        let ids = setting.split(',').map(|id| id.trim().parse::<i64>());
        let ids = ids.collect::<Result<BTreeSet<_>, _>>().map_err(|_| ())?;
        if ids.iter().any(|id| *id <= 0) {
            return Err(());
        }
        Ok(Some(Self::These(ids)))
    }
    /// Continues a condition on `crm_tasks`, named `c`.
    fn limit(&self, q: &mut QueryBuilder<'_, sqlx::MySql>) {
        if let Self::These(ids) = self {
            q.push(" AND c.business_id IN (");
            let mut list = q.separated(",");
            for id in ids {
                list.push_bind(*id);
            }
            q.push(")");
        }
    }
}

/// How far it is. After a restart it begins at the first task without a Work task again.
#[derive(Default)]
struct Pass {
    after: i64,
    failed: BTreeMap<i64, usize>,
    rest_until: Option<Instant>,
}

pub struct Backfill {
    scope: Option<Scope>,
    pass: Mutex<Pass>,
}

/// What one run did for one business.
#[derive(Default)]
struct Tally {
    linked: usize,
    skipped: Vec<i64>,
    failed: Vec<i64>,
}

enum Outcome {
    Linked,
    /// Deleted or linked by somebody else.
    Gone,
    /// Somebody changed it after it was read.
    Changed,
}

impl Backfill {
    pub fn new(setting: &str, log: Log<'_>) -> Self {
        let scope = Scope::parse(setting).unwrap_or_else(|()| {
            log(format!(
                "crm follow-ups backfill: off, because {BUSINESSES_ENV} is neither empty, `all` nor a list of IDs"
            ));
            None
        });
        Self {
            scope,
            pass: Mutex::default(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.scope.is_some()
    }

    /// Handles the next tasks, oldest first. After the last one it compares both sides and rests.
    pub async fn run(&self, pool: &MySqlPool, log: Log<'_>) -> sqlx::Result<()> {
        let Some(scope) = &self.scope else {
            return Ok(());
        };
        let mut pass = self.pass.lock().await;
        if pass.rest_until.is_some_and(|until| Instant::now() < until) {
            return Ok(());
        }
        let started = Instant::now();
        let mut c = pool.acquire().await?;
        // Its short lock timeout is not for others.
        c.close_on_drop();
        sqlx::query("SET SESSION innodb_lock_wait_timeout=5")
            .execute(&mut *c)
            .await?;
        let tasks = waiting(&mut c, scope, pass.after).await?;
        let mut businesses = BTreeMap::<i64, Vec<i64>>::new();
        for (id, business) in &tasks {
            businesses.entry(*business).or_default().push(*id);
        }
        // Written first: whichever of these is linked later was linked by this run, even when the
        // worker stops before it can tell.
        for (business, ids) in &businesses {
            log(format!(
                "crm follow-ups backfill: start business={business} ids={}",
                ranges(ids)
            ));
        }
        let mut projects = BTreeMap::<i64, Result<i64, String>>::new();
        let mut tallies = BTreeMap::<i64, Tally>::new();
        let mut details = 0;
        let mut finished = tasks.len() < ROWS;
        let mut broken = None;
        for (id, business) in tasks {
            if started.elapsed() > RUN {
                finished = false;
                break;
            }
            let project = match projects.entry(business) {
                std::collections::btree_map::Entry::Occupied(known) => known.into_mut(),
                std::collections::btree_map::Entry::Vacant(new) => {
                    new.insert(project(pool, business).await.map_err(|e| code(&e)))
                }
            };
            let result = match project {
                Ok(project) => link(&mut c, business, *project, id).await,
                Err(e) => Err((e.clone(), None)),
            };
            let tally = tallies.entry(business).or_default();
            match result {
                Ok(true) => tally.linked += 1,
                Ok(false) => tally.skipped.push(id),
                Err((error, lost)) => {
                    tally.failed.push(id);
                    *pass.failed.entry(business).or_default() += 1;
                    details += 1;
                    if details <= DETAILS {
                        log(format!("crm follow-ups backfill: failed crm_task={id} business={business} error={error}"));
                    }
                    broken = lost;
                }
            }
            // Also when it broke the connection, so that the next run does not begin with it again.
            pass.after = id;
            if broken.is_some() {
                break;
            }
            sleep(PAUSE).await;
        }
        for (business, t) in &tallies {
            log(format!(
                "crm follow-ups backfill: end business={business} linked={} skipped={} failed={} skipped_ids={} failed_ids={}",
                t.linked, t.skipped.len(), t.failed.len(), ranges(&t.skipped), ranges(&t.failed)
            ));
        }
        if let Some(e) = broken {
            return Err(e);
        }
        if finished {
            compare(&mut c, scope, &pass.failed, log).await?;
            *pass = Pass {
                rest_until: Some(Instant::now() + REST),
                ..Pass::default()
            };
        }
        Ok(())
    }
}

/// The next tasks without a Work task, with their business. A business that was deleted has none.
async fn waiting(
    c: &mut MySqlConnection,
    scope: &Scope,
    after: i64,
) -> sqlx::Result<Vec<(i64, i64)>> {
    let mut q = QueryBuilder::new(
        "SELECT c.id,c.business_id FROM crm_tasks c JOIN businesses b ON b.id=c.business_id
        WHERE c.flow_task_id IS NULL AND c.id>",
    );
    q.push_bind(after);
    scope.limit(&mut q);
    q.push(" ORDER BY c.id LIMIT ").push_bind(ROWS as i64);
    q.build_query_as().fetch_all(c).await
}

/// Links one task, or says that it was gone. The error is why it failed, for the log, and the second
/// part is there when the connection is lost.
async fn link(
    c: &mut MySqlConnection,
    business: i64,
    project: i64,
    id: i64,
) -> Result<bool, (String, Option<sqlx::Error>)> {
    let mut reason = String::new();
    for _ in 0..TRIES {
        reason = match link_once(c, business, project, id).await {
            Ok(Outcome::Linked) => return Ok(true),
            Ok(Outcome::Gone) => return Ok(false),
            Ok(Outcome::Changed) => "changed".into(),
            Err(e) if lost(&e) => return Err(("connection".into(), Some(e))),
            Err(e) => code(&e),
        };
        // Only a lock timeout, a deadlock or somebody's change may go away by itself.
        if !matches!(reason.as_str(), "1205" | "1213" | "changed") {
            break;
        }
    }
    Err((reason, None))
}

/// Adds the Work task before it locks the CRM task, like every other change does. Dropping the
/// transaction takes the Work task back.
async fn link_once(
    c: &mut MySqlConnection,
    business: i64,
    project: i64,
    id: i64,
) -> sqlx::Result<Outcome> {
    let mut tx = c.begin_with(READ_COMMITTED).await?;
    let done = sqlx::query_scalar::<_, bool>(
        "SELECT completed_at IS NOT NULL FROM crm_tasks WHERE id=? AND business_id=? AND flow_task_id IS NULL",
    )
    .bind(id)
    .bind(business)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(done) = done else {
        return Ok(Outcome::Gone);
    };
    let (column, status) = lock_status(&mut tx, business, project, done).await?;
    let added = sqlx::query(
        "INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,assignee_id,reporter_id,due_date,labels,section_id,status_id,status,completed_at,created_at,updated_at)
        SELECT ?,0,created_by,business_id,title,NULLIF(assigned_to,0),created_by,due_date,JSON_ARRAY(),?,?,?,completed_at,created_at,updated_at
        FROM crm_tasks WHERE id=? AND business_id=?",
    )
    .bind(project)
    .bind(column)
    .bind(column)
    .bind(status)
    .bind(id)
    .bind(business)
    .execute(&mut *tx)
    .await?;
    let work = added.last_insert_id();
    // A locking read, so that it sees what was saved while it waited.
    let now = sqlx::query_as::<_, (bool, bool)>(
        "SELECT c.flow_task_id IS NULL,(c.completed_at IS NOT NULL)=? AND BINARY c.title=BINARY t.title AND c.due_date=t.due_date
            AND NULLIF(c.assigned_to,0)<=>t.assignee_id AND c.completed_at<=>t.completed_at
            AND c.created_at=t.created_at AND c.updated_at=t.updated_at AND c.created_by=t.reporter_id
        FROM crm_tasks c JOIN flow_tasks t ON t.id=? WHERE c.id=? AND c.business_id=? FOR UPDATE OF c",
    )
    .bind(done)
    .bind(work)
    .bind(id)
    .bind(business)
    .fetch_optional(&mut *tx)
    .await?;
    match now {
        None | Some((false, _)) => return Ok(Outcome::Gone),
        Some((true, false)) => return Ok(Outcome::Changed),
        Some((true, true)) => {}
    }
    sqlx::query(
        "UPDATE crm_tasks SET flow_task_id=?,updated_at=updated_at WHERE id=? AND business_id=?",
    )
    .bind(work)
    .bind(id)
    .bind(business)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Outcome::Linked)
}

/// Logs how many tasks have a Work task, and which pairs are not the same. Work may hold a longer
/// title, no due date, and no assignee where CRM has 0.
async fn compare(
    c: &mut MySqlConnection,
    scope: &Scope,
    failed: &BTreeMap<i64, usize>,
    log: Log<'_>,
) -> sqlx::Result<()> {
    // Every read below begins with this list of pairs.
    let pairs = |start: &str| {
        let mut q = QueryBuilder::new(format!(
            "{start} FROM (SELECT c.id,c.business_id,c.flow_task_id IS NOT NULL linked,
            CASE WHEN c.flow_task_id IS NULL THEN '' WHEN t.id IS NULL THEN 'work_task' ELSE CONCAT_WS(',',
                IF(BINARY LEFT(t.title,255)<>BINARY c.title,'title',NULL),
                IF(t.due_date<>c.due_date,'due_date',NULL),
                IF(NOT(NULLIF(t.assignee_id,0)<=>NULLIF(c.assigned_to,0)),'assignee',NULL),
                IF(({BUCKET} IN ('done','cancelled'))<>(c.completed_at IS NOT NULL),'done',NULL),
                IF({BUCKET} IN ('done','cancelled') AND t.completed_at<>c.completed_at,'completed_at',NULL)) END different
            FROM crm_tasks c JOIN businesses b ON b.id=c.business_id
            LEFT JOIN flow_tasks t ON t.id=c.flow_task_id AND t.business_id=c.business_id
            LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id WHERE TRUE"
        ));
        scope.limit(&mut q);
        q.push(") p ");
        q
    };
    let counts = pairs(
        "SELECT business_id,COUNT(*),CAST(SUM(linked) AS SIGNED),CAST(SUM(different<>'') AS SIGNED)",
    )
    .push("GROUP BY business_id ORDER BY business_id")
    .build_query_as::<(i64, i64, i64, i64)>()
    .fetch_all(&mut *c)
    .await?;
    let mut all = (0, 0, 0, 0);
    for (business, total, linked, different) in &counts {
        let failed = failed.get(business).copied().unwrap_or_default();
        all = (
            all.0 + total,
            all.1 + linked,
            all.2 + failed,
            all.3 + different,
        );
        log(format!(
            "crm follow-ups backfill: pass done business={business} total={total} linked={linked} unlinked={} failed={failed} mismatched={different}",
            total - linked
        ));
    }
    let (total, linked, failed, different) = all;
    log(format!(
        "crm follow-ups backfill: pass done businesses={} total={total} linked={linked} unlinked={} failed={failed} mismatched={different}",
        counts.len(),
        total - linked
    ));
    if different > 0 {
        let some = pairs("SELECT id,business_id,different")
            .push("WHERE different<>'' ORDER BY id LIMIT ")
            .push_bind(DETAILS as i64)
            .build_query_as::<(i64, i64, String)>()
            .fetch_all(&mut *c)
            .await?;
        for (id, business, fields) in some {
            log(format!(
                "crm follow-ups backfill: mismatch crm_task={id} business={business} fields={fields}"
            ));
        }
    }
    for (business, tasks) in strangers(c, scope).await? {
        log(format!(
            "crm follow-ups backfill: business={business} does not exist, tasks={tasks}"
        ));
    }
    Ok(())
}

/// The businesses in this list, or with tasks, that do not exist, and how many tasks they have.
async fn strangers(c: &mut MySqlConnection, scope: &Scope) -> sqlx::Result<BTreeMap<i64, i64>> {
    let mut found = BTreeMap::new();
    if let Scope::These(ids) = scope {
        let missing = sqlx::query_scalar::<_, i64>(
            "SELECT j.id FROM JSON_TABLE(?,'$[*]' COLUMNS(id BIGINT PATH '$')) j LEFT JOIN businesses b ON b.id=j.id WHERE b.id IS NULL",
        )
        .bind(Json(ids))
        .fetch_all(&mut *c)
        .await?;
        found.extend(missing.into_iter().map(|id| (id, 0)));
    }
    let mut q = QueryBuilder::new(
        "SELECT c.business_id,COUNT(*) FROM crm_tasks c LEFT JOIN businesses b ON b.id=c.business_id WHERE b.id IS NULL",
    );
    scope.limit(&mut q);
    let tasks = q
        .push(" GROUP BY c.business_id")
        .build_query_as::<(i64, i64)>()
        .fetch_all(c)
        .await?;
    found.extend(tasks);
    Ok(found)
}

/// Whether the connection is gone. Any other error is about one task or business, and the rest go on.
fn lost(e: &sqlx::Error) -> bool {
    use sqlx::Error::{Io, PoolClosed, PoolTimedOut, Protocol, Tls, WorkerCrashed};
    matches!(
        e,
        Io(_) | Tls(_) | Protocol(_) | PoolTimedOut | PoolClosed | WorkerCrashed
    )
}

/// MySQL's error number. Its messages can quote what people wrote.
fn code(e: &sqlx::Error) -> String {
    e.as_database_error()
        .and_then(|e| e.try_downcast_ref::<MySqlDatabaseError>())
        .map_or("other".into(), |e| e.number().to_string())
}

/// `4,7-9` for 4, 7, 8 and 9. The IDs are in order.
fn ranges(ids: &[i64]) -> String {
    let mut ranges = Vec::<(i64, i64)>::new();
    for id in ids {
        match ranges.last_mut() {
            Some((_, last)) if *last + 1 == *id => *last = *id,
            _ => ranges.push((*id, *id)),
        }
    }
    let text = |(first, last): &(i64, i64)| match first == last {
        true => first.to_string(),
        false => format!("{first}-{last}"),
    };
    ranges.iter().map(text).collect::<Vec<_>>().join(",")
}
