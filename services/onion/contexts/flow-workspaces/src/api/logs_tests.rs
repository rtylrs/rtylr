use super::*;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use serde_json::Value;
use std::collections::HashMap;

fn person(user: i64, business: i64, is_owner: bool, is_admin: bool) -> AuthUser {
    AuthUser {
        user_id: user,
        business_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner,
            is_admin,
            apps: vec![EffectiveAppAccess {
                app_id: APP_FLOW.into(),
                licensed: true,
                has_access: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The status, and each entry's author name and initials by user id.
async fn authors(
    s: &Arc<Workspaces>,
    u: AuthUser,
    task: i64,
) -> (StatusCode, HashMap<String, (String, String)>) {
    let response = logs::list::<true>(State(s.clone()), Extension(u), Path(task.to_string()))
        .await
        .unwrap_or_else(|denied| denied);
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let mut out = HashMap::new();
    for log in body["time_logs"].as_array().into_iter().flatten() {
        // Empty strings are left out of the body.
        let text = |key: &str| log[key].as_str().unwrap_or_default().to_string();
        out.insert(
            text("user_id"),
            (text("actor_name"), text("actor_initials")),
        );
    }
    (status, out)
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn time_log_authors_are_named_from_the_callers_business_only() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await.unwrap();
    let s = Arc::new(crate::tests::workspaces(&db));
    // Business 8861 is owned by 886001; 8862 by 886006. 886005 left 8861 for 8862 after
    // logging time there, so 8861 must no longer name them.
    sqlx::raw_sql(
        "DELETE FROM flow_time_logs WHERE task_id IN (886200,886201);
        DELETE FROM flow_project_members WHERE project_id IN (886300,886301);
        DELETE FROM flow_tasks WHERE id IN (886200,886201);
        DELETE FROM flow_projects WHERE id IN (886300,886301);
        DELETE FROM authorization_business_members WHERE business_id IN (8861,8862);
        DELETE FROM user_provisioning_states WHERE user_id BETWEEN 886001 AND 886007;
        DELETE FROM users WHERE id BETWEEN 886001 AND 886007;
        DELETE FROM businesses WHERE id IN (8861,8862);
        INSERT INTO businesses(id,name,owner_id) VALUES(8861,'Time log coffee',886001),(8862,'Time log other',886006);
        INSERT INTO users(id,email,full_name,password_hash) VALUES
            (886001,'886001@timelog.test','Owner One','x'),(886002,'886002@timelog.test','Admin Two','x'),
            (886003,'886003@timelog.test','Rami Haddad','x'),(886004,'886004@timelog.test','Outside Four','x'),
            (886005,'886005@timelog.test','Sam Other','x'),(886006,'886006@timelog.test','Owner Six','x'),
            (886007,'886007@timelog.test',NULL,'x');
        INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES
            (886001,8861,'invitation','active'),(886002,8861,'invitation','active'),(886003,8861,'invitation','active'),
            (886004,8861,'invitation','active'),(886005,8862,'invitation','active'),(886006,8862,'invitation','active'),
            (886007,8861,'invitation','active');
        INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES
            (8861,886002,'admin','active'),(8861,886003,'member','active'),(8861,886004,'member','active'),
            (8861,886007,'member','active'),(8862,886005,'member','active');
        INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name,is_personal) VALUES
            (886300,0,886001,886001,8861,'Bar',0),(886301,0,886006,886006,8862,'Elsewhere',0);
        INSERT INTO flow_project_members(project_id,user_id,role) VALUES(886300,886003,'member'),(886301,886005,'member');
        INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id) VALUES
            (886200,886300,0,886001,8861,'Descale',886001),(886201,886301,0,886006,8862,'Stocktake',886006);
        INSERT INTO flow_time_logs(owner_id,business_id,task_id,user_id,duration_minutes,description,logged_at) VALUES
            (886003,8861,886200,886003,30,'Cleaned','2026-12-20 09:00:00'),
            (886005,8861,886200,886005,15,NULL,'2026-12-19 09:00:00'),
            (886007,8861,886200,886007,10,NULL,'2026-12-18 09:00:00'),
            (886005,8862,886201,886005,20,NULL,'2026-12-21 09:00:00');",
    )
    .execute(&db)
    .await
    .unwrap();
    let named = |rows: &[(&str, &str, &str)]| {
        rows.iter()
            .map(|(user, name, initials)| {
                (user.to_string(), (name.to_string(), initials.to_string()))
            })
            .collect::<HashMap<_, _>>()
    };
    let coffee = named(&[
        ("886003", "Rami Haddad", "RH"),
        ("886005", "", ""),
        ("886007", "886007@timelog.test", "8"),
    ]);
    for (label, caller) in [
        ("owner", person(886001, 8861, true, false)),
        ("admin", person(886002, 8861, false, true)),
        ("project member", person(886003, 8861, false, false)),
    ] {
        assert_eq!(
            authors(&s, caller, 886200).await,
            (StatusCode::OK, coffee.clone()),
            "{label}"
        );
    }
    let (status, rows) = authors(&s, person(886004, 8861, false, false), 886200).await;
    assert_eq!((status, rows.len()), (StatusCode::FORBIDDEN, 0), "outsider");
    // The other business names its own member, and neither business reads the other's task.
    assert_eq!(
        authors(&s, person(886006, 8862, true, false), 886201).await,
        (StatusCode::OK, named(&[("886005", "Sam Other", "SO")]))
    );
    let (status, _) = authors(&s, person(886006, 8862, true, false), 886200).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = authors(&s, person(886001, 8861, true, false), 886201).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
