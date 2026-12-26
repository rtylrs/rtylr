//! Deleting a lead or a deal while one of its tasks gets its Work task.
use super::*;

/// Starts a change in a connection of its own. It holds its locks until it is committed.
pub(super) async fn holds(db: &MySqlPool, sql: String) -> sqlx::Transaction<'static, sqlx::MySql> {
    let mut tx = db.begin().await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

impl Shop {
    /// A CRM task without a Work task, from a year with other rules. `more` replaces values.
    pub(super) async fn old(&self, title: &str, more: &[(&str, &str)]) -> i64 {
        let (lead, deal) = (self.lead.to_string(), self.deal.to_string());
        let (owner, rep) = (self.user(OWNER).to_string(), self.user(REP).to_string());
        let title = format!("'{title}'");
        let mut row = vec![
            ("lead_id", lead.as_str()),
            ("deal_id", &deal),
            ("title", &title),
            ("type", "'call'"),
            ("due_date", "'2024-05-06'"),
            ("assigned_to", &rep),
            ("created_by", &owner),
            ("completed_at", "NULL"),
            ("created_at", "'2024-04-01 08:09:10'"),
            ("updated_at", "'2024-04-02 11:12:13'"),
        ];
        for (column, value) in more {
            row.iter_mut().find(|(name, _)| name == column).unwrap().1 = value;
        }
        let (columns, values): (Vec<_>, Vec<_>) = row.into_iter().unzip();
        let sql = format!(
            "INSERT INTO crm_tasks(business_id,owner_id,{}) VALUES({},{owner},{})",
            columns.join(","),
            self.business,
            values.join(",")
        );
        insert(&self.db, sql).await
    }
    pub(super) async fn works(&self) -> i64 {
        self.saved().await.1
    }
    /// Deletes its lead or its deal, in a task of its own.
    pub(super) fn deletes(&self, table: &str) -> tokio::task::JoinHandle<Result<(), SalesError>> {
        let (crm, b, lead, deal) = (self.crm(), self.business, self.lead, self.deal);
        let on_lead = table == "crm_leads";
        tokio::spawn(async move {
            if on_lead {
                crm.remove(b, &[lead], true).await.map(|_| ())
            } else {
                crm.delete_deal(b, deal).await
            }
        })
    }
}

/// A link that is saved after the delete looked for links, and before it has locked the tasks.
async fn deletes_a_task_that_is_linked_meanwhile(table: &str, businesses: [i64; 2]) {
    let db = database().await;
    let s = Shop::open(&db, businesses[0]).await;
    let away = Shop::open(&db, businesses[1]).await;
    let theirs = away.follow_up("call").await;
    let (_, linked) = s.follow_up("call").await;
    let old = s.old("Old", &[]).await;
    let work = s.task(s.project).await;
    let link = holds(
        &db,
        format!("UPDATE crm_tasks SET flow_task_id={work} WHERE id={old}"),
    )
    .await;
    let delete = s.deletes(table);
    waits(&db, &delete).await;
    link.commit().await.unwrap();
    assert!(delete.await.unwrap().is_ok());
    for id in [linked, old] {
        assert_eq!(s.count("crm_tasks", id).await, 0);
    }
    assert_eq!(s.works().await, 0, "a Work task stayed behind");
    assert_eq!(away.count("crm_tasks", theirs.1).await, 1);
    assert_eq!(away.count("flow_tasks", theirs.0).await, 1);

    // A link to a Work task that is gone is no reason to start over.
    let next = Shop::open(&db, businesses[0]).await;
    let old = next.old("Old", &[]).await;
    insert(
        &db,
        format!("UPDATE crm_tasks SET flow_task_id=889999999 WHERE id={old}"),
    )
    .await;
    assert!(next.deletes(table).await.unwrap().is_ok());
    assert_eq!(next.count("crm_tasks", old).await, 0);

    // New links every time: it gives up, and everything is still there.
    let s = Shop::open(&db, businesses[0]).await;
    let mut tasks = vec![];
    for n in 0..3 {
        let old = s.old(&format!("Old {n}"), &[]).await;
        tasks.push((old, s.task(s.project).await));
    }
    let link = |n: usize| {
        let (old, work): (i64, i64) = tasks[n];
        holds(
            &db,
            format!("UPDATE crm_tasks SET flow_task_id={work} WHERE id={old}"),
        )
    };
    // Each next try stops at the Work task it found, until the next link is saved.
    let stop = |n: usize| {
        holds(
            &db,
            format!("UPDATE flow_tasks SET sort_order=1 WHERE id={}", tasks[n].1),
        )
    };
    let at_work = "SELECT COUNT(*) FROM performance_schema.data_locks WHERE OBJECT_SCHEMA=DATABASE() AND OBJECT_NAME='flow_tasks' AND LOCK_STATUS='WAITING'";
    let (first, mut stopped) = (link(0).await, stop(0).await);
    let delete = s.deletes(table);
    waits(&db, &delete).await;
    first.commit().await.unwrap();
    for n in 1..3 {
        // It begins with the Work task of the last link, and has locked nothing in CRM yet.
        while value::<i64>(&db, at_work.into()).await == 0 {
            assert!(!delete.is_finished());
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let next = link(n).await;
        let last = std::mem::replace(&mut stopped, stop(n).await);
        next.commit().await.unwrap();
        last.commit().await.unwrap();
    }
    assert!(matches!(delete.await.unwrap(), Err(SalesError::Busy)));
    stopped.commit().await.unwrap();
    assert_eq!((s.works().await, s.saved().await.0), (3, 3));
    let id = if table == "crm_leads" { s.lead } else { s.deal };
    assert_eq!(s.count(table, id).await, 1);
    assert!(s.deletes(table).await.unwrap().is_ok());
    assert_eq!((s.works().await, s.saved().await.0), (0, 0));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn deleting_a_lead_takes_a_work_task_that_was_linked_meanwhile() {
    deletes_a_task_that_is_linked_meanwhile("crm_leads", [8934, 8935]).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn deleting_a_deal_takes_a_work_task_that_was_linked_meanwhile() {
    deletes_a_task_that_is_linked_meanwhile("crm_deals", [8936, 8937]).await;
}
