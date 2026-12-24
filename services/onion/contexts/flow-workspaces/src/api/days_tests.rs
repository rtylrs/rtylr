use super::*;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use serde_json::Value;

const BUSINESS: i64 = 8871;
const OWNER: i64 = 887001;

fn owner() -> AuthUser {
    AuthUser {
        user_id: OWNER,
        business_id: BUSINESS,
        effective_access: Some(EffectiveAccess {
            business_id: BUSINESS,
            is_owner: true,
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

/// The status and the dates of the work days a list answered with.
async fn listed(response: Result<Response, Response>) -> (StatusCode, Vec<String>) {
    let response = response.unwrap_or_else(|failed| failed);
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let dates = body["work_days"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| d["date"].as_str().unwrap_or_default().to_string())
        .collect();
    (status, dates)
}

fn query(q: &str) -> RawQuery {
    RawQuery(Some(q.to_string()))
}

#[tokio::test]
async fn the_range_is_read_from_the_contract_names_and_the_old_ones() {
    let ok = |q: &str| days::bounds(Some(q), ContractChecks::default()).ok();
    let range = || Some(("2026-12-01".to_string(), "2026-12-31".to_string()));
    // What the generated Portal client sends (T-1328).
    assert_eq!(
        ok("from=2026-12-01&to=2026-12-31&page=1&limit=500"),
        range()
    );
    assert_eq!(ok("from_date=2026-12-01&to_date=2026-12-31"), range());
    assert_eq!(ok("from=&from_date=2026-12-01&to=2026-12-31"), range());
    // When both names carry a date, the contract name wins.
    assert_eq!(
        ok("from=2026-12-01&from_date=2025-01-01&to=2026-12-31&to_date=2025-01-31"),
        range()
    );
    let missing = days::bounds(Some("page=1&limit=500"), ContractChecks::default()).unwrap_err();
    assert_eq!(missing.status(), StatusCode::BAD_REQUEST);
    let bytes = axum::body::to_bytes(missing.into_body(), 1 << 16)
        .await
        .unwrap();
    let body = String::from_utf8_lossy(&bytes);
    assert!(body.contains("from is required"), "{body}");
    assert!(body.contains("to is required"), "{body}");
    assert!(!body.contains("from_date"), "{body}");
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn team_and_own_work_days_answer_the_query_the_portal_sends() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await.unwrap();
    let s = Arc::new(crate::tests::workspaces(&db));
    sqlx::raw_sql(
        "DELETE FROM flow_work_days WHERE business_id=8871;
        DELETE FROM user_provisioning_states WHERE user_id=887001;
        DELETE FROM users WHERE id=887001;
        DELETE FROM businesses WHERE id=8871;
        INSERT INTO businesses(id,name,owner_id) VALUES(8871,'Range coffee',887001);
        INSERT INTO users(id,email,full_name,password_hash) VALUES(887001,'887001@range.test','Owner One','x');
        INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES(887001,8871,'invitation','active');
        INSERT INTO flow_work_days(business_id,employee_id,date,timezone,logged_by) VALUES
            (8871,887001,'2026-12-10','UTC',887001),(8871,887001,'2026-11-10','UTC',887001);",
    )
    .execute(&db)
    .await
    .unwrap();

    // Team hours and Reports read the whole range 500 rows at a time.
    let portal = "from=2026-12-01&to=2026-12-31&page=1&limit=500";
    let team = days::team::<true>(State(s.clone()), Extension(owner()), query(portal)).await;
    assert_eq!(
        listed(team).await,
        (StatusCode::OK, vec!["2026-12-10".to_string()])
    );
    let own = days::range::<true>(State(s.clone()), Extension(owner()), query(portal)).await;
    assert_eq!(
        listed(own).await,
        (StatusCode::OK, vec!["2026-12-10".to_string()])
    );

    // A caller that still sends the old names keeps working.
    let old = "from_date=2026-11-01&to_date=2026-11-30&limit=500";
    let team = days::team::<true>(State(s.clone()), Extension(owner()), query(old)).await;
    assert_eq!(
        listed(team).await,
        (StatusCode::OK, vec!["2026-11-10".to_string()])
    );

    let none = days::team::<true>(State(s), Extension(owner()), query("limit=500")).await;
    assert_eq!(listed(none).await.0, StatusCode::BAD_REQUEST);
}
