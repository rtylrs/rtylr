use super::workspaces;
use crate::domain::{cycles::Error, Caller};
use sqlx::MySqlPool;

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
