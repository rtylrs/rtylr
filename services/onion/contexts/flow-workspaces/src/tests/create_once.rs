use super::workspaces;
use crate::{api::task_create, application::Workspaces};
use axum::{
    body::Body,
    extract::{Request, State},
    http::StatusCode,
    Extension,
};
use onion_platform::{
    auth::AuthUser,
    authorization::{EffectiveAccess, EffectiveAppAccess, Scope},
};
use serde_json::{json, Value};
use sqlx::MySqlPool;
use std::{collections::HashMap, sync::Arc};

const ONE: i64 = 8831;
const TWO: i64 = 8832;
const OWNER: i64 = 883001;
const ADMIN: i64 = 883002;
const CREATOR: i64 = 883003;
const VIEWER: i64 = 883004;
const OTHER_OWNER: i64 = 883011;

/// Two businesses, each with one project. In the first, the admin and both
/// members belong to the project; only CREATOR may create tasks.
async fn seed(db: &MySqlPool) -> (i64, i64) {
    sqlx::raw_sql("DELETE a FROM flow_task_activity a JOIN flow_tasks t ON t.id=a.task_id WHERE t.business_id IN (8831,8832);
        DELETE FROM flow_task_client_keys WHERE business_id IN (8831,8832);
        DELETE FROM flow_tasks WHERE business_id IN (8831,8832);
        DELETE FROM flow_statuses WHERE business_id IN (8831,8832);
        DELETE m FROM flow_project_members m JOIN flow_projects p ON p.id=m.project_id WHERE p.business_id IN (8831,8832);
        DELETE FROM flow_projects WHERE business_id IN (8831,8832);
        DELETE FROM hub_notifications WHERE business_id IN (8831,8832);
        DELETE FROM hub_notification_follows WHERE business_id IN (8831,8832);
        DELETE FROM authorization_business_members WHERE business_id IN (8831,8832);
        DELETE FROM user_provisioning_states WHERE user_id IN (883001,883002,883003,883004,883011);
        DELETE FROM users WHERE id IN (883001,883002,883003,883004,883011);
        DELETE FROM businesses WHERE id IN (8831,8832);
        INSERT INTO businesses(id,name,owner_id) VALUES(8831,'Once',883001),(8832,'Elsewhere',883011);
        INSERT INTO users(id,email,full_name,password_hash) VALUES(883001,'1@once.test','Owner One','x'),(883002,'2@once.test','Admin Two','x'),
            (883003,'3@once.test','Creator Three','x'),(883004,'4@once.test','Viewer Four','x'),(883011,'11@once.test','Owner Eleven','x');
        INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES(883002,8831,'invitation','active'),(883003,8831,'invitation','active'),(883004,8831,'invitation','active');
        INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES(8831,883002,'admin','active'),(8831,883003,'member','active'),(8831,883004,'member','active');")
        .execute(db).await.unwrap();
    let mut projects = vec![];
    for (business, owner) in [(ONE, OWNER), (TWO, OTHER_OWNER)] {
        let id = sqlx::query("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,color,created_by) VALUES(0,?,?,'Board','#4583C4',?)")
            .bind(owner).bind(business).bind(owner).execute(db).await.unwrap().last_insert_id() as i64;
        sqlx::query("INSERT INTO flow_statuses(business_id,project_id,name,bucket,legacy_status,color,sort_order,created_by) VALUES(?,?,'To do','backlog','todo','#fff',1,?)")
            .bind(business).bind(id).bind(owner).execute(db).await.unwrap();
        projects.push(id);
    }
    sqlx::query("INSERT INTO flow_project_members(project_id,user_id,role) VALUES(?,883002,'member'),(?,883003,'member'),(?,883004,'member')")
        .bind(projects[0]).bind(projects[0]).bind(projects[0]).execute(db).await.unwrap();
    (projects[0], projects[1])
}

fn person(business: i64, id: i64, owner: bool, admin: bool, permissions: &[&str]) -> AuthUser {
    let scope = Scope {
        scope_type: "business".into(),
        id: business.to_string(),
    };
    AuthUser {
        user_id: id,
        business_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner: owner,
            is_admin: admin,
            apps: vec![EffectiveAppAccess {
                app_id: "flow".into(),
                licensed: true,
                has_access: true,
                permissions: permissions.iter().map(|p| p.to_string()).collect(),
                permission_scopes: permissions
                    .iter()
                    .map(|p| (p.to_string(), vec![scope.clone()]))
                    .collect::<HashMap<_, _>>(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Posts a new task the way the New task dialog does, and returns the status
/// and the new task's ID.
async fn post(s: &Arc<Workspaces>, u: &AuthUser, project: i64, key: &str) -> (StatusCode, i64) {
    let body =
        json!({"project_id": project.to_string(), "title": "Order beans", "client_key": key});
    send(s, u, body).await
}

/// Posts a new task the way a client older than the client key does.
async fn post_without_key(s: &Arc<Workspaces>, u: &AuthUser, project: i64) -> (StatusCode, i64) {
    send(
        s,
        u,
        json!({"project_id": project.to_string(), "title": "Order beans"}),
    )
    .await
}

async fn send(s: &Arc<Workspaces>, u: &AuthUser, body: Value) -> (StatusCode, i64) {
    let req = Request::builder()
        .method("POST")
        .uri("/flow/task/v2/tasks")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = match task_create::create(State(s.clone()), Extension(u.clone()), req).await {
        Ok(r) | Err(r) => r,
    };
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let id = match &body["task"]["id"] {
        Value::String(v) => v.parse().unwrap(),
        Value::Number(v) => v.as_i64().unwrap(),
        _ => 0,
    };
    (status, id)
}

async fn tasks(db: &MySqlPool, business: i64) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM flow_tasks WHERE business_id=?")
        .bind(business)
        .fetch_one(db)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_repeated_create_returns_the_task_the_first_one_made() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    let (project, other) = seed(&db).await;
    let s = Arc::new(workspaces(&db));
    let owner = person(ONE, OWNER, true, false, &[]);

    let (status, first) = post(&s, &owner, project, "submit-1").await;
    assert_eq!(status, StatusCode::OK);
    let (status, again) = post(&s, &owner, project, "submit-1").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again, first, "the repeat answers with the first task");
    assert_eq!(tasks(&db, ONE).await, 1);
    let history: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_task_activity WHERE task_id=? AND action='created_task'",
    )
    .bind(first)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(history, 1, "the repeat writes no second history line");

    // Sent twice at once, as a double click or a retried request can.
    let (a, b) = tokio::join!(
        post(&s, &owner, project, "submit-2"),
        post(&s, &owner, project, "submit-2")
    );
    assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK));
    assert_eq!(a.1, b.1);
    assert_eq!(tasks(&db, ONE).await, 2);

    // Different keys, and no key at all, are separate tasks.
    assert_ne!(post(&s, &owner, project, "submit-3").await.1, first);
    assert_eq!(tasks(&db, ONE).await, 3);
    post(&s, &owner, project, "").await;
    post(&s, &owner, project, "").await;
    assert_eq!(tasks(&db, ONE).await, 5);
    let keys: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM flow_task_client_keys WHERE business_id=?")
            .bind(ONE)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(keys, 3, "only keyed creates store a key");

    // A client that predates the key leaves it out and still creates each time.
    let (status, older) = post_without_key(&s, &owner, project).await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(older, 0);
    assert_ne!(post_without_key(&s, &owner, project).await.1, older);
    assert_eq!(tasks(&db, ONE).await, 7);

    // Another business may use the same key for its own task.
    let elsewhere = person(TWO, OTHER_OWNER, true, false, &[]);
    let (status, theirs) = post(&s, &elsewhere, other, "submit-1").await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(theirs, first);
    assert_eq!(tasks(&db, TWO).await, 1);
    assert_eq!(tasks(&db, ONE).await, 7);

    // Someone else's key in the same business does not hand over their task.
    let admin = person(ONE, ADMIN, false, true, &[]);
    let (status, id) = post(&s, &admin, project, "submit-1").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(id, 0);
    assert_eq!(tasks(&db, ONE).await, 7);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn only_people_who_may_create_tasks_can_send_a_keyed_create() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    let (project, _) = seed(&db).await;
    let s = Arc::new(workspaces(&db));
    let view = ["flow:tasks:view", "flow:projects:view"];
    for (u, allowed) in [
        (person(ONE, OWNER, true, false, &[]), true),
        (person(ONE, ADMIN, false, true, &[]), true),
        (
            person(
                ONE,
                CREATOR,
                false,
                false,
                &[&view[..], &["flow:tasks:create"]].concat(),
            ),
            true,
        ),
        (person(ONE, VIEWER, false, false, &view), false),
    ] {
        let before = tasks(&db, ONE).await;
        let key = format!("role-{}", u.user_id);
        let (status, id) = post(&s, &u, project, &key).await;
        if allowed {
            assert_eq!(status, StatusCode::OK, "user {}", u.user_id);
            assert_eq!(post(&s, &u, project, &key).await, (StatusCode::OK, id));
            assert_eq!(tasks(&db, ONE).await, before + 1, "user {}", u.user_id);
        } else {
            assert_eq!(status, StatusCode::FORBIDDEN, "user {}", u.user_id);
            assert_eq!(tasks(&db, ONE).await, before);
        }
    }
}

async fn keys(db: &MySqlPool, key: &str) -> Vec<i64> {
    sqlx::query_scalar(
        "SELECT task_id FROM flow_task_client_keys WHERE business_id=? AND client_key=?",
    )
    .bind(ONE)
    .bind(key)
    .fetch_all(db)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_key_is_free_again_once_its_task_is_deleted_or_purged() {
    use crate::domain::Caller;
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    let (project, _) = seed(&db).await;
    let s = Arc::new(workspaces(&db));
    let owner = person(ONE, OWNER, true, false, &[]);

    // Deleting the task removes its key, so resending that submit makes a new task.
    let (_, first) = post(&s, &owner, project, "gone-1").await;
    assert_eq!(keys(&db, "gone-1").await, vec![first]);
    s.store.delete_task(ONE, first).await.unwrap();
    assert!(
        keys(&db, "gone-1").await.is_empty(),
        "delete removes the key"
    );
    let (status, again) = post(&s, &owner, project, "gone-1").await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(again, 0);
    assert_ne!(again, first);
    assert_eq!(keys(&db, "gone-1").await, vec![again]);

    // A key left behind by a task deleted before this cleanup is taken over.
    sqlx::query("INSERT INTO flow_task_client_keys(business_id,client_key,task_id) VALUES(?,'orphan-1',999999999)")
        .bind(ONE).execute(&db).await.unwrap();
    let (status, adopted) = post(&s, &owner, project, "orphan-1").await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(adopted, 0);
    assert_eq!(keys(&db, "orphan-1").await, vec![adopted]);

    // Purging the project removes the keys of all its tasks.
    sqlx::query("UPDATE flow_projects SET archived_at=NOW() WHERE id=?")
        .bind(project)
        .execute(&db)
        .await
        .unwrap();
    let c = Caller {
        business: ONE,
        user: OWNER,
        admin: false,
        team: false,
    };
    s.store.purge_project(c, project).await.unwrap();
    let left: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM flow_task_client_keys WHERE business_id=?")
            .bind(ONE)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(left, 0, "purge removes the keys of the project's tasks");
}
