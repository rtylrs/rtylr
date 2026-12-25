use super::follow_ups_tests::{person, read};
use super::*;
use axum::body::Body;
use serde_json::{json, Value};

/// Shared by 746101 and 746102.
const SHARED: i64 = 746111;
/// Private to 746101, in the same business.
const PRIVATE: i64 = 746112;
/// In business 7462, which 746102 owns.
const ELSEWHERE: i64 = 746113;
const VIEW: &[&str] = &["flow:projects:view"];

async fn workspaces() -> (sqlx::MySqlPool, Arc<Workspaces>) {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await.unwrap();
    sqlx::raw_sql(
        "DELETE FROM flow_project_view_settings WHERE business_id IN (7461,7462);
        DELETE FROM flow_project_members WHERE project_id BETWEEN 746111 AND 746113;
        DELETE FROM flow_statuses WHERE project_id BETWEEN 746111 AND 746113;
        DELETE FROM flow_projects WHERE id BETWEEN 746111 AND 746113;
        DELETE FROM authorization_business_members WHERE business_id IN (7461,7462);
        DELETE FROM user_provisioning_states WHERE user_id IN (746101,746102);
        DELETE FROM users WHERE id IN (746101,746102);
        DELETE FROM businesses WHERE id IN (7461,7462);
        INSERT INTO businesses(id,name,owner_id) VALUES(7461,'View settings one',746101),(7462,'View settings two',746102);
        INSERT INTO users(id,email,full_name,password_hash) VALUES
            (746101,'746101@gaps.test','Owner One','x'),(746102,'746102@gaps.test','Owner Two','x');
        INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES
            (746101,7461,'invitation','active'),(746102,7461,'invitation','active');
        INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES(7461,746102,'member','active');
        INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name,visibility) VALUES
            (746111,0,746101,746101,7461,'Shared','private'),(746112,0,746101,746101,7461,'Private','private'),
            (746113,0,746102,746102,7462,'Elsewhere','private');
        INSERT INTO flow_project_members(project_id,user_id,role) VALUES(746111,746102,'member');",
    )
    .execute(&db)
    .await
    .unwrap();
    (db.clone(), Arc::new(crate::tests::workspaces(&db)))
}

fn at(project: i64, view: &str) -> Path<(String, String)> {
    Path((project.to_string(), view.to_string()))
}

async fn load(s: &Arc<Workspaces>, u: &AuthUser, project: i64, view: &str) -> (StatusCode, Value) {
    let (state, user) = (State(s.clone()), Extension(u.clone()));
    read(view_settings::get(state, user, at(project, view)).await).await
}

async fn save(
    s: &Arc<Workspaces>,
    u: &AuthUser,
    project: i64,
    view: &str,
    settings: &str,
) -> (StatusCode, Value) {
    let (state, user) = (State(s.clone()), Extension(u.clone()));
    let body = Request::new(Body::from(json!({ "settings": settings }).to_string()));
    read(view_settings::save(state, user, at(project, view), body).await).await
}

async fn kept(s: &Arc<Workspaces>, u: &AuthUser, project: i64, view: &str) -> Option<String> {
    let (status, body) = load(s, u, project, view).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body.get("settings")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn view_settings_belong_to_one_person_business_project_and_view() {
    let (db, s) = workspaces().await;
    let one = person(7461, 746101, true, VIEW, &[]);
    let two = person(7461, 746102, false, VIEW, &[]);
    let two_elsewhere = person(7462, 746102, true, VIEW, &[]);
    let (first, second) = (r#"{"groupBy":"priority"}"#, r#"{"groupBy":"none"}"#);

    assert_eq!(kept(&s, &one, SHARED, "board").await, None);
    for settings in [first, second, second] {
        let (status, body) = save(&s, &one, SHARED, "board", settings).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            kept(&s, &one, SHARED, "board").await.as_deref(),
            Some(settings)
        );
    }
    // Nobody else, no other project and no other view sees it.
    assert_eq!(kept(&s, &two, SHARED, "board").await, None);
    assert_eq!(kept(&s, &one, PRIVATE, "board").await, None);
    assert_eq!(kept(&s, &one, SHARED, "list-columns").await, None);

    assert_eq!(
        save(&s, &two, SHARED, "board", first).await.0,
        StatusCode::OK
    );
    assert_eq!(
        save(&s, &two_elsewhere, ELSEWHERE, "board", second).await.0,
        StatusCode::OK
    );
    assert_eq!(
        kept(&s, &one, SHARED, "board").await.as_deref(),
        Some(second)
    );
    assert_eq!(
        kept(&s, &two, SHARED, "board").await.as_deref(),
        Some(first)
    );
    let rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_project_view_settings WHERE business_id IN (7461,7462)",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(rows, 3);

    // Purging a project takes its settings with it and leaves the rest.
    s.store.archive_project(7461, SHARED, false).await.unwrap();
    let caller = crate::domain::Caller::for_user(7461, &one);
    s.store.purge_project(caller, SHARED).await.unwrap();
    let left: Vec<i64> = sqlx::query_scalar(
        "SELECT project_id FROM flow_project_view_settings WHERE business_id IN (7461,7462)",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(left, [ELSEWHERE]);

    refuses_a_project_the_caller_cannot_open(&db, &s, &two, &two_elsewhere).await;
    refuses_a_bad_view_or_value(&db, &s, &one).await;
}

async fn rows(db: &sqlx::MySqlPool) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_project_view_settings WHERE business_id IN (7461,7462)",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

async fn refuses_a_project_the_caller_cannot_open(
    db: &sqlx::MySqlPool,
    s: &Arc<Workspaces>,
    two: &AuthUser,
    two_elsewhere: &AuthUser,
) {
    let before = rows(db).await;
    let missing = load(s, two, 889_499, "board").await;
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    // Private in this business, open only in the other one, and the other way round: the answer is
    // the one a project that does not exist gets.
    for (caller, project) in [(two, PRIVATE), (two, ELSEWHERE), (two_elsewhere, PRIVATE)] {
        assert_eq!(load(s, caller, project, "board").await, missing);
        assert_eq!(save(s, caller, project, "board", "{}").await, missing);
    }
    let no_work = person(7461, 746102, false, &[], &[]);
    assert_eq!(
        load(s, &no_work, PRIVATE, "board").await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(rows(db).await, before);
}

async fn refuses_a_bad_view_or_value(db: &sqlx::MySqlPool, s: &Arc<Workspaces>, one: &AuthUser) {
    let before = rows(db).await;
    let oversized = json!({ "a": "x".repeat(8192) }).to_string();
    for (view, settings) in [
        ("timeline", "{}"),
        ("board", oversized.as_str()),
        ("board", "[]"),
        ("board", "{nope"),
        ("board", ""),
    ] {
        let (status, body) = save(s, one, PRIVATE, view, settings).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{view}: {body}");
    }
    assert_eq!(
        load(s, one, PRIVATE, "timeline").await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(rows(db).await, before);
}
