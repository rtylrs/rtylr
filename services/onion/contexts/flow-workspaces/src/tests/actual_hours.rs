//! Time logged on a task shows on the task, also when its project has no workspace.
use crate::{domain::Caller, infrastructure::Store};
use sqlx::MySqlPool;

const WORKER: i64 = 889102;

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
