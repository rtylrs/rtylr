use super::*;
use crate::application::TerminalRepository;
use crate::infrastructure::SqlxTerminalRepository;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
use onion_platform::tenant::TenantResolver;

struct SameBusiness;

#[async_trait::async_trait]
impl TenantResolver for SameBusiness {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

const CASHIER: &[&str] = &["pos:orders:view", "pos:orders:create"];
const TERMINALS: &[&str] = &["pos:orders:view", "pos:terminals:manage"];
const POS_ADMIN: &[&str] = &[
    "pos:orders:view",
    "pos:terminals:manage",
    "pos:employees:manage",
];

/// `scope` limits every grant to one location; `None` grants them business wide.
fn person(user_id: i64, business_id: i64, grants: &[&str], scope: Option<&str>) -> AuthUser {
    let scopes = || {
        scope
            .map(|id| {
                vec![Scope {
                    scope_type: "pos_location".into(),
                    id: id.into(),
                }]
            })
            .unwrap_or_default()
    };
    AuthUser {
        user_id,
        business_id,
        effective_access: Some(EffectiveAccess {
            apps: vec![EffectiveAppAccess {
                app_id: APP_POS.into(),
                licensed: true,
                has_access: true,
                permissions: grants.iter().map(|grant| grant.to_string()).collect(),
                permission_scopes: grants
                    .iter()
                    .map(|grant| (grant.to_string(), scopes()))
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn owner() -> AuthUser {
    let mut user = person(1, 1, &[], None);
    user.effective_access.as_mut().unwrap().is_owner = true;
    user
}

async fn body(response: Response) -> (StatusCode, serde_json::Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

fn json_request(value: serde_json::Value) -> Request {
    Request::builder()
        .body(axum::body::Body::from(value.to_string()))
        .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn terminals_follow_the_members_locations() -> sqlx::Result<()> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    for table in [
        "pos_locations",
        "pos_member_locations",
        "pos_terminals",
        "pos_audit_log",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE fixture LIKE {table}; ALTER TABLE fixture RENAME TO {table};"
        )))
        .execute(&pool)
        .await?;
    }
    // Business 1 has Mar Mikhael (4) and Hamra (5); business 2 has 9.
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name) VALUES
           (4,1,1,'Mar Mikhael'),(5,1,1,'Hamra'),(9,30,2,'Elsewhere');
         INSERT INTO pos_terminals(id,business_id,branch_id,name) VALUES
           (41,1,4,'Till A'),(51,1,5,'Till B'),(91,2,9,'Other till');
         INSERT INTO pos_member_locations(business_id,user_id,location_id) VALUES
           (1,7,4),(1,8,4),(1,10,4),(2,12,9),(2,16,9)",
    )
    .execute(&pool)
    .await?;
    let service = Arc::new(TerminalsService::new(
        Arc::new(SqlxTerminalRepository::new(pool.clone())),
        Arc::new(SameBusiness),
    ));
    let names = |user: AuthUser| {
        let service = service.clone();
        async move {
            let (status, payload) =
                body(list_terminals(State(service), Extension(user)).await).await;
            assert_eq!(status, StatusCode::OK);
            payload["terminals"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|terminal| terminal["name"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        }
    };
    let create = |user: AuthUser, location: i64| {
        let service = service.clone();
        async move {
            let request = json_request(serde_json::json!({
                "branch_id": location.to_string(),
                "name": format!("New till {location}"),
                "device_id": "device",
            }));
            body(create_terminal(State(service), Extension(user), request).await).await
        }
    };
    let update = |user: AuthUser, terminal: i64, location: i64| {
        let service = service.clone();
        async move {
            let request = json_request(serde_json::json!({
                "branch_id": location.to_string(),
                "name": "Renamed",
                "device_id": "device",
                "is_active": true,
            }));
            body(
                update_terminal(
                    State(service),
                    Extension(user),
                    Path(terminal.to_string()),
                    request,
                )
                .await,
            )
            .await
        }
    };
    let not_assigned = |(status, payload): (StatusCode, serde_json::Value)| {
        status == StatusCode::FORBIDDEN && payload["code"] == "POS_NOT_ASSIGNED_TO_LOCATION"
    };
    let denied = |(status, payload): (StatusCode, serde_json::Value)| {
        status == StatusCode::FORBIDDEN && payload["code"] != "POS_NOT_ASSIGNED_TO_LOCATION"
    };

    // The list.
    let both = ["Till A", "Till B"];
    assert_eq!(names(owner()).await, both);
    assert_eq!(names(person(7, 1, CASHIER, None)).await, ["Till A"]);
    assert_eq!(names(person(8, 1, TERMINALS, None)).await, ["Till A"]);
    // No assignment in business 1 yet: every location there.
    assert_eq!(names(person(16, 1, CASHIER, None)).await, both);
    // Business wide POS Admins run every location, whatever Team says.
    assert_eq!(names(person(10, 1, POS_ADMIN, None)).await, both);
    // The role scope limits the list even without assignments, and for POS Admins.
    assert_eq!(names(person(20, 1, CASHIER, Some("5"))).await, ["Till B"]);
    assert_eq!(
        names(person(7, 1, CASHIER, Some("5"))).await,
        Vec::<String>::new()
    );
    assert_eq!(
        names(person(20, 1, CASHIER, Some("not a location"))).await,
        Vec::<String>::new()
    );
    assert_eq!(names(person(12, 2, CASHIER, None)).await, ["Other till"]);

    // Registering.
    assert!(denied(create(person(7, 1, CASHIER, None), 4).await));
    assert_eq!(
        create(person(8, 1, TERMINALS, None), 4).await.0,
        StatusCode::OK
    );
    assert!(not_assigned(create(person(8, 1, TERMINALS, None), 5).await));
    assert_eq!(
        create(person(8, 1, TERMINALS, None), 9).await.0,
        StatusCode::NOT_FOUND
    );
    assert!(denied(create(person(20, 1, TERMINALS, Some("5")), 4).await));
    assert_eq!(
        create(person(20, 1, TERMINALS, Some("5")), 5).await.0,
        StatusCode::OK
    );
    assert_eq!(
        create(person(10, 1, POS_ADMIN, None), 5).await.0,
        StatusCode::OK
    );
    assert_eq!(create(owner(), 5).await.0, StatusCode::OK);

    // Editing: allowed at the terminal's location and at the one it moves to.
    assert!(not_assigned(
        update(person(8, 1, TERMINALS, None), 41, 5).await
    ));
    assert!(not_assigned(
        update(person(8, 1, TERMINALS, None), 51, 4).await
    ));
    assert!(not_assigned(
        update(person(8, 1, TERMINALS, None), 51, 5).await
    ));
    assert!(denied(
        update(person(20, 1, TERMINALS, Some("5")), 51, 4).await
    ));
    assert_eq!(
        update(person(8, 1, TERMINALS, None), 41, 4).await.0,
        StatusCode::OK
    );
    assert_eq!(
        update(person(8, 1, TERMINALS, None), 91, 4).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        update(person(10, 1, POS_ADMIN, None), 41, 5).await.0,
        StatusCode::OK
    );
    let moved: Vec<(i64, String)> =
        sqlx::query_as("SELECT CAST(branch_id AS SIGNED), name FROM pos_terminals WHERE id = 41")
            .fetch_all(&pool)
            .await?;
    assert_eq!(moved, [(5, "Renamed".to_string())]);
    let other: Vec<(i64, String)> = sqlx::query_as(
        "SELECT CAST(branch_id AS SIGNED), name FROM pos_terminals WHERE business_id = 2",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(other, [(9, "Other till".to_string())]);

    // An edit checked against the terminal's old location does not land after it moved,
    // and History does not say it did.
    let lines = || {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM pos_audit_log WHERE entity_id = 41")
            .fetch_one(&pool)
    };
    // The move from 4 to 5 above: gone from one, added at the other.
    assert_eq!(lines().await?, 2);
    let stale = SqlxTerminalRepository::new(pool.clone())
        .update(&TerminalUpdateInput {
            id: 41,
            business_id: 1,
            account: 8,
            branch_id: 4,
            name: "Stale".into(),
            device_id: None,
            is_active: true,
            expected_branch_id: Some(4),
        })
        .await;
    assert_eq!(stale, Err(TerminalError::TerminalMoved));
    let unchanged: (i64, String) =
        sqlx::query_as("SELECT CAST(branch_id AS SIGNED), name FROM pos_terminals WHERE id = 41")
            .fetch_one(&pool)
            .await?;
    assert_eq!(unchanged, (5, "Renamed".to_string()));
    assert_eq!(lines().await?, 2);

    // Heartbeats are unchanged: they need terminal management, not an assignment.
    let beat = |user: AuthUser, terminal: i64| {
        let service = service.clone();
        async move {
            let request = json_request(serde_json::json!({"terminal_id": terminal.to_string()}));
            body(heartbeat_terminal(State(service), Extension(user), request).await)
                .await
                .0
        }
    };
    assert_eq!(
        beat(person(8, 1, TERMINALS, None), 51).await,
        StatusCode::OK
    );
    assert_eq!(
        beat(person(7, 1, CASHIER, None), 51).await,
        StatusCode::FORBIDDEN
    );
    Ok(())
}
