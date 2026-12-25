use super::*;
use serde_json::{json, Value};

/// Businesses: 7471 owns the items, 7472 is the one people are in, 7473 is closed.
const OWNER: i64 = 747101;
/// Works in 7471 with the Flow viewer role, and in 7472.
const STAFF: i64 = 747102;
/// Works only in 7472.
const OUTSIDER: i64 = 747103;
/// Works in 7471 without Flow, and in 7472.
const NO_FLOW: i64 = 747104;
/// Left 7471, still on the project's list of members.
const FORMER: i64 = 747105;
const SHARED: i64 = 747111;
const PRIVATE: i64 = 747112;
const CLOSED: i64 = 747113;
const HERE: i64 = 747114;
const MISSING: i64 = 747119;

async fn workspaces() -> (sqlx::MySqlPool, Arc<Workspaces>) {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await.unwrap();
    sqlx::raw_sql(
        "DELETE FROM flow_tasks WHERE project_id BETWEEN 747111 AND 747119;
        DELETE FROM flow_project_members WHERE project_id BETWEEN 747111 AND 747119;
        DELETE FROM flow_projects WHERE id BETWEEN 747111 AND 747119;
        DELETE FROM authorization_license_assignments WHERE business_id BETWEEN 7471 AND 7473;
        DELETE FROM authorization_role_assignments WHERE business_id BETWEEN 7471 AND 7473;
        DELETE FROM authorization_business_members WHERE business_id BETWEEN 7471 AND 7473;
        DELETE FROM user_provisioning_states WHERE user_id BETWEEN 747101 AND 747105;
        DELETE FROM users WHERE id BETWEEN 747101 AND 747105;
        DELETE FROM businesses WHERE id BETWEEN 7471 AND 7473;
        INSERT INTO businesses(id,name,owner_id,is_active) VALUES
            (7471,'Items live here',747101,TRUE),(7472,'People are here',747101,TRUE),(7473,'Closed',747101,FALSE);
        INSERT INTO users(id,email,full_name,password_hash) VALUES
            (747101,'747101@gaps.test','Owner','x'),(747102,'747102@gaps.test','Staff','x'),
            (747103,'747103@gaps.test','Outsider','x'),(747104,'747104@gaps.test','No Flow','x'),
            (747105,'747105@gaps.test','Former','x');
        INSERT INTO user_provisioning_states(user_id,business_id,mode,state)
            SELECT id,7472,'invitation','active' FROM users WHERE id BETWEEN 747101 AND 747105;
        INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES
            (7471,747102,'member','active'),(7471,747104,'member','active'),(7471,747105,'member','suspended'),
            (7472,747102,'member','active'),(7472,747103,'member','active'),(7472,747104,'member','active'),(7472,747105,'member','active');
        INSERT INTO authorization_license_assignments(business_id,user_id,app_id,source,status)
            VALUES(7471,747102,'flow','explicit','active'),(7471,747105,'flow','explicit','active');
        INSERT INTO authorization_role_assignments(business_id,user_id,app_id,role_id,source,status)
            SELECT 7471,u.id,'flow',r.id,'explicit','active' FROM authorization_roles r JOIN users u ON u.id IN (747102,747105)
            WHERE r.business_id=0 AND r.role_key='flow.viewer';
        INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name,visibility) VALUES
            (747111,0,747101,747101,7471,'Shared','private'),(747112,0,747101,747101,7471,'Private','private'),
            (747113,0,747101,747101,7473,'In a closed business','private'),(747114,0,747101,747101,7472,'Here','private');
        INSERT INTO flow_project_members(project_id,user_id,role) VALUES
            (747111,747102,'viewer'),(747111,747104,'viewer'),(747111,747105,'viewer');
        INSERT INTO flow_tasks(id,workspace_id,project_id,owner_id,reporter_id,business_id,title,description) VALUES
            (747121,0,747111,747101,747101,7471,'On the shared board',''),(747122,0,747112,747101,747101,7471,'On the private board','');",
    )
    .execute(&db)
    .await
    .unwrap();
    (db.clone(), Arc::new(crate::tests::workspaces(&db)))
}

/// Somebody signed in to 7472, with the access the database gives them there.
async fn signed_in(s: &Workspaces, user_id: i64) -> AuthUser {
    AuthUser {
        user_id,
        business_id: 7472,
        effective_access: Some(s.identity.effective_access(7472, user_id).await.unwrap()),
        ..Default::default()
    }
}

async fn read(response: Result<Response, Response>) -> (StatusCode, Value) {
    let response = response.unwrap_or_else(|refused| refused);
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

async fn project(s: &Arc<Workspaces>, user: i64, id: i64) -> (StatusCode, Value) {
    let u = signed_in(s, user).await;
    read(elsewhere::project(State(s.clone()), Extension(u), Path(id.to_string())).await).await
}

async fn task(s: &Arc<Workspaces>, user: i64, id: i64) -> (StatusCode, Value) {
    let u = signed_in(s, user).await;
    read(elsewhere::task(State(s.clone()), Extension(u), Path(id.to_string())).await).await
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn only_someone_who_may_open_it_there_learns_where_an_item_is() {
    let (db, s) = workspaces().await;
    let found = json!({"business_id":"7471","business_name":"Items live here"});

    assert_eq!(
        project(&s, OWNER, PRIVATE).await,
        (StatusCode::OK, found.clone())
    );
    assert_eq!(
        project(&s, STAFF, SHARED).await,
        (StatusCode::OK, found.clone())
    );
    assert_eq!(
        task(&s, STAFF, 747121).await,
        (StatusCode::OK, found.clone())
    );

    // Everybody else gets, to the byte, what a project that never existed gives.
    let missing = project(&s, OWNER, MISSING).await;
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    for (user, id, why) in [
        (STAFF, PRIVATE, "in the business, not on the project"),
        (OUTSIDER, SHARED, "not in the business"),
        (NO_FLOW, SHARED, "in the business without Flow"),
        (FORMER, SHARED, "no longer in the business"),
        (OWNER, CLOSED, "a closed business"),
        (OWNER, HERE, "already in the active business"),
    ] {
        assert_eq!(project(&s, user, id).await, missing, "{why}");
    }
    let missing = task(&s, OWNER, MISSING).await;
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    assert_eq!(task(&s, STAFF, 747122).await, missing);
    assert_eq!(task(&s, OUTSIDER, 747121).await, missing);

    // An app acts in the one business it was let into, whoever it acts for.
    let app = AuthUser {
        oauth_client_id: "app".into(),
        oauth_scopes: vec!["flow:read".into()],
        ..signed_in(&s, OWNER).await
    };
    let asked =
        elsewhere::project(State(s.clone()), Extension(app), Path(SHARED.to_string())).await;
    assert_eq!(read(asked).await, project(&s, OWNER, MISSING).await);

    // A deleted project is gone for its owner too.
    sqlx::query("DELETE FROM flow_projects WHERE id=?")
        .bind(PRIVATE)
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(
        project(&s, OWNER, PRIVATE).await,
        project(&s, OWNER, MISSING).await
    );
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_project_closed_to_the_caller_reads_like_one_that_does_not_exist() {
    let (db, s) = workspaces().await;
    let role = "INSERT INTO authorization_role_assignments(business_id,user_id,app_id,role_id,source,status)
        SELECT 7472,747102,'flow',id,'explicit','active' FROM authorization_roles WHERE business_id=0 AND role_key='flow.viewer'";
    sqlx::query(role).execute(&db).await.unwrap();
    sqlx::query("INSERT INTO authorization_license_assignments(business_id,user_id,app_id,source,status) VALUES(7472,747102,'flow','explicit','active')")
        .execute(&db).await.unwrap();
    let u = signed_in(&s, STAFF).await;
    let open = |id: i64| {
        let (state, user) = (State(s.clone()), Extension(u.clone()));
        async move { read(projects::detail(state, user, Path(id.to_string())).await).await }
    };
    let missing = open(MISSING).await;
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    assert_eq!(open(HERE).await, missing);
    assert_eq!(open(SHARED).await, missing);
}
