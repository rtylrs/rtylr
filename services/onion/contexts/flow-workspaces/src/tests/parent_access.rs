//! A task only goes under a parent that the person placing it can open.
use crate::{
    domain::{fields, statuses, Caller},
    infrastructure::Store,
};
use sqlx::MySqlPool;
use voxie_contracts::contracts::flow::task::v2::types::CreateTaskRequest;

const OWNER: i64 = 889501;
const WORKER: i64 = 889502;
const OTHER_OWNER: i64 = 889503;

fn who(business: i64, user: i64) -> Caller {
    let owns = user != WORKER;
    Caller {
        business,
        user,
        admin: owns,
        team: owns,
    }
}

async fn parent(db: &MySqlPool, task: i64) -> Option<i64> {
    sqlx::query_scalar("SELECT parent_task_id FROM flow_tasks WHERE id=?")
        .bind(task)
        .fetch_one(db)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_parent_has_to_be_visible() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    // The worker belongs to the board only. 889601 and 889602 are on it, 889603 is on a private
    // project, 889604 and 889605 are personal tasks of the worker and of the owner, 889606 and
    // 889607 are CRM follow-ups of the worker and of the owner, 889608 is in the other business.
    sqlx::raw_sql(
        "DELETE FROM flow_tasks WHERE business_id IN (8895,8896);
        DELETE FROM flow_project_members WHERE project_id BETWEEN 889701 AND 889704;
        DELETE FROM flow_projects WHERE business_id IN (8895,8896);
        INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name,visibility,system_key) VALUES
            (889701,0,889501,889501,8895,'Board','private',NULL),(889702,0,889501,889501,8895,'Closed','private',NULL),
            (889703,0,889501,889501,8895,'CRM follow-ups','private','crm_follow_ups'),(889704,0,889503,889503,8896,'Elsewhere','private',NULL);
        INSERT INTO flow_project_members(project_id,user_id,role) VALUES(889701,889502,'member');
        INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id,assignee_id) VALUES
            (889601,889701,0,889501,8895,'Open bar',889501,NULL),(889602,889701,0,889501,8895,'Close bar',889501,NULL),
            (889603,889702,0,889501,8895,'Salaries',889501,NULL),(889604,0,0,889502,8895,'Mine',889502,NULL),
            (889605,0,0,889501,8895,'Private note',889501,NULL),(889606,889703,0,889501,8895,'Call Ada',889501,889502),
            (889607,889703,0,889501,8895,'Call Bo',889501,889501),(889608,889704,0,889503,8896,'Stocktake',889503,NULL);",
    )
    .execute(&db)
    .await
    .unwrap();
    let store = Store(db.clone());
    let worker = who(8895, WORKER);

    // Moving a task that the worker may edit.
    for (task, under) in [
        (889604, 889605),
        (889606, 889607),
        (889602, 889603),
        (889602, 889608),
    ] {
        let moved = store.move_under(worker, task, Some(under)).await;
        assert!(matches!(moved, Err(statuses::Error::Missing)), "{under}");
        assert_eq!(parent(&db, task).await, None);
    }
    store
        .move_under(worker, 889602, Some(889601))
        .await
        .unwrap();
    assert_eq!(parent(&db, 889602).await, Some(889601));
    store.move_under(worker, 889602, None).await.unwrap();
    let owner = who(8895, OWNER);
    store.move_under(owner, 889606, Some(889607)).await.unwrap();

    // Creating one.
    let create = |project_id: i64, under: i64| CreateTaskRequest {
        project_id,
        parent_task_id: Some(under),
        title: "New".into(),
        status: "todo".into(),
        priority: "none".into(),
        task_type: "task".into(),
        ..Default::default()
    };
    for (project, under) in [(889701, 889603), (889703, 889607), (889701, 889608)] {
        let made = store
            .insert_task(worker, 0, &create(project, under), vec![])
            .await;
        assert!(matches!(made, Err(fields::Error::Missing)), "{under}");
    }
    let new = store
        .insert_task(worker, 0, &create(889701, 889601), vec![])
        .await
        .unwrap()
        .0;
    assert_eq!(parent(&db, new).await, Some(889601));
    // A manager who can see both still learns the real reason.
    let across = store
        .insert_task(owner, 0, &create(889701, 889603), vec![])
        .await;
    assert!(matches!(across, Err(fields::Error::Invalid(_))));
    let abroad = store
        .insert_task(who(8896, OTHER_OWNER), 0, &create(889704, 889601), vec![])
        .await;
    assert!(matches!(abroad, Err(fields::Error::Missing)));
}
