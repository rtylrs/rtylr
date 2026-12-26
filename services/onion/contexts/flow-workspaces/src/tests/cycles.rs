use super::workspaces;
use crate::domain::{
    cycles::{Decision, Error},
    Caller,
};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

const CALLER: Caller = Caller {
    business: 8812,
    user: 881201,
    admin: true,
    team: true,
};

/// Someone else holds the project while both requests arrive, so both queue behind them.
#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn requests_that_waited_for_the_project_see_what_changed_meanwhile() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    sqlx::raw_sql(
        "DELETE ct FROM flow_cycle_tasks ct JOIN flow_cycles c ON c.id=ct.cycle_id WHERE c.business_id=8812;
        DELETE FROM flow_cycles WHERE business_id=8812;
        DELETE FROM flow_tasks WHERE business_id=8812;
        DELETE FROM flow_projects WHERE business_id=8812;",
    )
    .execute(&db)
    .await
    .unwrap();
    let insert = |sql: String| {
        let db = db.clone();
        async move {
            let result = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                .execute(&db)
                .await
                .unwrap();
            result.last_insert_id() as i64
        }
    };
    let project = insert("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,color,created_by) VALUES(0,881201,8812,'Board','#4583C4',881201)".into()).await;
    let mut cycles = Vec::new();
    let mut tasks = Vec::new();
    for name in ["First", "Second"] {
        cycles.push(insert(format!("INSERT INTO flow_cycles(owner_id,workspace_id,business_id,project_id,name,status,start_date,end_date,created_by) VALUES(881201,0,8812,{project},'{name}','upcoming','2031-01-01','2031-01-14',881201)")).await);
        tasks.push(insert(format!("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,labels) VALUES({project},0,881201,8812,'{name}',881201,JSON_ARRAY())")).await);
    }
    let s = workspaces(&db).store;
    let hold = || async {
        let mut other = db.begin().await.unwrap();
        sqlx::query("SELECT id FROM flow_projects WHERE id=? FOR UPDATE")
            .bind(project)
            .fetch_one(&mut *other)
            .await
            .unwrap();
        other
    };
    let pause = || tokio::time::sleep(std::time::Duration::from_millis(400));

    let other = hold().await;
    let (first, second, ()) = tokio::join!(
        s.move_cycle_task(CALLER, tasks[0], cycles[0], 0, 0),
        s.move_cycle_task(CALLER, tasks[1], cycles[0], 0, 0),
        async {
            pause().await;
            other.rollback().await.unwrap();
        }
    );
    let mut ranks = [first.unwrap().1, second.unwrap().1];
    ranks.sort_unstable();
    assert_eq!(ranks, [1024, 2048], "both tasks took the same place");

    let other = hold().await;
    let (first, second, ()) = tokio::join!(
        s.start_cycle(CALLER, cycles[0], None, 7, None),
        s.start_cycle(CALLER, cycles[1], None, 7, None),
        async {
            pause().await;
            other.rollback().await.unwrap();
        }
    );
    let started = [&first, &second].iter().filter(|r| r.is_ok()).count();
    assert_eq!(started, 1, "both cycles are active");
    assert!(matches!(first.and(second), Err(Error::AlreadyActive)));
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn completing_a_cycle_places_tasks_as_moving_them_one_by_one_does() {
    complete_cycle_with(40, true).await;
    // More than one batch of 500 for every decision. Moving that many by hand takes too long.
    complete_cycle_with(502, false).await;
}

/// Completes a cycle with `each` tasks per decision. With `by_hand`, a second board gets the same
/// tasks and decisions but moves each task on its own, and both must end up in the same order.
async fn complete_cycle_with(each: i64, by_hand: bool) {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    // One connection, because MySQL counts the statements of each connection.
    let db = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let caller = Caller {
        business: 8816,
        ..CALLER
    };
    let clean = "DELETE ct FROM flow_cycle_tasks ct JOIN flow_cycles c ON c.id=ct.cycle_id WHERE c.business_id=8816;
        DELETE a FROM flow_task_activity a JOIN flow_tasks t ON t.id=a.task_id WHERE t.business_id=8816;
        DELETE FROM flow_cycle_carryovers WHERE business_id=8816; DELETE FROM flow_cycles WHERE business_id=8816;
        DELETE s FROM flow_statuses s JOIN flow_projects p ON p.id=s.project_id WHERE p.business_id=8816;
        DELETE FROM flow_tasks WHERE business_id=8816; DELETE FROM flow_projects WHERE business_id=8816;";
    sqlx::raw_sql(clean).execute(&db).await.unwrap();
    let s = workspaces(&db).store;
    let statements = || async {
        let (_, count) =
            sqlx::query_as::<_, (String, String)>("SHOW SESSION STATUS LIKE 'Questions'")
                .fetch_one(&db)
                .await
                .unwrap();
        count.parse::<i64>().unwrap()
    };

    let mut boards = Vec::new();
    for base in [881_600_000_i64, 881_700_000]
        .into_iter()
        .take(if by_hand { 2 } else { 1 })
    {
        // Cycles: 1 is completed, 2 and 3 take its tasks. Tasks below 2000 are in cycle 1; some are also
        // in the cycles they or others move to. Tasks 2000 to 2002 wait in the backlog, unranked. Task
        // 2003 stays in cycle 3, below which the tasks that move there must go.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "SET SESSION cte_max_recursion_depth=3000;
            INSERT INTO flow_projects(id,workspace_id,owner_id,business_id,name,color,created_by) VALUES({base},0,881201,8816,'Board','#4583C4',881201);
            INSERT INTO flow_cycles(id,owner_id,workspace_id,business_id,project_id,name,status,start_date,end_date,created_by) VALUES
                ({base}+1,881201,0,8816,{base},'One','active','2031-01-01','2031-01-14',881201),
                ({base}+2,881201,0,8816,{base},'Two','upcoming','2031-02-01','2031-02-14',881201),
                ({base}+3,881201,0,8816,{base},'Three','upcoming','2031-03-01','2031-03-14',881201);
            INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id,status,labels)
                WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<2003)
                SELECT {base}+i,{base},0,881201,8816,CONCAT('T',i),881201,'todo',JSON_ARRAY() FROM n WHERE i<{each}*3 OR i>=2000;
            INSERT INTO flow_cycle_tasks(cycle_id,task_id,sort_rank) SELECT {base}+1,id,(id-{base}+1)*1024 FROM flow_tasks WHERE project_id={base} AND id<{base}+2000;
            INSERT INTO flow_cycle_tasks(cycle_id,task_id,sort_rank) VALUES
                ({base}+2,{base},5000),({base}+2,{base}+3,9000),({base}+3,{base}+6,7000),({base}+3,{base}+1,8000),({base}+3,{base}+2003,12000);"
        )))
        .execute(&db)
        .await
        .unwrap();
        s.statuses(caller, base).await.unwrap();
        boards.push(base);
    }
    let decisions = |base: i64| -> Vec<Decision> {
        (0..each * 3)
            .map(|i| Decision {
                task_id: base + i,
                decision: ["move", "backlog", "cancel"][(i % 3) as usize].into(),
                to_cycle_id: if i % 3 == 0 { base + 2 + i % 2 } else { 0 },
            })
            .collect()
    };

    let start = statements().await;
    let done = s
        .complete_cycle(caller, boards[0] + 1, decisions(boards[0]))
        .await
        .unwrap();
    let used = statements().await - start;
    assert_eq!(done.status, "completed");

    for base in boards.iter().skip(1) {
        let moves = decisions(*base);
        for item in moves.iter().filter(|item| item.decision == "move") {
            s.move_cycle_task(caller, item.task_id, item.to_cycle_id, 0, 0)
                .await
                .unwrap();
        }
        for item in moves.iter().rev().filter(|item| item.decision == "backlog") {
            s.move_cycle_task(caller, item.task_id, 0, 0, 0)
                .await
                .unwrap();
        }
    }

    let mut placed = Vec::new();
    for base in &boards {
        let cycles: Vec<(i64, i64, i64)> = sqlx::query_as(
            "SELECT cycle_id-?,task_id-?,sort_rank FROM flow_cycle_tasks WHERE cycle_id BETWEEN ?+1 AND ?+3 ORDER BY 1,3,2",
        )
        .bind(base)
        .bind(base)
        .bind(base)
        .bind(base)
        .fetch_all(&db)
        .await
        .unwrap();
        let backlog: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT id-?,backlog_rank FROM flow_tasks WHERE project_id=? AND backlog_rank IS NOT NULL ORDER BY 2,1",
        )
        .bind(base)
        .bind(base)
        .fetch_all(&db)
        .await
        .unwrap();
        placed.push((cycles, backlog));
    }
    if by_hand {
        assert_eq!(placed[0], placed[1]);
    }
    let order: Vec<(i64, i64)> = placed[0].0.iter().map(|row| (row.0, row.1)).collect();
    let expected: Vec<(i64, i64)> = (0..each)
        .map(|i| (1, i * 3 + 2))
        .chain((0..each / 2).map(|i| (2, i * 6)))
        .chain([(3, 2003)])
        .chain((0..each / 2).map(|i| (3, i * 6 + 3)))
        .collect();
    assert_eq!(order, expected);
    let backlog: Vec<i64> = placed[0].1.iter().map(|(task, _)| *task).collect();
    let expected: Vec<i64> = (0..each).map(|i| i * 3 + 1).chain(2000..2003).collect();
    assert_eq!(backlog, expected);

    let kept: Vec<(i64, String, Option<i64>)> = sqlx::query_as(
        "SELECT task_id-?,CAST(decision AS CHAR),to_cycle_id-? FROM flow_cycle_carryovers WHERE cycle_id=?+1 ORDER BY task_id",
    )
    .bind(boards[0])
    .bind(boards[0])
    .bind(boards[0])
    .fetch_all(&db)
    .await
    .unwrap();
    let expected: Vec<_> = (0..each * 3)
        .map(|i| match i % 3 {
            0 => (i, "move".to_owned(), Some(2 + i % 2)),
            1 => (i, "backlog".to_owned(), None),
            _ => (i, "cancel".to_owned(), None),
        })
        .collect();
    assert_eq!(kept, expected);
    let activity: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT t.id-?,a.action,IF(a.action='cycle_changed',CONCAT(a.old_value,' to ',COALESCE(a.new_value,'-')),'') FROM flow_task_activity a JOIN flow_tasks t ON t.id=a.task_id WHERE t.project_id=? ORDER BY t.id",
    )
    .bind(boards[0])
    .bind(boards[0])
    .fetch_all(&db)
    .await
    .unwrap();
    let expected: Vec<_> = (0..each * 3)
        .map(|i| {
            let (action, change) = match (i % 3, i % 2) {
                (0, 0) => ("cycle_changed", "One to Two"),
                (0, _) => ("cycle_changed", "One to Three"),
                (1, _) => ("cycle_changed", "One to -"),
                _ => ("status_changed", ""),
            };
            (i, action.to_owned(), change.to_owned())
        })
        .collect();
    assert_eq!(activity, expected);
    let cancelled: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_tasks t JOIN flow_statuses s ON s.id=t.status_id AND s.id=t.section_id WHERE t.project_id=? AND t.status='cancelled' AND s.bucket='cancelled'",
    )
    .bind(boards[0])
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(cancelled, each);
    assert!(
        used < 60,
        "completing {} tasks took {used} statements",
        each * 3
    );
    sqlx::raw_sql(clean).execute(&db).await.unwrap();
}
