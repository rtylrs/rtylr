//! Reads must not slow down because of rows that have nothing to do with them.
use crate::infrastructure::Store;
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};
use std::collections::BTreeSet;

/// One connection, because MySQL counts the rows read by each connection.
async fn database() -> MySqlPool {
    MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL"))
        .await
        .unwrap()
}

async fn rows_read(db: &MySqlPool) -> u64 {
    sqlx::query_as::<_, (String, String)>("SHOW SESSION STATUS LIKE 'Handler_read%'")
        .fetch_all(db)
        .await
        .unwrap()
        .iter()
        .map(|(_, count)| count.parse::<u64>().unwrap())
        .sum()
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn project_lists_do_not_read_other_businesses_tasks() {
    let db = database().await;
    let clean = "DELETE FROM flow_tasks WHERE business_id IN (8812,8813); DELETE FROM flow_statuses WHERE business_id IN (8812,8813);
        DELETE FROM flow_projects WHERE business_id IN (8812,8813);";
    sqlx::raw_sql(clean).execute(&db).await.unwrap();
    // 40 public projects with three tasks each, next to a business with 6,000 tasks. Most of the
    // tasks are subtasks, which makes the ones without a parent look rare to MySQL.
    sqlx::raw_sql(
        "SET SESSION cte_max_recursion_depth=10000;
         INSERT INTO flow_projects(id,workspace_id,owner_id,business_id,name,visibility,status,created_by)
            WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<40)
            SELECT 88120000+i,0,1,8812,CONCAT('P',i),'public','active',881201 FROM n;
         INSERT INTO flow_projects(id,workspace_id,owner_id,business_id,name,visibility,status,created_by) VALUES(88130001,0,1,8813,'Other','private','active',1);
         INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id,status)
            WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<119)
            SELECT 881200000+i,88120001+(i MOD 40),0,1,8812,'T',1,IF(i<40,'done','todo') FROM n;
         INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id,status)
            WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<5999)
            SELECT 881300000+i,88130001,0,1,8813,'T',1,'todo' FROM n;
         INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,status,parent_task_id)
            SELECT 88130001,0,1,8813,'S',1,'todo',id FROM flow_tasks WHERE business_id=8813;
         ANALYZE TABLE flow_projects,flow_tasks,flow_statuses;",
    )
    .execute(&db)
    .await
    .unwrap();
    let store = Store(db.clone());

    let start = rows_read(&db).await;
    let roadmap = onion_flow_insights::infrastructure::Reader(&db)
        .public_roadmap(8812)
        .await
        .unwrap();
    let roadmap_rows = rows_read(&db).await - start;
    assert_eq!(roadmap.len(), 40);
    assert!(roadmap.iter().all(|p| (p.total, p.done) == (3, 1)));

    let start = rows_read(&db).await;
    let profile = store.public_projects(8812, 881_201).await.unwrap();
    let profile_rows = rows_read(&db).await - start;
    assert_eq!(profile.len(), 24);
    assert!(profile
        .iter()
        .all(|p| (p.task_count, p.completed_count) == (3, 1)));
    // MySQL may pick any index, so the one it used to pick wrongly must be cheap as well.
    let start = rows_read(&db).await;
    let top_level: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_projects p JOIN flow_tasks t FORCE INDEX (idx_flow_tasks_parent)
            ON t.project_id=p.id AND t.parent_task_id IS NULL WHERE p.business_id=8812",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let forced = rows_read(&db).await - start;
    assert_eq!(top_level, 120);
    assert!(forced < 2_000, "read {forced} rows for 120 tasks");
    assert!(
        roadmap_rows < 2_000 && profile_rows < 2_000,
        "read {roadmap_rows} and {profile_rows} rows for 120 tasks"
    );
    sqlx::raw_sql(clean).execute(&db).await.unwrap();
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn team_managers_hold_the_role_directly_by_inheritance_or_by_group() {
    let db = database().await;
    let clean = "DELETE FROM authorization_role_assignments WHERE business_id=8814; DELETE FROM user_group_members WHERE business_id=8814;
        DELETE FROM user_groups WHERE business_id=8814; DELETE FROM authorization_role_permissions WHERE role_id BETWEEN 881401 AND 881404;
        DELETE FROM authorization_roles WHERE id BETWEEN 881401 AND 881404; DELETE FROM authorization_business_members WHERE business_id=8814;
        DELETE FROM businesses WHERE id=8814; DELETE FROM users WHERE id BETWEEN 8814000 AND 8815999;";
    sqlx::raw_sql(clean).execute(&db).await.unwrap();
    sqlx::raw_sql(
        "SET SESSION cte_max_recursion_depth=10000;
         INSERT INTO users(id,email,full_name,password_hash)
            WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<1999)
            SELECT 8814000+i,CONCAT(i,'@managers.test'),'M','x' FROM n;
         INSERT INTO businesses(id,name,owner_id) VALUES(8814,'Managers',8814000);
         INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES
            (8814,8814001,'admin','active'),(8814,8814002,'admin','suspended');
         INSERT INTO authorization_roles(id,business_id,app_id,role_key,display_name,parent_role_id) VALUES
            (881401,8814,'flow','lead','Lead',NULL),(881402,8814,'flow','senior','Senior',881401),(881403,8814,'flow','plain','Plain',NULL);
         INSERT INTO authorization_role_permissions(role_id,permission_key) VALUES(881401,'flow:team:manage');
         INSERT INTO user_groups(id,business_id,name) VALUES(881401,8814,'Leads'),(881402,8814,'Others');
         INSERT INTO user_group_members(group_id,user_id,business_id) VALUES(881401,8814008,8814),(881402,8814009,8814);
         INSERT INTO authorization_role_assignments(business_id,user_id,group_id,app_id,role_id,status) VALUES
            (8814,8814003,NULL,'flow',881401,'active'),(8814,8814004,NULL,'flow',881402,'active'),
            (8814,8814005,NULL,'flow',881401,'revoked'),(8814,8814006,NULL,'flow',881403,'active'),
            (8814,NULL,881401,'flow',881402,'active'),(8814,NULL,881402,'flow',881403,'active');
         INSERT INTO authorization_role_assignments(business_id,user_id,app_id,role_id,status)
            SELECT 8814,id,'flow',881403,'pending' FROM users WHERE id BETWEEN 8814100 AND 8815999;
         ANALYZE TABLE authorization_role_assignments,user_group_members,authorization_roles;",
    )
    .execute(&db)
    .await
    .unwrap();
    let store = Store(db.clone());
    let people: BTreeSet<i64> = (8_814_000..8_814_050).collect();
    let start = rows_read(&db).await;
    let mut found = store.possible_team_managers(8814, &people).await.unwrap();
    let rows = rows_read(&db).await - start;
    found.sort_unstable();
    // The owner, an active admin, a role that grants it, one that inherits it, and a group's role.
    let expected = [(0, true), (1, true), (3, false), (4, false), (8, false)];
    assert_eq!(found, expected.map(|(n, always)| (8_814_000 + n, always)));
    assert!(rows < 5_000, "read {rows} rows for 50 people");
    sqlx::raw_sql(clean).execute(&db).await.unwrap();
}
