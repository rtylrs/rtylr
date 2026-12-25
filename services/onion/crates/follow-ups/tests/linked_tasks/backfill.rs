//! CRM tasks from before the link get their Work task, and nothing else about them changes.
use super::{deletes::holds, *};
use onion_follow_ups::backfill::Backfill;
use sqlx::Row;
use std::sync::Mutex;

/// Runs like a worker that has just started, and returns its log.
async fn run(db: &MySqlPool, on: &str) -> Vec<String> {
    let lines = Mutex::new(vec![]);
    let log = |line| lines.lock().unwrap().push(line);
    let backfill = Backfill::new(on, &log);
    backfill.run(db, &log).await.unwrap();
    lines
        .into_inner()
        .unwrap()
        .into_iter()
        .map(|line: String| line.replace("crm follow-ups backfill: ", ""))
        .collect()
}

impl Shop {
    /// The project its first follow-up made.
    async fn system(&self) -> i64 {
        let b = self.business;
        value(&self.db, format!("SELECT id FROM flow_projects WHERE business_id={b} AND system_key='crm_follow_ups'")).await
    }
    /// Everything CRM holds, except the link.
    async fn crm_side(&self) -> Vec<String> {
        let mut rows = vec![];
        for (table, columns) in [
            ("crm_tasks", "id,lead_id,deal_id,title,type,due_date,assigned_to,completed_at,created_by,created_at,updated_at"),
            ("crm_leads", "id,status,next_follow_up,attempt_count,last_activity_at,updated_at"),
            ("crm_deals", "id,status,next_follow_up,last_activity_at,updated_at"),
            ("crm_touchpoints", "id"),
        ] {
            let sql = format!("SELECT CAST(JSON_ARRAY('{table}',{columns}) AS CHAR) FROM {table} WHERE business_id={} ORDER BY id", self.business);
            rows.extend(sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(sql.as_str())).fetch_all(&self.db).await.unwrap());
        }
        rows
    }
    async fn on(&self) -> Vec<String> {
        run(&self.db, &self.business.to_string()).await
    }
}

async fn work_of(db: &MySqlPool, id: i64) -> Option<i64> {
    let sql = format!("SELECT flow_task_id FROM crm_tasks WHERE id={id}");
    value(db, sql).await
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn an_old_task_gets_its_work_task_and_nothing_else_changes() {
    let db = database().await;
    let s = Shop::unused(&db, 8930).await;
    let away = Shop::unused(&db, 8931).await;
    sqlx::query("DELETE FROM hub_notifications WHERE business_id IN (8930,8931)")
        .execute(&db)
        .await
        .unwrap();
    let long = "é".repeat(255);
    let finished = "'2024-05-05 14:15:16'";
    let nobody = s.old("Nobody", &[("assigned_to", "0")]).await;
    let open = s.old("Open  call ", &[]).await;
    let done = s.old("Done", &[("completed_at", finished)]).await;
    let full = s.old(&long, &[("assigned_to", "NULL")]).await;
    let no_lead = s.old("Lead gone", &[("lead_id", "889999999")]).await;
    let no_deal = s.old("Deal gone", &[("deal_id", "889999999")]).await;
    let bare = [("lead_id", "NULL"), ("deal_id", "NULL")];
    let alone = s.old("Neither", &bare).await;
    for shop in [&s, &away] {
        // Not what the tasks say, so that working it out again would show.
        shop.set_next("'2031-01-01'").await;
    }
    let theirs = away.old("Theirs", &[("completed_at", finished)]).await;
    let before = (s.crm_side().await, away.crm_side().await);

    let log = s.on().await;
    let ids = [nobody, open, done, full, no_lead, no_deal, alone];
    assert_eq!(
        log,
        [
            format!("start business=8930 ids={nobody}-{alone}"),
            "end business=8930 linked=7 skipped=0 failed=0 skipped_ids= failed_ids=".into(),
            "pass done business=8930 total=7 linked=7 unlinked=0 failed=0 mismatched=0".into(),
            "pass done businesses=1 total=7 linked=7 unlinked=0 failed=0 mismatched=0".into(),
        ]
    );
    assert_eq!((s.crm_side().await, away.crm_side().await), before);
    assert_eq!((s.works().await, away.works().await), (7, 0));

    type Row = (
        String,
        Option<i64>,
        String,
        Option<String>,
        String,
        String,
        String,
    );
    let row = |id: i64| {
        let db = &db;
        async move {
            let work = work_of(db, id).await.unwrap();
            let row: Row = sqlx::query_as("SELECT t.title,t.assignee_id,CAST(t.due_date AS CHAR),CAST(t.completed_at AS CHAR),CONCAT_WS(' ',t.created_at,t.updated_at,t.reporter_id,t.owner_id,t.workspace_id),s.name,p.system_key FROM flow_tasks t JOIN flow_statuses s ON s.id=t.status_id AND s.id=t.section_id AND s.legacy_status=t.status JOIN flow_projects p ON p.id=t.project_id AND p.id=s.project_id AND p.business_id=t.business_id WHERE t.id=?")
                .bind(work).fetch_one(db).await.unwrap();
            row
        }
    };
    let owner = s.user(OWNER);
    let at = |title: &str, rep: Option<i64>, done: Option<&str>| -> Row {
        (
            title.into(),
            rep,
            "2024-05-06".into(),
            done.map(|at| at.trim_matches('\'').into()),
            format!("2024-04-01 08:09:10 2024-04-02 11:12:13 {owner} {owner} 0"),
            if done.is_some() { "Done" } else { "To Do" }.into(),
            "crm_follow_ups".into(),
        )
    };
    let rep = Some(s.user(REP));
    for (id, expected) in ids.into_iter().zip([
        at("Nobody", None, None),
        at("Open  call ", rep, None),
        at("Done", rep, Some(finished)),
        at(&long, None, None),
        at("Lead gone", rep, None),
        at("Deal gone", rep, None),
        at("Neither", rep, None),
    ]) {
        assert_eq!(row(id).await, expected);
    }
    assert_eq!(s.my_tasks(REP).await.len(), 4);
    for (table, what) in [
        ("hub_notifications", "business_id IN (8930,8931)"),
        (
            "flow_task_activity",
            "task_id IN (SELECT id FROM flow_tasks WHERE business_id IN (8930,8931))",
        ),
        ("flow_outbox", "business_id IN (8930,8931)"),
        ("crm_outbox", "business_id IN (8930,8931)"),
    ] {
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE {what}");
        assert_eq!(value::<i64>(&db, sql).await, 0, "{table}");
    }

    // Again changes nothing, and does not start anything.
    let links = |shop: &Shop| {
        let sql = format!("SELECT CAST(JSON_ARRAYAGG(flow_task_id) AS CHAR) FROM (SELECT flow_task_id FROM crm_tasks WHERE business_id={} ORDER BY id) x", shop.business);
        let db = db.clone();
        async move { value::<String>(&db, sql).await }
    };
    let first = links(&s).await;
    assert_eq!(s.on().await, log[2..]);
    assert_eq!((links(&s).await, s.works().await), (first, 7));
    assert_eq!(s.crm_side().await, before.0);

    // The other business has its own statuses, and its turn.
    insert(&db, "INSERT INTO flow_status_templates(business_id,name,bucket,legacy_status,color,sort_order) VALUES(8931,'Open','backlog','todo','#222',1),(8931,'Closed','done','done','#333',2)".into()).await;
    run(&db, "8930, 8931").await;
    let work = work_of(&db, theirs).await.unwrap();
    let status = format!("SELECT s.name FROM flow_tasks t JOIN flow_statuses s ON s.id=t.status_id WHERE t.id={work} AND t.business_id=8931");
    assert_eq!(value::<String>(&db, status).await, "Closed");
    assert_eq!((s.works().await, away.works().await), (7, 1));

    // Finishing it afterwards logs the call, once, and finishing the old one again does not.
    let changed = s
        .crm()
        .task(8930, owner, Change::Complete(open, true))
        .await;
    assert!(changed.is_ok());
    let changed = s
        .crm()
        .task(8930, owner, Change::Complete(done, true))
        .await;
    assert!(changed.is_ok());
    assert_eq!((s.calls().await, away.calls().await), (1, 0));
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn it_does_nothing_unless_it_is_switched_on() {
    let closed = database().await;
    closed.close().await;
    for (setting, told) in [
        ("", 0),
        ("  ", 0),
        ("ten", 1),
        ("10,", 1),
        ("0", 1),
        ("-1", 1),
    ] {
        let lines = Mutex::new(vec![]);
        let log = |line| lines.lock().unwrap().push(line);
        let backfill = Backfill::new(setting, &log);
        assert!(!backfill.is_on(), "{setting}");
        // Any query would fail.
        backfill.run(&closed, &log).await.unwrap();
        assert_eq!(lines.lock().unwrap().len(), told, "{setting}");
    }
    let quiet = |_| {};
    for setting in ["10", " 10 , 1 ", "all", "ALL"] {
        let backfill = Backfill::new(setting, &quiet);
        assert!(backfill.is_on(), "{setting}");
        assert!(backfill.run(&closed, &quiet).await.is_err());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn what_crm_saves_at_the_same_moment_wins() {
    let db = database().await;
    let s = Shop::unused(&db, 8932).await;
    let away = Shop::unused(&db, 8933).await;
    let theirs = away.old("Theirs", &[]).await;
    // Its project exists, so that the run waits for nothing but the task.
    away.on().await;
    let first = s.old("First", &[]).await;
    s.on().await;
    let at_once = |sql: String| {
        let (db, business) = (db.clone(), s.business);
        async move {
            let change = holds(&db, sql).await;
            let other = db.clone();
            let task = tokio::spawn(async move { run(&other, &business.to_string()).await });
            waits(&db, &task).await;
            change.commit().await.unwrap();
            task.await.unwrap()
        }
    };

    // An edit, and one that also finishes it.
    let id = s.old("Before", &[]).await;
    let sql = format!("UPDATE crm_tasks SET title='After',due_date='2024-07-08',assigned_to=0,updated_at='2024-07-01 01:02:03' WHERE id={id}");
    at_once(sql).await;
    let pair = "SELECT CONCAT_WS('|',t.title,t.due_date,COALESCE(t.assignee_id,'-'),COALESCE(t.completed_at,'-'),t.status,t.updated_at) FROM crm_tasks c JOIN flow_tasks t ON t.id=c.flow_task_id WHERE c.id=";
    let saved: String = value(&db, format!("{pair}{id}")).await;
    assert_eq!(saved, "After|2024-07-08|-|-|todo|2024-07-01 01:02:03");
    let id = s.old("Before", &[]).await;
    let sql = format!("UPDATE crm_tasks SET completed_at='2024-07-02 03:04:05',updated_at='2024-07-02 03:04:05' WHERE id={id}");
    at_once(sql).await;
    let saved: String = value(&db, format!("{pair}{id}")).await;
    let rep = s.user(REP);
    assert_eq!(
        saved,
        format!("Before|2024-05-06|{rep}|2024-07-02 03:04:05|done|2024-07-02 03:04:05")
    );

    // A delete, and somebody else who links it.
    let works = s.works().await;
    let id = s.old("Deleted", &[]).await;
    let log = at_once(format!("DELETE FROM crm_tasks WHERE id={id}")).await;
    let end = format!("end business=8932 linked=0 skipped=1 failed=0 skipped_ids={id} failed_ids=");
    assert_eq!(log[1], end);
    assert_eq!(s.works().await, works);
    let (id, work) = (s.old("Linked", &[]).await, s.task(s.system().await).await);
    let log = at_once(format!(
        "UPDATE crm_tasks SET flow_task_id={work} WHERE id={id}"
    ))
    .await;
    let end = format!("end business=8932 linked=0 skipped=1 failed=0 skipped_ids={id} failed_ids=");
    assert_eq!(log[1], end);
    assert_eq!(
        (work_of(&db, id).await, s.works().await),
        (Some(work), works + 1)
    );

    // One that stays locked is left for later, and the next one is not.
    let (busy, next) = (s.old("Busy", &[]).await, s.old("Next", &[]).await);
    let change = holds(
        &db,
        format!("UPDATE crm_tasks SET title='Busier' WHERE id={busy}"),
    )
    .await;
    let log = s.on().await;
    assert_eq!(
        log[1],
        format!("failed crm_task={busy} business=8932 error=1205")
    );
    assert!(work_of(&db, next).await.is_some());
    change.rollback().await.unwrap();
    assert_eq!(work_of(&db, busy).await, None);
    s.on().await;
    assert!(work_of(&db, busy).await.is_some());
    for (id, shop) in [(first, &s), (theirs, &away)] {
        let work = work_of(&db, id).await.unwrap();
        let sql = format!(
            "SELECT title FROM flow_tasks WHERE id={work} AND business_id={}",
            shop.business
        );
        assert!(["First", "Theirs"].contains(&value::<String>(&db, sql).await.as_str()));
    }
    assert_eq!(away.works().await, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn it_runs_next_to_everything_crm_does_with_a_task() {
    let db = database().await;
    let away = Shop::unused(&db, 8939).await;
    let theirs = away.old("Theirs", &[]).await;
    for round in 0..15 {
        let s = Shop::unused(&db, 8938).await;
        // Not both: deleting a deal and changing a task lock a lead and a deal the other way round.
        let (table, other) = [("crm_leads", "deal_id"), ("crm_deals", "lead_id")][round % 2];
        let mut ids = vec![];
        for n in 0..6 {
            ids.push(s.old(&format!("Old {n}"), &[(other, "NULL")]).await);
        }
        let own = s
            .old("Alone", &[("lead_id", "NULL"), ("deal_id", "NULL")])
            .await;
        let (crm, user) = (s.crm(), s.user(OWNER));
        let edited = fields("Edited", "todo", "2030-01-01", None);
        let gone = s.deletes(table);
        // Twice, as from two workers.
        let (one, two, a, b, c) = tokio::join!(
            s.on(),
            s.on(),
            crm.task(s.business, user, Change::Edit(ids[5], edited)),
            crm.task(s.business, user, Change::Complete(own, true)),
            crm.task(s.business, user, Change::Delete(ids[4])),
        );
        for changed in [a, b, c] {
            let fine = matches!(changed, Ok(_) | Err(SalesError::MissingTask));
            assert!(fine, "round {round}: {:?}", changed.err());
        }
        // Two at once can link faster than it starts over. Then it deletes nothing, and works later.
        match gone.await.unwrap() {
            Err(SalesError::Busy) => assert!(s.deletes(table).await.unwrap().is_ok()),
            deleted => assert!(deleted.is_ok(), "round {round}: {deleted:?}"),
        }
        let log = [one, two].concat();
        assert!(
            !log.iter().any(|line| line.starts_with("failed")),
            "round {round}: {log:?}"
        );
        s.on().await;
        assert_eq!(s.works().await, s.saved().await.0, "round {round}");
        assert!(shown(&db, own).await.3);
        let last = s.on().await.pop().unwrap();
        assert_eq!(
            last,
            "pass done businesses=1 total=1 linked=1 unlinked=0 failed=0 mismatched=0"
        );
    }
    assert_eq!(work_of(&db, theirs).await, None);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_task_or_a_business_that_fails_does_not_hold_up_the_rest() {
    let db = database().await;
    let bad = Shop::unused(&db, 8940).await;
    let s = Shop::unused(&db, 8941).await;
    let mut loose = bad.gets_no_project().await;
    let (stuck, stuck_too) = (
        bad.old("Secret plan", &[]).await,
        bad.old("Secret plan", &[]).await,
    );
    let first = s.old("First", &[]).await;
    // Work refuses the day.
    let odd = s.old("Secret day", &[]).await;
    sqlx::query("UPDATE crm_tasks SET due_date='0000-00-00',updated_at=updated_at WHERE id=?")
        .bind(odd)
        .execute(&mut *loose)
        .await
        .unwrap();
    let last = s.old("Last", &[]).await;
    let before = (s.crm_side().await, bad.crm_side().await);

    let log = run(&db, "8940,8941,889999999").await;
    let failed =
        |id: i64, b: i64, error: i64| format!("failed crm_task={id} business={b} error={error}");
    let expected = [
        format!("start business=8940 ids={stuck}-{stuck_too}"),
        format!("start business=8941 ids={first}-{last}"),
        failed(stuck, 8940, 1265),
        failed(stuck_too, 8940, 1265),
        failed(odd, 8941, 1292),
        format!("end business=8940 linked=0 skipped=0 failed=2 skipped_ids= failed_ids={stuck}-{stuck_too}"),
        format!("end business=8941 linked=2 skipped=0 failed=1 skipped_ids= failed_ids={odd}"),
        "pass done business=8940 total=2 linked=0 unlinked=2 failed=2 mismatched=0".into(),
        "pass done business=8941 total=3 linked=2 unlinked=1 failed=1 mismatched=0".into(),
        "pass done businesses=2 total=5 linked=2 unlinked=3 failed=3 mismatched=0".into(),
        "business=889999999 does not exist, tasks=0".into(),
    ];
    assert_eq!(log, expected);
    assert_eq!((s.crm_side().await, bad.crm_side().await), before);
    assert_eq!((s.works().await, bad.works().await), (2, 0));

    // The list of what failed lasts, and the next pass takes what was repaired.
    let repair = "DELETE FROM flow_status_templates WHERE business_id=8940";
    insert(&db, repair.into()).await;
    insert(
        &db,
        format!("UPDATE crm_tasks SET due_date='2024-05-06' WHERE id={odd}"),
    )
    .await;
    let log = run(&db, "8940,8941").await;
    assert_eq!(
        log.last().unwrap(),
        "pass done businesses=2 total=5 linked=5 unlinked=0 failed=0 mismatched=0"
    );
}

impl Shop {
    /// Gives new projects a status Work does not know. The connection it returns takes any value.
    async fn gets_no_project(&self) -> sqlx::pool::PoolConnection<sqlx::MySql> {
        let mut loose = self.db.acquire().await.unwrap();
        loose.close_on_drop();
        let sql = format!("SET SESSION sql_mode=''; INSERT INTO flow_status_templates(business_id,name,bucket,legacy_status,color,sort_order) VALUES({},'Odd','nowhere','todo','#222',1)", self.business);
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
            .execute(&mut *loose)
            .await
            .unwrap();
        loose
    }
    /// So many old tasks at once.
    async fn many(&self, count: i64) {
        let row = format!("({},1,'Old','2024-05-06',1)", self.business);
        let rows = vec![row; count as usize].join(",");
        let sql = format!(
            "INSERT INTO crm_tasks(business_id,owner_id,title,due_date,created_by) VALUES{rows}"
        );
        insert(&self.db, sql).await;
    }
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn many_that_fail_do_not_block_those_after_them() {
    let db = database().await;
    let bad = Shop::unused(&db, 8953).await;
    let s = Shop::unused(&db, 8954).await;
    bad.gets_no_project().await;
    bad.many(200).await;
    s.old("After them", &[]).await;
    let lines = Mutex::new(vec![]);
    let log = |line: String| lines.lock().unwrap().push(line);
    let backfill = Backfill::new("8953,8954", &log);
    backfill.run(&db, &log).await.unwrap();
    assert_eq!(s.works().await, 0);
    backfill.run(&db, &log).await.unwrap();
    assert_eq!((s.works().await, bad.works().await), (1, 0));
    let lines = lines.into_inner().unwrap();
    // Their IDs are all in one line, and only some get a line of their own.
    let alone = lines
        .iter()
        .filter(|line| line.contains("failed crm_task="));
    assert_eq!(alone.count(), 20);
    let last = "businesses=2 total=201 linked=1 unlinked=200 failed=200 mismatched=0";
    assert!(lines.last().unwrap().ends_with(last));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_task_that_breaks_the_connection_does_not_block_those_after_it() {
    let db = database().await;
    let s = Shop::unused(&db, 8955).await;
    s.old("First", &[]).await;
    s.on().await;
    let mut ids = vec![];
    for n in 0..5 {
        ids.push(s.old(&format!("Old {n}"), &[]).await);
    }
    let lines = std::sync::Arc::new(Mutex::new(vec![]));
    let sink = lines.clone();
    let log = move |line: String| sink.lock().unwrap().push(line);
    let backfill = std::sync::Arc::new(Backfill::new("8955", &log));
    let change = holds(
        &db,
        format!("UPDATE crm_tasks SET title='Busy' WHERE id={}", ids[0]),
    )
    .await;
    let (pool, job, sink) = (db.clone(), backfill.clone(), log.clone());
    let task = tokio::spawn(async move { job.run(&pool, &sink).await });
    waits(&db, &task).await;
    let waiting = "SELECT CAST(t.PROCESSLIST_ID AS SIGNED) FROM performance_schema.data_locks l JOIN performance_schema.threads t ON t.THREAD_ID=l.THREAD_ID WHERE l.OBJECT_SCHEMA=DATABASE() AND l.LOCK_STATUS='WAITING' LIMIT 1";
    let thread: i64 = value(&db, waiting.into()).await;
    insert(&db, format!("KILL {thread}")).await;
    assert!(task.await.unwrap().is_err());
    change.rollback().await.unwrap();

    // The next run begins after the ones that were tried, although nothing holds them now.
    let failed = |line: &String| line.contains("failed crm_task=");
    let tried = lines.lock().unwrap().iter().filter(|l| failed(l)).count();
    assert!((1..3).contains(&tried), "{:?}", lines.lock().unwrap());
    lines.lock().unwrap().clear();
    backfill.run(&db, &log).await.unwrap();
    let start = format!("ids={}-{}", ids[tried], ids[4]);
    assert!(lines.lock().unwrap()[0].ends_with(&start));
    assert_eq!(s.works().await, 6 - tried as i64);
    let last = format!(
        "total=6 linked={} unlinked={tried} failed={tried} mismatched=0",
        6 - tried
    );
    assert!(lines.lock().unwrap().last().unwrap().ends_with(&last));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn it_goes_on_where_it_stopped_and_then_rests() {
    let db = database().await;
    let s = Shop::unused(&db, 8942).await;
    let away = Shop::unused(&db, 8943).await;
    away.old("Theirs", &[]).await;
    let first = s.old("Old 1", &[]).await;
    s.many(259).await;

    // Cut off in the middle, as when the worker is replaced.
    let lines = std::sync::Arc::new(Mutex::new(vec![]));
    let (pool, sink) = (db.clone(), lines.clone());
    let task = tokio::spawn(async move {
        let log = move |line| sink.lock().unwrap().push(line);
        Backfill::new("8942", &log).run(&pool, &log).await
    });
    while s.works().await < 10 {
        assert!(!task.is_finished());
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    task.abort();
    assert!(task.await.is_err());
    let linked = "SELECT COUNT(*) FROM crm_tasks c JOIN flow_tasks t ON t.id=c.flow_task_id WHERE c.business_id=8942 AND c.id BETWEEN ";
    let started = lines.lock().unwrap().clone();
    assert_eq!(started.len(), 1);
    let (from, to) = started[0]
        .split_once("ids=")
        .unwrap()
        .1
        .split_once('-')
        .unwrap();
    assert_eq!(from, first.to_string());
    // MySQL needs a moment to take back what was open.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let done = s.works().await;
    assert!((10..200).contains(&done), "{done}");
    assert_eq!(
        value::<i64>(&db, format!("{linked}{from} AND {to}")).await,
        done
    );

    // The next worker takes 200, then the rest. After that it does not look for an hour.
    let lines = Mutex::new(vec![]);
    let log = |line: String| lines.lock().unwrap().push(line);
    let backfill = Backfill::new("8942", &log);
    backfill.run(&db, &log).await.unwrap();
    assert_eq!(s.works().await, 260.min(done + 200));
    backfill.run(&db, &log).await.unwrap();
    assert_eq!((s.works().await, away.works().await), (260, 0));
    let sql = format!("{linked}0 AND {}", i64::MAX);
    assert_eq!(value::<i64>(&db, sql).await, 260);
    let told = lines.lock().unwrap().clone();
    let last = "pass done businesses=1 total=260 linked=260 unlinked=0 failed=0 mismatched=0";
    assert_eq!(told.iter().filter(|line| line.ends_with(last)).count(), 1);
    s.old("Later", &[]).await;
    backfill.run(&db, &log).await.unwrap();
    assert_eq!(s.works().await, 260);
    assert_eq!(lines.lock().unwrap().len(), told.len());
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn all_means_every_business_that_exists() {
    let db = database().await;
    let one = Shop::unused(&db, 8944).await;
    let two = Shop::unused(&db, 8945).await;
    one.old("Old", &[]).await;
    two.old("Old", &[]).await;
    let clean = "DELETE FROM crm_tasks WHERE business_id=889999998";
    insert(&db, clean.into()).await;
    insert(&db, "INSERT INTO crm_tasks(business_id,owner_id,title,due_date,created_by) VALUES(889999998,1,'Old','2024-05-06',1)".into()).await;
    // Other tests left tasks of theirs behind.
    let lines = Mutex::new(vec![]);
    let log = |line: String| lines.lock().unwrap().push(line);
    let backfill = Backfill::new("all", &log);
    while !lines
        .lock()
        .unwrap()
        .iter()
        .any(|l| l.contains("pass done businesses="))
    {
        backfill.run(&db, &log).await.unwrap();
    }
    assert_eq!((one.works().await, two.works().await), (1, 1));
    let made = "SELECT (SELECT COUNT(*) FROM flow_projects WHERE business_id=889999998)+(SELECT COUNT(*) FROM flow_tasks WHERE business_id=889999998)";
    assert_eq!(value::<i64>(&db, made.into()).await, 0);
    let told = "business=889999998 does not exist, tasks=1";
    // It is not even tried.
    let about = lines.into_inner().unwrap().into_iter();
    let about: Vec<_> = about.filter(|line| line.contains("889999998")).collect();
    assert_eq!(about, [format!("crm follow-ups backfill: {told}")]);
    // A list with it does not bring it back either.
    let log = run(&db, "889999998,8944").await;
    assert_eq!(log.last().unwrap(), told);
    assert_eq!(value::<i64>(&db, made.into()).await, 0);
    insert(&db, clean.into()).await;
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn the_counts_find_every_pair_that_is_not_the_same() {
    let db = database().await;
    let s = Shop::unused(&db, 8947).await;
    let away = Shop::unused(&db, 8948).await;
    let finished = [("completed_at", "'2024-05-05 14:15:16'")];
    let mut ids = vec![];
    for n in 0..9 {
        let more: &[_] = if n == 4 { &finished } else { &[] };
        ids.push(s.old("Old", more).await);
    }
    let theirs = away.old("Theirs", &[]).await;
    run(&db, "8947,8948").await;
    let their_work = work_of(&db, theirs).await.unwrap();
    for (n, change) in [
        "title='OLD'",
        "due_date='2024-05-07'",
        "assignee_id=NULL",
        "status_id=(SELECT id FROM flow_statuses WHERE project_id=flow_tasks.project_id AND bucket='done')",
        "completed_at='2024-05-05 14:15:17'",
        // Allowed: a longer title in Work, no day, and nobody as 0.
        "title=CONCAT(title,REPEAT('x',252),' and more')",
        "due_date=NULL",
    ].into_iter().enumerate() {
        let work = work_of(&db, ids[n]).await.unwrap();
        insert(&db, format!("UPDATE flow_tasks SET {change} WHERE id={work}")).await;
    }
    let sql = format!(
        "UPDATE crm_tasks SET title=CONCAT(title,REPEAT('x',252)) WHERE id={}",
        ids[5]
    );
    insert(&db, sql).await;
    let (nobody, lost) = (ids[7], ids[8]);
    let work = work_of(&db, nobody).await.unwrap();
    insert(
        &db,
        format!("UPDATE flow_tasks SET assignee_id=0 WHERE id={work}"),
    )
    .await;
    insert(
        &db,
        format!("UPDATE crm_tasks SET assigned_to=NULL WHERE id={nobody}"),
    )
    .await;
    insert(&db, format!("DELETE FROM crm_tasks WHERE id={theirs}")).await;
    insert(
        &db,
        format!("UPDATE crm_tasks SET flow_task_id={their_work} WHERE id={lost}"),
    )
    .await;

    let mut expected = vec![
        "pass done business=8947 total=9 linked=9 unlinked=0 failed=0 mismatched=6".to_string(),
        "pass done businesses=1 total=9 linked=9 unlinked=0 failed=0 mismatched=6".to_string(),
    ];
    let fields = ["title", "due_date", "assignee", "done", "completed_at"];
    let mut wrong: Vec<_> = ids.iter().copied().zip(fields).collect();
    wrong.push((lost, "work_task"));
    for (id, field) in wrong {
        expected.push(format!(
            "mismatch crm_task={id} business=8947 fields={field}"
        ));
    }
    assert_eq!(run(&db, "8947,8948").await, expected);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn the_undo_script_takes_only_the_backfill_back() {
    let db = database().await;
    let s = Shop::unused(&db, 8949).await;
    let away = Shop::unused(&db, 8950).await;
    let (one, two) = (s.old("One", &[]).await, s.old("Two", &[]).await);
    let used = s.old("Used", &[]).await;
    let theirs = away.old("Theirs", &[]).await;
    let before = s.crm_side().await;
    run(&db, "8949,8950").await;
    let new = s
        .add(OWNER, s.both(fields("New", "call", "2030-01-10", None)))
        .await;
    let new = new
        .unwrap_or_else(|_| panic!("a new follow-up was refused"))
        .id;
    let one_work = work_of(&db, one).await.unwrap();
    let two_work = work_of(&db, two).await.unwrap();
    let used_work = work_of(&db, used).await.unwrap();
    insert(
        &db,
        format!(
            "INSERT INTO flow_task_comments(task_id,user_id,content) VALUES({used_work},1,'Kept')"
        ),
    )
    .await;

    let undo = |tasks: String| undo(&db, 8949, tasks, UNDO);
    // One by its ID, and then all.
    undo(one.to_string()).await;
    assert_eq!(
        (work_of(&db, one).await, work_of(&db, two).await),
        (None, Some(two_work))
    );
    assert_eq!(s.count("flow_tasks", one_work).await, 0);
    undo(String::new()).await;
    for id in [one, two, used] {
        assert_eq!(work_of(&db, id).await, None);
    }
    assert_eq!(s.count("flow_tasks", two_work).await, 0);
    assert_eq!(s.count("flow_tasks", used_work).await, 1);
    assert!(work_of(&db, new).await.is_some());
    assert!(work_of(&db, theirs).await.is_some());
    let after = s.crm_side().await;
    assert_eq!(after[..3], before[..3]);

    // The Work task that stayed is linked again before it is switched on, so there is no second one.
    let list = include_str!("kept_by_undo.sql").replace("@business = 0", "@business = 8949");
    let mut c = db.acquire().await.unwrap();
    c.close_on_drop();
    let kept = sqlx::raw_sql(sqlx::AssertSqlSafe(list.as_str()))
        .fetch_all(&mut *c)
        .await
        .unwrap();
    let kept: Vec<(i64, i64)> = kept.iter().map(|r| (r.get(0), r.get(1))).collect();
    assert_eq!(kept, [(used_work, used)]);
    insert(
        &db,
        format!("UPDATE crm_tasks SET flow_task_id={used_work},updated_at=updated_at WHERE id={used} AND flow_task_id IS NULL"),
    )
    .await;
    s.on().await;
    assert_eq!(work_of(&db, used).await, Some(used_work));
    for id in [one, two] {
        assert!(work_of(&db, id).await.is_some());
    }
    assert_eq!(s.works().await, 4);
}

const UNDO: &str = include_str!("undo_backfill.sql");

async fn undo(db: &MySqlPool, business: i64, tasks: String, script: &str) {
    let setting = "SET @business = 0, @tasks = '';";
    assert!(script.contains(setting));
    let sql = script.replace(
        setting,
        &format!("SET @business = {business}, @tasks = '{tasks}';"),
    );
    let mut c = db.acquire().await.unwrap();
    c.close_on_drop();
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(&mut *c)
        .await
        .unwrap();
}

/// What people can add to a Work task, one change each. `#` is the ID of the task.
const USED: [&str; 34] = [
    "UPDATE flow_tasks SET title=CONCAT(title,REPEAT('x',255)) WHERE id=#",
    "UPDATE flow_tasks SET due_date=NULL WHERE id=#",
    "UPDATE flow_tasks SET assignee_id=1 WHERE id=#",
    "UPDATE flow_tasks SET status_id=NULL,status='done' WHERE id=#",
    "UPDATE flow_tasks SET description='Kept' WHERE id=#",
    "UPDATE flow_tasks SET decision_note='Kept' WHERE id=#",
    "UPDATE flow_tasks SET waiting_on='Ada' WHERE id=#",
    "UPDATE flow_tasks SET priority='low' WHERE id=#",
    "UPDATE flow_tasks SET labels=JSON_ARRAY(1) WHERE id=#",
    "UPDATE flow_tasks SET start_date='2024-05-01' WHERE id=#",
    "UPDATE flow_tasks SET estimated_hours=0.5 WHERE id=#",
    "UPDATE flow_tasks SET actual_hours=0.5 WHERE id=#",
    "UPDATE flow_tasks SET effort_minutes=5 WHERE id=#",
    "UPDATE flow_tasks SET story_points=1 WHERE id=#",
    "UPDATE flow_tasks SET task_type='epic' WHERE id=#",
    "UPDATE flow_tasks SET epic_color='#fff' WHERE id=#",
    "UPDATE flow_tasks SET epic_id=889999999 WHERE id=#",
    "UPDATE flow_tasks SET parent_task_id=889999999 WHERE id=#",
    "UPDATE flow_tasks SET archived=1 WHERE id=#",
    "INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,parent_task_id) VALUES(1,0,1,8956,'Sub',1,#)",
    "INSERT INTO flow_time_logs(owner_id,task_id,user_id,duration_minutes) VALUES(1,#,1,5)",
    "INSERT INTO hr_time_entries(owner_id,business_id,employee_id,date,duration_minutes,task_id) VALUES(1,8956,1,'2024-05-01',5,#)",
    "INSERT INTO flow_task_comments(task_id,user_id,content) VALUES(#,1,'Kept')",
    "INSERT INTO flow_task_attachments(task_id,owner_id,name,url,uploaded_by) VALUES(#,1,'Kept','x',1)",
    "INSERT INTO flow_task_links(task_id,business_id,url,added_by) VALUES(#,8956,'x',1)",
    "INSERT INTO flow_task_field_values(business_id,task_id,field_id) VALUES(8956,#,1)",
    "INSERT INTO flow_task_dependencies(task_id,depends_on_task_id,business_id) VALUES(#,889999999,8956)",
    "INSERT INTO flow_task_dependencies(task_id,depends_on_task_id,business_id) VALUES(889999999,#,8956)",
    "INSERT INTO flow_milestone_tasks(milestone_id,task_id) VALUES(889999999,#)",
    "INSERT INTO flow_release_tasks(release_id,business_id,task_id) VALUES(889999999,8956,#)",
    "INSERT INTO flow_cycle_tasks(cycle_id,task_id) VALUES(889999999,#)",
    "INSERT INTO flow_cycle_carryovers(business_id,cycle_id,task_id,decision,created_by) VALUES(8956,889999999,#,'move',1)",
    "INSERT INTO flow_task_focus_pins(task_id,user_id,business_id) VALUES(#,1,8956)",
    "INSERT INTO hub_notification_follows(business_id,app,subject_type,subject_id,user_id,following,reason) VALUES(8956,'flow','task',#,895601,1,'manual')",
];

/// What does not count: CRM has it too, or nobody added it to the task. `#` is the ID of the task.
const NOT_USED: [&str; 8] = [
    "UPDATE crm_tasks c JOIN flow_tasks t ON t.id=c.flow_task_id SET c.completed_at='2026-01-02',t.completed_at='2026-01-02',t.status_id=NULL,t.status='done' WHERE t.id=#",
    "UPDATE flow_tasks t JOIN flow_statuses s ON s.project_id=t.project_id AND s.name='In Progress' SET t.status_id=s.id,t.section_id=s.id,t.status='in_progress' WHERE t.id=#",
    "UPDATE flow_tasks SET sort_order=7,backlog_rank=7,labels=NULL,description='' WHERE id=#",
    "INSERT INTO flow_task_activity(task_id,user_id,action) VALUES(#,1,'changed_status')",
    "INSERT INTO hub_notification_follows(business_id,app,subject_type,subject_id,user_id,following,reason) VALUES(8956,'flow','task',#,895601,1,'assignee')",
    "INSERT INTO hub_notification_follows(business_id,app,subject_type,subject_id,user_id,following,reason) VALUES(8956,'flow','task',#,895601,0,'manual')",
    "INSERT INTO hub_notification_mutes(business_id,user_id,app,subject_type,subject_id) VALUES(8956,895601,'flow','task',#)",
    "INSERT INTO flow_time_logs(owner_id,task_id,user_id,duration_minutes) VALUES(1,-#,1,5)",
];

/// Makes one change to each old task, runs the script, and returns the changes whose Work task went.
async fn undone(db: &MySqlPool, script: &str) -> Vec<&'static str> {
    let s = Shop::unused(db, 8956).await;
    let mut tasks = vec![];
    for change in USED.into_iter().chain(NOT_USED) {
        tasks.push((change, s.old("Old", &[]).await));
    }
    s.on().await;
    let mut works = vec![];
    for (change, id) in tasks {
        let work = work_of(db, id).await.unwrap();
        insert(db, change.replace('#', &work.to_string())).await;
        works.push((change, work));
    }
    undo(db, 8956, String::new(), script).await;
    let mut gone = vec![];
    for (change, work) in works {
        if s.count("flow_tasks", work).await == 0 {
            gone.push(change);
        }
    }
    gone
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn the_undo_script_keeps_whatever_people_added_in_work() {
    let db = database().await;
    assert_eq!(undone(&db, UNDO).await, NOT_USED);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn the_undo_script_leaves_no_task_with_an_epic_that_is_gone() {
    let db = database().await;
    let s = Shop::unused(&db, 8957).await;
    let away = Shop::open(&db, 8958).await;
    let id = s.old("Old", &[]).await;
    s.on().await;
    let work = work_of(&db, id).await.unwrap();
    let (mine, theirs) = (
        s.task(s.system().await).await,
        away.task(away.project).await,
    );
    let sql = format!("UPDATE flow_tasks SET epic_id={work} WHERE id IN ({mine},{theirs})");
    insert(&db, sql).await;
    undo(&db, 8957, String::new(), UNDO).await;
    let epic = |id: i64| {
        value::<Option<i64>>(&db, format!("SELECT epic_id FROM flow_tasks WHERE id={id}"))
    };
    assert_eq!((epic(mine).await, epic(theirs).await), (None, Some(work)));
}
