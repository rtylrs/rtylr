use super::Store;
use crate::domain::{
    cycles::{
        place_rank, plan_completion, resolve_window, status_change, Decision, DecisionKind, Error,
        Planned, RankedTask, StatusView, CYCLE_RANK_GAP,
    },
    Caller,
};
use chrono::{NaiveDate, Utc};
use onion_platform::database::begin_read_committed;
use sqlx::{MySql, MySqlConnection, QueryBuilder, Row};
use std::collections::{BTreeMap, HashMap};
use voxie_contracts::contracts::flow::cycle::v2::types as v2;

const TASK_BUCKET: &str = "COALESCE(fs.bucket, CASE COALESCE(t.status,'todo') WHEN 'backlog' THEN 'backlog' WHEN 'todo' THEN 'backlog' WHEN 'in_progress' THEN 'active' WHEN 'in_review' THEN 'active' WHEN 'done' THEN 'done' WHEN 'cancelled' THEN 'cancelled' END)";

struct CycleRow {
    id: i64,
    project_id: i64,
    name: String,
    status: String,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
}

async fn lock_cycle(tx: &mut MySqlConnection, business: i64, id: i64) -> Result<CycleRow, Error> {
    let project: Option<Option<i64>> =
        sqlx::query_scalar("SELECT project_id FROM flow_cycles WHERE id = ? AND business_id = ?")
            .bind(id)
            .bind(business)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(Some(project)) = project else {
        return Err(Error::NotFound);
    };
    let locked: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM flow_projects WHERE id = ? AND business_id = ? FOR UPDATE",
    )
    .bind(project)
    .bind(business)
    .fetch_optional(&mut *tx)
    .await?;
    if locked.is_none() {
        return Err(Error::ProjectNotFound);
    }
    read_cycle_for_update(tx, business, id).await
}

async fn read_cycle_for_update(
    tx: &mut MySqlConnection,
    business: i64,
    id: i64,
) -> Result<CycleRow, Error> {
    let row = sqlx::query_as::<_, (i64, i64, String, String, Option<NaiveDate>, Option<NaiveDate>)>(
        "SELECT id, COALESCE(project_id,0), name, COALESCE(status,'upcoming'), start_date, end_date FROM flow_cycles WHERE id = ? AND business_id = ? FOR UPDATE",
    )
    .bind(id)
    .bind(business)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    Ok(CycleRow {
        id: row.0,
        project_id: row.1,
        name: row.2,
        status: row.3,
        start_date: row.4,
        end_date: row.5,
    })
}

async fn lock_project(tx: &mut MySqlConnection, business: i64, project: i64) -> Result<(), Error> {
    let id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM flow_projects WHERE id = ? AND business_id = ? FOR UPDATE",
    )
    .bind(project)
    .bind(business)
    .fetch_optional(&mut *tx)
    .await?;
    if id.is_none() {
        return Err(Error::ProjectNotFound);
    }
    Ok(())
}

async fn sync_tasks_from_legacy(tx: &mut MySqlConnection, tasks: &[i64]) -> Result<(), Error> {
    let mut q = QueryBuilder::<MySql>::new(
        "UPDATE flow_tasks t
SET t.status_id = COALESCE(
      (SELECT s.id FROM flow_statuses s
        WHERE s.id = t.status_id AND s.project_id = t.project_id AND s.legacy_status = t.status),
      (SELECT s.id FROM flow_statuses s
        WHERE s.project_id = t.project_id AND s.legacy_status = t.status
        ORDER BY s.sort_order, s.id LIMIT 1),
      (SELECT s.id FROM flow_statuses s
        WHERE s.project_id = t.project_id
          AND s.bucket = CASE t.status WHEN 'todo' THEN 'backlog' WHEN 'backlog' THEN 'backlog'
                                       WHEN 'in_progress' THEN 'active' WHEN 'in_review' THEN 'active'
                                       ELSE t.status END
        ORDER BY s.sort_order, s.id LIMIT 1)
    ),
    t.section_id = t.status_id
WHERE t.id IN ",
    );
    push_ids(&mut q, tasks);
    q.build().execute(&mut *tx).await?;
    Ok(())
}

async fn write_renumber(
    tx: &mut MySqlConnection,
    project: i64,
    cycle: i64,
    moved: i64,
    renumber: Option<&BTreeMap<i64, i64>>,
) -> Result<(), Error> {
    let Some(renumber) = renumber else {
        return Ok(());
    };
    let items = renumber
        .iter()
        .filter(|(id, _)| **id != moved)
        .map(|(id, rank)| (*id, *rank))
        .collect::<Vec<_>>();
    for chunk in items.chunks(400) {
        let mut q = QueryBuilder::new(if cycle == 0 {
            "UPDATE flow_tasks SET backlog_rank = CASE id"
        } else {
            "UPDATE flow_cycle_tasks SET sort_rank = CASE task_id"
        });
        for (id, rank) in chunk {
            q.push(" WHEN ")
                .push_bind(*id)
                .push(" THEN ")
                .push_bind(*rank);
        }
        q.push(" END");
        if cycle == 0 {
            q.push(", updated_at = updated_at WHERE project_id = ")
                .push_bind(project)
                .push(" AND id IN (");
            let mut list = q.separated(",");
            for (id, _) in chunk {
                list.push_bind(*id);
            }
            q.push(")");
        } else {
            q.push(" WHERE cycle_id = ")
                .push_bind(cycle)
                .push(" AND task_id IN (");
            let mut list = q.separated(",");
            for (id, _) in chunk {
                list.push_bind(*id);
            }
            q.push(")");
        }
        q.build().execute(&mut *tx).await?;
    }
    Ok(())
}

async fn ranked_list(
    tx: &mut MySqlConnection,
    business: i64,
    project: i64,
    cycle: i64,
    moved: i64,
) -> Result<Vec<RankedTask>, Error> {
    let rows = if cycle == 0 {
        sqlx::query_as::<_, (i64, Option<i64>)>(
            "SELECT t.id, t.backlog_rank FROM flow_tasks t
 WHERE t.project_id = ? AND t.business_id = ? AND t.id <> ?
   AND NOT EXISTS (SELECT 1 FROM flow_cycle_tasks ct
       JOIN flow_cycles cy ON cy.id = ct.cycle_id
      WHERE ct.task_id = t.id AND (COALESCE(cy.status,'upcoming') <> 'completed'
        OR EXISTS (SELECT 1 FROM flow_statuses fsb WHERE fsb.id = t.status_id AND fsb.project_id = t.project_id AND fsb.bucket IN ('done','cancelled'))
        OR (NOT EXISTS (SELECT 1 FROM flow_statuses fsb WHERE fsb.id = t.status_id AND fsb.project_id = t.project_id) AND t.status IN ('done','cancelled'))))
 ORDER BY (t.backlog_rank IS NULL) ASC, t.backlog_rank ASC, t.created_at ASC, t.id ASC",
        )
        .bind(project)
        .bind(business)
        .bind(moved)
        .fetch_all(&mut *tx)
        .await?
    } else {
        sqlx::query_as::<_, (i64, Option<i64>)>(
            "SELECT ct.task_id, ct.sort_rank FROM flow_cycle_tasks ct
 WHERE ct.cycle_id = ? AND ct.task_id <> ?
 ORDER BY ct.sort_rank, ct.added_at, ct.task_id",
        )
        .bind(cycle)
        .bind(moved)
        .fetch_all(&mut *tx)
        .await?
    };
    Ok(rows
        .into_iter()
        .map(|(id, rank)| RankedTask {
            task_id: id,
            rank: rank.unwrap_or(0),
            ranked: rank.is_some(),
        })
        .collect())
}

async fn place_task(
    tx: &mut MySqlConnection,
    business: i64,
    project: i64,
    task: i64,
    cycle: i64,
    before: i64,
    after: i64,
) -> Result<i64, Error> {
    // The project is locked, so these stay the task's cycles. Deleting through a join could also
    // lock the tasks of other cycles.
    let others: Vec<i64> = sqlx::query_scalar(
        "SELECT ct.cycle_id FROM flow_cycle_tasks ct
  JOIN flow_cycles cy ON cy.id = ct.cycle_id
 WHERE ct.task_id = ? AND cy.business_id = ? AND ct.cycle_id <> ?
   AND COALESCE(cy.status,'upcoming') <> 'completed'",
    )
    .bind(task)
    .bind(business)
    .bind(cycle)
    .fetch_all(&mut *tx)
    .await?;
    for other in others {
        sqlx::query("DELETE FROM flow_cycle_tasks WHERE cycle_id = ? AND task_id = ?")
            .bind(other)
            .bind(task)
            .execute(&mut *tx)
            .await?;
    }
    let list = ranked_list(tx, business, project, cycle, task).await?;
    let placement = place_rank(&list, task, before, after, cycle == 0)?;
    write_renumber(tx, project, cycle, task, placement.renumber.as_ref()).await?;
    if cycle == 0 {
        sqlx::query(
            "UPDATE flow_tasks SET backlog_rank = ?, updated_at = updated_at WHERE id = ? AND business_id = ?",
        )
        .bind(placement.rank)
        .bind(task)
        .bind(business)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO flow_cycle_tasks (cycle_id, task_id, sort_rank) VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE sort_rank = VALUES(sort_rank)",
        )
        .bind(cycle)
        .bind(task)
        .bind(placement.rank)
        .execute(&mut *tx)
        .await?;
    }
    Ok(placement.rank)
}

async fn log_activity(
    tx: &mut MySqlConnection,
    task: i64,
    user: i64,
    action: &str,
    old: &str,
    new: &str,
) -> Result<(), Error> {
    sqlx::query("INSERT INTO flow_task_activity(task_id,user_id,action,old_value,new_value) VALUES(?,?,?,?,?)")
        .bind(task)
        .bind(user)
        .bind(action)
        .bind(if old.is_empty() { None } else { Some(old) })
        .bind(if new.is_empty() { None } else { Some(new) })
        .execute(&mut *tx)
        .await?;
    Ok(())
}

/// How many rows one statement of a batch carries.
const BATCH_ROWS: usize = 500;

/// Does what was decided for every unfinished task, in the order of the plan. Each step covers all
/// the tasks at once, because a cycle can have thousands and the project is locked meanwhile.
async fn settle_tasks(
    tx: &mut MySqlConnection,
    c: Caller,
    cycle: &CycleRow,
    plan: &[Planned],
    before: &HashMap<i64, (String, Option<i64>, String)>,
) -> Result<(), Error> {
    let of_kind = |kind| {
        plan.iter()
            .filter(move |item| item.kind == kind)
            .collect::<Vec<_>>()
    };
    let moved = of_kind(DecisionKind::Move);
    let targets = lock_targets(tx, c.business, cycle, &moved).await?;
    let cancelled: Vec<i64> = of_kind(DecisionKind::Cancel)
        .iter()
        .map(|item| item.task_id)
        .collect();
    let statuses = cancel_tasks(tx, c.business, &cancelled).await?;
    append_to_cycles(tx, c.business, &moved, &targets).await?;
    let backlog: Vec<i64> = of_kind(DecisionKind::Backlog)
        .iter()
        .map(|item| item.task_id)
        .collect();
    put_on_top_of_backlog(tx, c.business, cycle.project_id, &backlog).await?;

    for chunk in plan.chunks(BATCH_ROWS) {
        QueryBuilder::<MySql>::new(
            "INSERT INTO flow_cycle_carryovers(business_id, cycle_id, task_id, to_cycle_id, decision, created_by) ",
        )
        .push_values(chunk, |mut row, item| {
            let (to_cycle, decision) = match item.kind {
                DecisionKind::Move => (Some(item.to_cycle_id), "move"),
                DecisionKind::Cancel => (None, "cancel"),
                DecisionKind::Backlog => (None, "backlog"),
            };
            row.push_bind(c.business)
                .push_bind(cycle.id)
                .push_bind(item.task_id)
                .push_bind(to_cycle)
                .push_bind(decision)
                .push_bind(c.user);
        })
        .build()
        .execute(&mut *tx)
        .await?;
    }

    let mut activity = Vec::with_capacity(plan.len());
    for item in plan {
        let change = match item.kind {
            DecisionKind::Move => targets
                .get(&item.to_cycle_id)
                .map(|target| ("cycle_changed", cycle.name.clone(), target.name.clone())),
            DecisionKind::Backlog => Some(("cycle_changed", cycle.name.clone(), String::new())),
            DecisionKind::Cancel => before
                .get(&item.task_id)
                .zip(statuses.get(&item.task_id))
                .and_then(|(old, new)| {
                    status_change(
                        &StatusView {
                            legacy: &old.0,
                            id: old.1,
                            name: &old.2,
                        },
                        &StatusView {
                            legacy: &new.0,
                            id: new.1,
                            name: &new.2,
                        },
                    )
                })
                .map(|(from, to)| ("status_changed", from, to)),
        };
        if let Some((action, old, new)) = change {
            activity.push((item.task_id, action, old, new));
        }
    }
    for chunk in activity.chunks(BATCH_ROWS) {
        QueryBuilder::<MySql>::new(
            "INSERT INTO flow_task_activity(task_id,user_id,action,old_value,new_value) ",
        )
        .push_values(chunk, |mut row, (task, action, old, new)| {
            row.push_bind(*task)
                .push_bind(c.user)
                .push_bind(*action)
                .push_bind(Some(old).filter(|value| !value.is_empty()))
                .push_bind(Some(new).filter(|value| !value.is_empty()));
        })
        .build()
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// Locks each cycle that tasks move to once, and refuses those that cannot take them.
async fn lock_targets(
    tx: &mut MySqlConnection,
    business: i64,
    cycle: &CycleRow,
    moved: &[&Planned],
) -> Result<HashMap<i64, CycleRow>, Error> {
    let refuse = |outdated, reason: &str| {
        Err(Error::Decision {
            outdated,
            reason: reason.into(),
        })
    };
    let mut targets = HashMap::new();
    for item in moved {
        if item.to_cycle_id == cycle.id {
            return refuse(false, "a task cannot be moved to the cycle being completed");
        }
        if targets.contains_key(&item.to_cycle_id) {
            continue;
        }
        let target = match read_cycle_for_update(tx, business, item.to_cycle_id).await {
            Ok(target) if target.project_id == cycle.project_id => target,
            Ok(_) | Err(Error::NotFound) => {
                return refuse(true, "the target cycle is not a cycle of this project")
            }
            Err(e) => return Err(e),
        };
        if target.status == "completed" {
            return refuse(true, "the target cycle is completed");
        }
        targets.insert(item.to_cycle_id, target);
    }
    Ok(targets)
}

/// Cancels the tasks and returns the status each of them ended up with.
async fn cancel_tasks(
    tx: &mut MySqlConnection,
    business: i64,
    tasks: &[i64],
) -> Result<HashMap<i64, (String, Option<i64>, String)>, Error> {
    let mut statuses = HashMap::with_capacity(tasks.len());
    for chunk in tasks.chunks(BATCH_ROWS) {
        let mut update = QueryBuilder::<MySql>::new(
            "UPDATE flow_tasks SET status = 'cancelled', completed_at = NULL WHERE business_id = ",
        );
        update.push_bind(business).push(" AND id IN ");
        push_ids(&mut update, chunk);
        update.build().execute(&mut *tx).await?;
        sync_tasks_from_legacy(tx, chunk).await?;
        let mut select = QueryBuilder::<MySql>::new(
            "SELECT t.id,COALESCE(t.status,'todo'),t.status_id,COALESCE(fs.name,'') FROM flow_tasks t LEFT JOIN flow_statuses fs ON fs.id=t.status_id AND fs.project_id=t.project_id WHERE t.business_id = ",
        );
        select.push_bind(business).push(" AND t.id IN ");
        push_ids(&mut select, chunk);
        let rows = select
            .build_query_as::<(i64, String, Option<i64>, String)>()
            .fetch_all(&mut *tx)
            .await?;
        statuses.extend(
            rows.into_iter()
                .map(|(id, legacy, status, name)| (id, (legacy, status, name))),
        );
    }
    Ok(statuses)
}

/// The cycles still open that hold any of these tasks, as `(cycle, task)`.
async fn open_cycles_of(
    tx: &mut MySqlConnection,
    business: i64,
    tasks: &[i64],
) -> Result<Vec<(i64, i64)>, Error> {
    let mut held = Vec::new();
    for chunk in tasks.chunks(BATCH_ROWS) {
        let mut q = QueryBuilder::<MySql>::new(
            "SELECT ct.cycle_id, ct.task_id FROM flow_cycle_tasks ct
  JOIN flow_cycles cy ON cy.id = ct.cycle_id
 WHERE COALESCE(cy.status,'upcoming') <> 'completed' AND cy.business_id = ",
        );
        q.push_bind(business).push(" AND ct.task_id IN ");
        push_ids(&mut q, chunk);
        held.extend(q.build_query_as::<(i64, i64)>().fetch_all(&mut *tx).await?);
    }
    Ok(held)
}

async fn leave_cycles(tx: &mut MySqlConnection, held: &[(i64, i64)]) -> Result<(), Error> {
    for chunk in held.chunks(BATCH_ROWS) {
        let mut q = QueryBuilder::<MySql>::new(
            "DELETE FROM flow_cycle_tasks WHERE (cycle_id, task_id) IN ",
        );
        q.push_tuples(chunk, |mut row, (cycle, task)| {
            row.push_bind(*cycle).push_bind(*task);
        });
        q.build().execute(&mut *tx).await?;
    }
    Ok(())
}

/// Puts each task at the end of the cycle it moves to, one after the other.
async fn append_to_cycles(
    tx: &mut MySqlConnection,
    business: i64,
    moved: &[&Planned],
    targets: &HashMap<i64, CycleRow>,
) -> Result<(), Error> {
    if moved.is_empty() {
        return Ok(());
    }
    let tasks: Vec<i64> = moved.iter().map(|item| item.task_id).collect();
    let held = open_cycles_of(tx, business, &tasks).await?;
    // Only the moving tasks are read one by one: a cycle can hold thousands of others, and of those
    // only the last rank matters.
    let cycles: Vec<i64> = targets.keys().copied().collect();
    let mut ranks: HashMap<i64, HashMap<i64, i64>> = HashMap::new();
    for chunk in tasks.chunks(BATCH_ROWS) {
        let mut q = QueryBuilder::<MySql>::new(
            "SELECT cycle_id, task_id, sort_rank FROM flow_cycle_tasks WHERE cycle_id IN ",
        );
        push_ids(&mut q, &cycles);
        q.push(" AND task_id IN ");
        push_ids(&mut q, chunk);
        let rows = q
            .build_query_as::<(i64, i64, i64)>()
            .fetch_all(&mut *tx)
            .await?;
        for (cycle, task, rank) in rows {
            ranks.entry(cycle).or_default().insert(task, rank);
        }
    }
    let mut q = QueryBuilder::<MySql>::new(
        "SELECT cycle_id, MAX(sort_rank) FROM flow_cycle_tasks WHERE cycle_id IN ",
    );
    push_ids(&mut q, &cycles);
    q.push(" AND task_id NOT IN ");
    push_ids(&mut q, &tasks);
    q.push(" GROUP BY cycle_id");
    let others: HashMap<i64, i64> = q
        .build_query_as::<(i64, i64)>()
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
    let mut placed = Vec::with_capacity(moved.len());
    let mut last: HashMap<i64, i64> = HashMap::new();
    for item in moved {
        // A task leaves the cycles it was in before the next one is placed.
        for (cycle, tasks) in &mut ranks {
            if let Some(rank) = tasks.remove(&item.task_id) {
                if last.get(cycle) == Some(&rank) {
                    last.remove(cycle);
                }
            }
        }
        let list = ranks.entry(item.to_cycle_id).or_default();
        let end = last.get(&item.to_cycle_id).copied().or_else(|| {
            list.values()
                .chain(others.get(&item.to_cycle_id))
                .copied()
                .max()
        });
        let rank = end.map_or(CYCLE_RANK_GAP, |end| end + CYCLE_RANK_GAP);
        list.insert(item.task_id, rank);
        last.insert(item.to_cycle_id, rank);
        placed.push((item.to_cycle_id, item.task_id, rank));
    }
    let to: HashMap<i64, i64> = moved
        .iter()
        .map(|item| (item.task_id, item.to_cycle_id))
        .collect();
    let left: Vec<_> = held
        .into_iter()
        .filter(|(cycle, task)| to.get(task) != Some(cycle))
        .collect();
    leave_cycles(tx, &left).await?;
    for chunk in placed.chunks(BATCH_ROWS) {
        let mut q = QueryBuilder::<MySql>::new(
            "INSERT INTO flow_cycle_tasks (cycle_id, task_id, sort_rank) ",
        );
        q.push_values(chunk, |mut row, (cycle, task, rank)| {
            row.push_bind(*cycle).push_bind(*task).push_bind(*rank);
        });
        q.push(" ON DUPLICATE KEY UPDATE sort_rank = VALUES(sort_rank)");
        q.build().execute(&mut *tx).await?;
    }
    Ok(())
}

/// Puts each task above everything in the backlog, so the last one ends up on top.
async fn put_on_top_of_backlog(
    tx: &mut MySqlConnection,
    business: i64,
    project: i64,
    tasks: &[i64],
) -> Result<(), Error> {
    let Some(first) = tasks.first() else {
        return Ok(());
    };
    // Read before the tasks leave their cycles, so none of them is in the list yet.
    let list = ranked_list(tx, business, project, 0, *first).await?;
    let held = open_cycles_of(tx, business, tasks).await?;
    leave_cycles(tx, &held).await?;
    let placement = place_rank(&list, *first, 0, 0, true)?;
    write_renumber(tx, project, 0, *first, placement.renumber.as_ref()).await?;
    let mut rank = placement.rank;
    let mut ranks = Vec::with_capacity(tasks.len());
    for task in tasks {
        ranks.push((*task, rank));
        rank -= CYCLE_RANK_GAP;
    }
    for chunk in ranks.chunks(BATCH_ROWS) {
        let mut q = QueryBuilder::<MySql>::new("UPDATE flow_tasks SET backlog_rank = CASE id");
        for (task, rank) in chunk {
            q.push(" WHEN ")
                .push_bind(*task)
                .push(" THEN ")
                .push_bind(*rank);
        }
        q.push(" END, updated_at = updated_at WHERE business_id = ")
            .push_bind(business)
            .push(" AND id IN ");
        push_ids(
            &mut q,
            &chunk.iter().map(|(task, _)| *task).collect::<Vec<_>>(),
        );
        q.build().execute(&mut *tx).await?;
    }
    Ok(())
}

fn push_ids(q: &mut QueryBuilder<MySql>, ids: &[i64]) {
    q.push("(");
    let mut list = q.separated(",");
    for id in ids {
        list.push_bind(*id);
    }
    q.push(")");
}

impl Store {
    pub async fn update_cycle_v2(
        &self,
        c: Caller,
        id: i64,
        start: Option<NaiveDate>,
        end: Option<NaiveDate>,
        name: &str,
        goal: Option<&str>,
    ) -> Result<(), Error> {
        if name.is_empty() && start.is_none() && end.is_none() && goal.is_none() {
            return Ok(());
        }
        let goal_value = goal.filter(|g| !g.is_empty()).map(str::to_owned);
        sqlx::query("UPDATE flow_cycles SET name=IF(?,?,name), start_date=IF(?,?,start_date), end_date=IF(?,?,end_date), goal=IF(?,?,goal) WHERE id=? AND business_id=?")
            .bind(!name.is_empty())
            .bind(name)
            .bind(start.is_some())
            .bind(start)
            .bind(end.is_some())
            .bind(end)
            .bind(goal.is_some())
            .bind(goal_value)
            .bind(id)
            .bind(c.business)
            .execute(&self.0)
            .await?;
        Ok(())
    }
    pub async fn delete_cycle(&self, c: Caller, id: i64) -> Result<(), Error> {
        let mut tx = begin_read_committed(&self.0).await?;
        lock_cycle(&mut tx, c.business, id).await?;
        for (sql, business) in [
            ("DELETE FROM flow_cycle_tasks WHERE cycle_id = ?", false),
            ("DELETE FROM flow_cycle_carryovers WHERE cycle_id = ? AND business_id = ?", true),
            ("UPDATE flow_cycle_carryovers SET to_cycle_id = NULL WHERE to_cycle_id = ? AND business_id = ?", true),
            ("DELETE FROM flow_cycles WHERE id = ? AND business_id = ?", true),
        ] {
            let mut query = sqlx::query(sql).bind(id);
            if business {
                query = query.bind(c.business);
            }
            query.execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }
    pub async fn start_cycle(
        &self,
        c: Caller,
        id: i64,
        start_input: Option<NaiveDate>,
        length_days: i64,
        goal: Option<String>,
    ) -> Result<v2::Cycle, Error> {
        let mut tx = begin_read_committed(&self.0).await?;
        let cycle = lock_cycle(&mut tx, c.business, id).await?;
        if cycle.status != "upcoming" {
            return Err(Error::NotUpcoming);
        }
        let active = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM flow_cycles WHERE project_id = ? AND business_id = ? AND status = 'active' AND id <> ? LIMIT 1",
        )
        .bind(cycle.project_id)
        .bind(c.business)
        .bind(cycle.id)
        .fetch_optional(&mut *tx)
        .await?;
        if active.is_some() {
            return Err(Error::AlreadyActive);
        }
        let (start, end) = resolve_window(
            start_input,
            None,
            length_days,
            cycle.start_date,
            cycle.end_date,
            Utc::now().date_naive(),
        )?;
        if let Some(goal) = goal {
            let value = if goal.is_empty() { None } else { Some(goal) };
            sqlx::query("UPDATE flow_cycles SET status='active', started_at=NOW(), start_date=?, end_date=?, goal=? WHERE id=? AND business_id=?")
                .bind(start)
                .bind(end)
                .bind(value)
                .bind(cycle.id)
                .bind(c.business)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query("UPDATE flow_cycles SET status='active', started_at=NOW(), start_date=?, end_date=? WHERE id=? AND business_id=?")
                .bind(start)
                .bind(end)
                .bind(cycle.id)
                .bind(c.business)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        self.cycle_by_id(c.business, id)
            .await?
            .ok_or(Error::NotFound)
    }
    pub async fn complete_cycle(
        &self,
        c: Caller,
        id: i64,
        decisions: Vec<Decision>,
    ) -> Result<v2::Cycle, Error> {
        let mut tx = begin_read_committed(&self.0).await?;
        let cycle = lock_cycle(&mut tx, c.business, id).await?;
        if cycle.status == "completed" {
            return Err(Error::Completed);
        }
        let locked = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT t.id, COALESCE(t.status,'todo'), t.status_id, COALESCE(fs.name,'')
 FROM flow_cycle_tasks ct
 JOIN flow_tasks t ON t.id = ct.task_id AND t.business_id = ?
 LEFT JOIN flow_statuses fs ON fs.id = t.status_id AND fs.project_id = t.project_id
 WHERE ct.cycle_id = ? AND COALESCE({TASK_BUCKET}, '') NOT IN ('done', 'cancelled')
 ORDER BY ct.sort_rank, ct.added_at, ct.task_id FOR UPDATE OF ct, t"
        )))
        .bind(c.business)
        .bind(cycle.id)
        .fetch_all(&mut *tx)
        .await?;
        let mut before: HashMap<i64, (String, Option<i64>, String)> = HashMap::new();
        let mut unfinished = Vec::with_capacity(locked.len());
        for row in locked {
            let task_id: i64 = row.try_get(0)?;
            unfinished.push(task_id);
            before.insert(task_id, (row.try_get(1)?, row.try_get(2)?, row.try_get(3)?));
        }
        let plan = plan_completion(&unfinished, &decisions)?;
        settle_tasks(&mut tx, c, &cycle, &plan, &before).await?;
        let cancelled: Vec<i64> = plan
            .iter()
            .filter(|item| item.kind == DecisionKind::Cancel)
            .map(|item| item.task_id)
            .collect();
        sqlx::query("UPDATE flow_cycles SET status = 'completed', completed_at = NOW() WHERE id = ? AND business_id = ?")
            .bind(cycle.id)
            .bind(c.business)
            .execute(&mut *tx)
            .await?;
        onion_follow_ups::tasks_changed(&mut tx, c.business, c.user, &cancelled).await?;
        tx.commit().await?;
        self.cycle_by_id(c.business, id)
            .await?
            .ok_or(Error::NotFound)
    }
    pub async fn move_cycle_task(
        &self,
        c: Caller,
        task: i64,
        cycle: i64,
        before: i64,
        after: i64,
    ) -> Result<(i64, i64), Error> {
        let mut tx = begin_read_committed(&self.0).await?;
        let project: Option<i64> = sqlx::query_scalar(
            "SELECT project_id FROM flow_tasks WHERE id = ? AND business_id = ?",
        )
        .bind(task)
        .bind(c.business)
        .fetch_optional(&mut *tx)
        .await?;
        let project = project.ok_or(Error::TaskNotFound)?;
        lock_project(&mut tx, c.business, project).await?;
        if cycle != 0 {
            let target = match read_cycle_for_update(&mut tx, c.business, cycle).await {
                Ok(target) => target,
                Err(Error::NotFound) => return Err(Error::NotFound),
                Err(e) => return Err(e),
            };
            if target.project_id != project {
                return Err(Error::NotFound);
            }
            if target.status == "completed" {
                return Err(Error::Completed);
            }
        }
        let rank = place_task(&mut tx, c.business, project, task, cycle, before, after).await?;
        tx.commit().await?;
        Ok((project, rank))
    }
}
