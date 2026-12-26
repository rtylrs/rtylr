//! Time logged on a task shows on the task, also when its project has no workspace.
use crate::{domain::Caller, infrastructure::Store};
use sqlx::MySqlPool;

const WORKER: i64 = 889102;

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn my_day_cost_uses_the_staff_record_linked_to_the_user() -> sqlx::Result<()> {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await?;
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE cost_entries LIKE hr_time_entries;
         ALTER TABLE cost_entries RENAME TO hr_time_entries;
         CREATE TEMPORARY TABLE hr_employees(id BIGINT, business_id BIGINT, user_id BIGINT, hourly_rate DECIMAL(14,2));
         INSERT INTO hr_employees VALUES (25,41,7,10),(7,41,8,90),(9,42,9,50),(10,41,11,NULL);
         INSERT INTO hr_time_entries(owner_id,business_id,employee_id,project_id,date,duration_minutes,is_billable,source,work_day_id,logged_by) VALUES
         (41,41,7,981,'2025-01-01',360,1,'flow',1,7),
         (41,41,7,981,'2025-01-02',60,0,'flow',2,7),
         (41,41,9,981,'2025-01-01',60,1,'flow',3,9),
         (41,41,11,981,'2025-01-01',30,1,'flow',4,11),
         (41,41,10,981,'2025-01-02',15,1,'manual',NULL,NULL),
         (41,41,7,982,'2025-01-02',60,1,'manual',NULL,NULL);",
    )
    .execute(&db)
    .await?;
    let hr = onion_hr_timesheets::infrastructure::SqlxTimesheetRepository::new(db);
    let cost = hr.project_cost(41, 981).await?;
    assert_eq!((cost.cents, cost.costed_minutes), (6000, 360));
    assert_eq!((cost.uncosted_minutes, cost.uncosted_employees), (45, 1));
    assert_eq!(hr.project_cost(41, 982).await?.cents, 9000);
    Ok(())
}

async fn hours(db: &MySqlPool) -> Vec<Option<String>> {
    sqlx::query_scalar("SELECT CAST(actual_hours AS CHAR) FROM flow_tasks WHERE id IN (889201,889202,889203,889204) ORDER BY id")
        .fetch_all(db)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn logged_time_counts_on_a_task_without_a_workspace() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    // The same person works in both businesses. The last two tasks are older: one still has a
    // workspace, the other also has no business of its own.
    sqlx::raw_sql(
        "DELETE FROM flow_time_logs WHERE task_id BETWEEN 889201 AND 889204;
        DELETE FROM hr_time_entries WHERE business_id IN (8891,8892);
        DELETE FROM flow_tasks WHERE id BETWEEN 889201 AND 889204;
        DELETE FROM flow_project_members WHERE project_id IN (889301,889302,889303);
        DELETE FROM flow_projects WHERE id IN (889301,889302,889303);
        DELETE FROM flow_workspaces WHERE id=889401;
        INSERT INTO flow_workspaces(id,owner_id,business_id,name,created_by) VALUES(889401,889101,8891,'Old',889101);
        INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name) VALUES
            (889301,0,889101,889101,8891,'Bar'),(889302,0,889103,889103,8892,'Elsewhere'),(889303,889401,889101,889101,8891,'Older');
        INSERT INTO flow_project_members(project_id,user_id,role) VALUES(889301,889102,'member'),(889302,889102,'member'),(889303,889102,'member');
        INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id) VALUES
            (889201,889301,0,889101,8891,'Descale',889101),(889202,889302,0,889103,8892,'Stocktake',889103),
            (889203,889303,889401,889101,8891,'Paint',889101),(889204,889303,889401,889101,0,'Sweep',889101);
        INSERT INTO hr_time_entries(owner_id,business_id,employee_id,date,task_id,duration_minutes,logged_by,source) VALUES
            (8891,8891,1,'2030-01-01',889201,30,889102,'flow'),(8892,8892,1,'2030-01-01',889201,600,889102,'flow');",
    )
    .execute(&db)
    .await
    .unwrap();
    let store = Store(db.clone());
    let worker = |business| Caller {
        business,
        user: WORKER,
        admin: false,
        team: false,
    };
    store.add_log(worker(8891), 889201, 90, "").await.unwrap();
    let some = |v: &str| Some(v.to_string());
    // Time booked by the other business on that task does not count.
    assert_eq!(hours(&db).await, [some("2.00"), None, None, None]);

    // Another business cannot recalculate it.
    sqlx::query("UPDATE flow_tasks SET actual_hours=9 WHERE id=889201")
        .execute(&db)
        .await
        .unwrap();
    store.recalculate(worker(8892), 889201).await.unwrap();
    assert_eq!(hours(&db).await[0], some("9.00"));
    let outsider = Caller {
        user: 889104,
        ..worker(8891)
    };
    store.recalculate(outsider, 889201).await.unwrap();
    assert_eq!(hours(&db).await[0], some("9.00"));

    for (business, task) in [(8892, 889202), (8891, 889203), (8891, 889204)] {
        store.add_log(worker(business), task, 45, "").await.unwrap();
    }
    assert_eq!(
        hours(&db).await[1..],
        [some("0.75"), some("0.75"), some("0.75")]
    );
}
