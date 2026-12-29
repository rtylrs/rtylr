use super::*;
use axum::http::Method;
use onion_platform::feature_access::feature_permission_for_request;
use serde_json::{json, Value};
use sqlx::MySqlPool;

mod confirmation;

#[test]
fn only_exact_cash_link_posts_use_the_register_device_gate() {
    let route = "/pos/cash/v1/legacy-links";
    assert_eq!(
        feature_permission_for_request(&Method::POST, route),
        Some((APP_POS, "pos:orders:view"))
    );
    let review = "/pos/cash/v1/legacy-links/review";
    assert_eq!(
        feature_permission_for_request(&Method::POST, review),
        Some((APP_POS, "pos:orders:view"))
    );
    assert_eq!(
        feature_permission_for_request(&Method::POST, confirmation::ROUTE),
        Some((APP_POS, "pos:orders:view"))
    );
    for (method, path) in [
        (Method::GET, confirmation::ROUTE),
        (Method::PATCH, confirmation::ROUTE),
        (Method::POST, "/pos/cash/v1/legacy-links/confirm/"),
        (Method::POST, "/pos/cash/v1/legacy-links/confirm/other"),
        (Method::GET, review),
        (Method::PUT, review),
        (Method::POST, "/pos/cash/v1/legacy-links/review/"),
        (Method::POST, "/pos/cash/v1/legacy-links/review/other"),
        (Method::GET, route),
        (Method::POST, "/pos/cash/v1/legacy-links/"),
        (Method::POST, "/pos/cash/v1/legacy-links/other"),
        (Method::POST, "/pos/cash/v1/LEGACY-LINKS"),
        (Method::GET, "/pos/cash/v1/movements"),
    ] {
        assert_eq!(
            feature_permission_for_request(&method, path),
            Some((APP_POS, "pos:cash:view"))
        );
    }
}

struct Manager(AuthUser);

#[async_trait::async_trait]
impl onion_pos_orders::application::resume::EmployeeAccess for Manager {
    async fn load_employee(&self, business: i64, user: i64) -> Option<AuthUser> {
        (self.0.business_id == business && self.0.user_id == user).then(|| self.0.clone())
    }
}

pub(super) fn service(pool: &MySqlPool, mut manager: AuthUser) -> Arc<Register> {
    manager.user_id = 9;
    let mut service = register(pool.clone());
    Arc::get_mut(&mut service).unwrap().gate =
        Arc::new(Gate::new("fixture", Arc::new(Manager(manager))));
    service
}

fn request(service: &Register) -> Value {
    json!({"business_id":"1","branch_id":"2","terminal_id":"12","session_id":"22",
        "movement_id":"31","queue_id":"cm_a","type":"drop","amount":"1.257",
        "currency":"KWD","reason":"Deposit","evidence":"Shift slip 43",
        "operator_token":service.gate.issue(1,2,9,19,7).unwrap().0})
}

async fn send(
    service: &Arc<Register>,
    device: AuthUser,
    input: &Value,
) -> Result<Value, StatusCode> {
    let request = Request::new(axum::body::Body::from(input.to_string()));
    let response = link_legacy(State(service.clone()), Extension(device), request)
        .await
        .map_err(|e| e.status())?;
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    Ok(serde_json::from_slice(&bytes).unwrap())
}

pub(super) async fn manager_roster(pool: &MySqlPool) -> sqlx::Result<()> {
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE fixture LIKE pos_users;
        ALTER TABLE fixture RENAME TO pos_users;
        INSERT INTO pos_users(id,owner_id,business_id,user_id,location_id,name) VALUES
          (19,7,1,9,2,'Supervisor'),(20,8,2,9,4,'South'),(21,7,1,9,3,'Mall');
        CREATE TEMPORARY TABLE team LIKE pos_member_locations;
        ALTER TABLE team RENAME TO pos_member_locations;
        INSERT INTO pos_member_locations(business_id,user_id,location_id) VALUES (1,9,2),(2,9,4),(1,9,3);",
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn fixtures() -> sqlx::Result<MySqlPool> {
    let pool = migrated_pool().await?;
    manager_roster(&pool).await?;
    sqlx::raw_sql(
        "UPDATE pos_sessions SET terminal_id=12,status='closed' WHERE business_id=1 AND id=22;
        INSERT INTO pos_cash_movements (id,business_id,branch_id,session_id,terminal_id,employee_id,
          recorded_by_user_id,type,amount,reason,currency,client_entry_id) VALUES
          (31,1,2,22,12,7,7,'drop',1.257,'Deposit','KWD',NULL),
          (32,1,2,22,12,7,7,'drop',1.257,'Deposit','KWD','already-keyed'),
          (33,1,2,22,12,7,7,'drop',1.257,'Deposit','KWD',NULL),
          (34,2,4,24,14,7,7,'drop',1.257,'Deposit','KWD',NULL);",
    )
    .execute(&pool)
    .await?;
    Ok(pool)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn locationless_links_require_both_business_wide_grants() -> sqlx::Result<()> {
    let pool = migrated_pool().await?;
    let owner = actor(1, true, false, None);
    manager_roster(&pool).await?;
    let s = service(&pool, member(APPROVE, "", Some("")));
    assert_eq!(
        submit(&s, owner.clone(), DROP, 2, 12, 25).await,
        StatusCode::OK
    );
    let posting = || {
        sqlx::query_as::<_, (i64, i64, String, String, Value)>(
            "SELECT m.id,m.branch_id,CAST(m.amount AS CHAR),m.currency,o.payload
             FROM pos_cash_movements m JOIN pos_outbox o
               ON o.business_id=m.business_id AND o.subject_id=m.id
             WHERE m.business_id=1 AND m.session_id=25 LIMIT 1",
        )
        .fetch_one(&pool)
    };
    let original = posting().await?;
    let mut body = request(&s);
    body["movement_id"] = original.0.to_string().into();
    body["session_id"] = "25".into();
    body["currency"] = "USD".into();
    body["amount"] = "1.25".into();
    body["reason"] = "count_correction".into();

    for manager in [
        member(APPROVE, "2", Some("")),
        member(APPROVE, "", Some("2")),
        member(APPROVE, "2", Some("2")),
    ] {
        let restricted = service(&pool, manager);
        assert_eq!(
            send(&restricted, owner.clone(), &body).await,
            Err(StatusCode::CONFLICT)
        );
    }
    let mut moved = body.clone();
    moved["branch_id"] = "3".into();
    moved["operator_token"] = s.gate.issue(1, 3, 9, 21, 7).unwrap().0.into();
    assert_eq!(
        send(&s, owner.clone(), &moved).await,
        Err(StatusCode::CONFLICT)
    );
    let south = actor(2, true, false, None);
    let other = service(&pool, south.clone());
    let mut foreign = body.clone();
    foreign["business_id"] = "2".into();
    foreign["branch_id"] = "4".into();
    foreign["operator_token"] = other.gate.issue(2, 4, 9, 20, 7).unwrap().0.into();
    assert_eq!(
        send(&other, south, &foreign).await,
        Err(StatusCode::CONFLICT)
    );

    let counts = || {
        sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT (SELECT COUNT(*) FROM pos_cash_movements),(SELECT COUNT(*) FROM pos_outbox),
                (SELECT COUNT(*) FROM pos_audit_log)",
        )
        .fetch_one(&pool)
    };
    assert_eq!(counts().await?, (1, 1, 0));
    for duplicate in [false, true] {
        let linked: LinkLegacyCashMovementResponse =
            serde_json::from_value(send(&s, owner.clone(), &body).await.unwrap()).unwrap();
        assert_eq!(linked.movement_id, original.0);
        assert_eq!(linked.queue_id, "cm_a");
        assert_eq!(linked.duplicate, duplicate);
        assert_eq!(counts().await?, (1, 1, 2));
    }
    for manager in [owner.clone(), actor(1, false, true, None)] {
        let privileged = service(&pool, manager);
        assert_eq!(
            send(&privileged, owner.clone(), &body).await.unwrap()["duplicate"],
            true
        );
    }
    let restricted = service(&pool, member(APPROVE, "", Some("2")));
    assert_eq!(
        send(&restricted, owner.clone(), &body).await,
        Err(StatusCode::CONFLICT)
    );
    sqlx::query("UPDATE pos_sessions SET location_id=3 WHERE business_id=1 AND id=25")
        .execute(&pool)
        .await?;
    assert_eq!(send(&s, owner, &body).await, Err(StatusCode::CONFLICT));
    assert_eq!(counts().await?, (1, 1, 2));
    assert_eq!(posting().await?, original);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn manager_is_verified_independently_of_device_and_queue() -> sqlx::Result<()> {
    let pool = fixtures().await?;
    let owner = actor(1, true, false, None);
    for manager in [
        actor(1, false, false, Some("2")),
        member("pos:cash:approve", "2", None),
        member("pos:cash:approve", "3", Some("2")),
        member("pos:cash:approve", "2", Some("3")),
    ] {
        let service = service(&pool, manager);
        let mut body = request(&service);
        body["manager_id"] = "7".into();
        assert_eq!(
            send(&service, owner.clone(), &body).await,
            Err(StatusCode::FORBIDDEN)
        );
    }
    let s = service(&pool, owner.clone());
    let unconfigured = register(pool.clone());
    assert_eq!(
        send(&unconfigured, owner.clone(), &request(&s)).await,
        Err(StatusCode::SERVICE_UNAVAILABLE)
    );
    for token in [
        String::new(),
        "invalid".into(),
        s.gate.issue(1, 3, 9, 19, 7).unwrap().0,
        s.gate.issue(2, 2, 9, 19, 7).unwrap().0,
        s.gate.issue(1, 2, 9, 19, 8).unwrap().0,
        s.gate.issue(1, 2, 9, 20, 7).unwrap().0,
    ] {
        let mut body = request(&s);
        body["operator_token"] = token.into();
        assert_eq!(
            send(&s, owner.clone(), &body).await,
            Err(StatusCode::FORBIDDEN)
        );
    }
    let mixed = member("pos:cash:drop", "2", None);
    assert_eq!(
        send(&s, mixed, &request(&s)).await,
        Err(StatusCode::FORBIDDEN)
    );
    let device = member("pos:orders:view", "2", None);
    // Without a Team assignment here the right and the PIN are not enough.
    sqlx::query("DELETE FROM pos_member_locations WHERE user_id=9 AND location_id=2")
        .execute(&pool)
        .await?;
    for scope in ["2", ""] {
        let s = service(&pool, member("pos:cash:approve", scope, Some(scope)));
        assert_eq!(
            send(&s, device.clone(), &request(&s)).await,
            Err(StatusCode::FORBIDDEN)
        );
    }
    sqlx::query("INSERT INTO pos_member_locations(business_id,user_id,location_id) VALUES (1,9,2)")
        .execute(&pool)
        .await?;
    for (index, manager) in [
        member("pos:cash:approve", "2", Some("2")),
        owner,
        actor(1, false, true, None),
    ]
    .into_iter()
    .enumerate()
    {
        let s = service(&pool, manager);
        let body = request(&s);
        let linked = send(&s, device.clone(), &body).await.unwrap();
        assert_eq!(linked["queue_id"], "cm_a");
        assert_eq!(linked["movement_id"], "31");
        assert_eq!(linked["duplicate"] == true, index != 0);
    }
    let counts:(i64,i64,i64)=sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM pos_cash_movements),(SELECT COUNT(*) FROM pos_outbox),
        (SELECT COUNT(*) FROM pos_audit_log WHERE employee_id=9 AND recorded_by_user_id=7 AND pos_user_id=19
          AND JSON_EXTRACT(details,'$.operator_token') IS NULL)").fetch_one(&pool).await?;
    assert_eq!(counts, (4, 0, 2));
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn unverifiable_originals_and_conflicting_links_stay_unresolved() -> sqlx::Result<()> {
    let pool = fixtures().await?;
    let device = actor(1, true, false, None);
    let s = service(&pool, device.clone());
    for (field, value) in [
        ("currency", ""),
        ("reason", " "),
        ("evidence", ""),
        ("amount", "1.2571"),
        ("queue_id", "cm_"),
        ("type", "swap"),
        ("terminal_id", "0"),
    ] {
        let mut body = request(&s);
        body[field] = value.into();
        assert_eq!(
            send(&s, device.clone(), &body).await,
            Err(StatusCode::BAD_REQUEST)
        );
    }
    for (field, value) in [
        ("currency", "USD"),
        ("reason", "deposit"),
        ("amount", "1.256"),
        ("type", "cash_in"),
        ("terminal_id", "13"),
        ("session_id", "23"),
        ("movement_id", "32"),
        ("movement_id", "34"),
        ("movement_id", "999"),
    ] {
        let mut body = request(&s);
        body[field] = value.into();
        assert_eq!(
            send(&s, device.clone(), &body).await,
            Err(StatusCode::CONFLICT)
        );
    }
    let mut foreign = request(&s);
    foreign["business_id"] = "2".into();
    assert_eq!(
        send(&s, device.clone(), &foreign).await,
        Err(StatusCode::FORBIDDEN)
    );
    let mut other = device.clone();
    other.user_id = 8;
    let mut body = request(&s);
    body["operator_token"] = s.gate.issue(1, 2, 9, 19, 8).unwrap().0.into();
    assert_eq!(send(&s, other, &body).await, Err(StatusCode::CONFLICT));
    let count =
        || sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM pos_audit_log").fetch_one(&pool);
    assert_eq!(count().await?, 0);
    send(&s, device.clone(), &request(&s)).await.unwrap();
    for (field, value) in [
        ("queue_id", "cm_b"),
        ("movement_id", "33"),
        ("evidence", "Other slip"),
    ] {
        let mut body = request(&s);
        body[field] = value.into();
        assert_eq!(
            send(&s, device.clone(), &body).await,
            Err(StatusCode::CONFLICT)
        );
    }
    assert_eq!(count().await?, 2);
    sqlx::query("INSERT INTO pos_audit_log (business_id,branch_id,employee_id,action,entity_type,history_key)
        VALUES (1,2,9,'device.legacy.linked','register_entry','cash.legacy.queue:cm_partial')")
        .execute(&pool).await?;
    let mut incomplete = request(&s);
    incomplete["queue_id"] = "cm_partial".into();
    incomplete["movement_id"] = "33".into();
    assert_eq!(
        send(&s, device, &incomplete).await,
        Err(StatusCode::CONFLICT)
    );
    assert_eq!(count().await?, 3);
    let south = actor(2, true, false, None);
    let s = service(&pool, south.clone());
    foreign["movement_id"] = "34".into();
    foreign["session_id"] = "24".into();
    foreign["branch_id"] = "4".into();
    foreign["terminal_id"] = "14".into();
    foreign["operator_token"] = s.gate.issue(2, 4, 9, 20, 7).unwrap().0.into();
    send(&s, south, &foreign).await.unwrap();
    assert_eq!(count().await?, 5);
    Ok(())
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL with CREATE DATABASE privilege"]
async fn competing_links_are_atomic_and_survive_restart() -> sqlx::Result<()> {
    let admin = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let id: u64 = sqlx::query_scalar("SELECT UUID_SHORT()")
        .fetch_one(&admin)
        .await?;
    let schema = format!("legacy_link_test_{id}");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {schema}")))
        .execute(&admin)
        .await?;
    let result = tokio::spawn(race(admin.clone(), schema.clone())).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE {schema}")))
        .execute(&admin)
        .await?;
    result.unwrap()
}

async fn race(admin: MySqlPool, schema: String) -> sqlx::Result<()> {
    for table in [
        "pos_sessions",
        "pos_terminals",
        "pos_cash_movements",
        "pos_users",
        "pos_audit_log",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TABLE {schema}.{table} LIKE {table}"
        )))
        .execute(&admin)
        .await?;
    }
    let connect =
        || MySqlPool::connect_with(admin.connect_options().as_ref().clone().database(&schema));
    let first = connect().await?;
    let second = connect().await?;
    sqlx::raw_sql("INSERT INTO pos_users(id,owner_id,business_id,user_id,location_id,name) VALUES(19,7,1,9,2,'Supervisor');
        INSERT INTO pos_terminals(id,business_id,branch_id,name) VALUES(12,1,2,'Market');
        INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id) VALUES(22,7,1,7,2),(23,7,1,7,2);
        INSERT INTO pos_cash_movements(id,business_id,branch_id,session_id,terminal_id,employee_id,
            recorded_by_user_id,type,amount,reason,currency) VALUES
            (31,1,2,22,12,7,7,'drop',1.257,'Deposit','KWD'),
            (32,1,2,23,12,7,7,'drop',1.257,'Deposit','KWD');").execute(&first).await?;
    let device = actor(1, true, false, None);
    let a = service(&first, device.clone());
    let b = service(&second, device.clone());
    let left = request(&a);
    let mut right = left.clone();
    right["movement_id"] = "32".into();
    right["session_id"] = "23".into();
    let (one, two) = tokio::join!(
        send(&a, device.clone(), &left),
        send(&b, device.clone(), &right)
    );
    let winner = match (one, two) {
        (Ok(_), Err(StatusCode::CONFLICT)) => left,
        (Err(StatusCode::CONFLICT), Ok(_)) => right,
        other => panic!("expected one verified posting: {other:?}"),
    };
    first.close().await;
    second.close().await;
    let after = connect().await?;
    let s = service(&after, device.clone());
    let replay = send(&s, device.clone(), &winner).await.unwrap();
    assert_eq!(replay["duplicate"], true);
    assert_eq!(replay["movement_id"], winner["movement_id"]);
    let mut rival = winner.clone();
    rival["queue_id"] = "cm_other".into();
    let (retry, collision) =
        tokio::join!(send(&s, device.clone(), &winner), send(&s, device, &rival));
    assert_eq!(retry.unwrap(), replay);
    assert_eq!(collision, Err(StatusCode::CONFLICT));
    let links: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1")
        .fetch_one(&after)
        .await?;
    assert_eq!(links, 2);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn keyed_links_recheck_manager_access_before_acknowledging_a_duplicate() -> sqlx::Result<()> {
    use onion_platform::idempotency::{
        idempotency_middleware, IdempotencyState, IDEMPOTENCY_MAX_LEN,
    };
    use tower::ServiceExt;

    let pool = fixtures().await?;
    let service = service(&pool, member(APPROVE, "2", Some("2")));
    let payload = request(&service).to_string();
    let device = member("pos:orders:view", "2", None);
    let app =
        router(Arc::into_inner(service).unwrap()).layer(axum::middleware::from_fn_with_state(
            Arc::new(IdempotencyState::new(None)),
            idempotency_middleware,
        ));
    let send_keyed = |key: &str| {
        app.clone().oneshot(
            axum::http::Request::post("/pos/cash/v1/legacy-links")
                .extension(device.clone())
                .header("X-Business-Id", "1")
                .header("Content-Type", "application/json")
                .header("Idempotency-Key", key)
                .body(axum::body::Body::from(payload.clone()))
                .unwrap(),
        )
    };
    let long = "x".repeat(IDEMPOTENCY_MAX_LEN + 1);
    assert_eq!(
        send_keyed(&long).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    let movements = || {
        sqlx::query_as::<_, (i64, i64, i64, String, String, String)>(
            "SELECT business_id,id,session_id,CAST(amount AS CHAR),currency,reason
             FROM pos_cash_movements WHERE business_id IN (1,2) ORDER BY id LIMIT 5",
        )
        .fetch_all(&pool)
    };
    let original = movements().await?;
    assert_eq!(original.len(), 4);
    for (active, duplicate) in [(true, false), (false, false), (true, true)] {
        sqlx::query("UPDATE pos_users SET is_active=? WHERE business_id=1 AND id=19")
            .bind(active)
            .execute(&pool)
            .await?;
        let response = send_keyed("legacy-cash-retry").await.unwrap();
        if active {
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            let linked: LinkLegacyCashMovementResponse = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(linked.movement_id, 31);
            assert_eq!(linked.queue_id, "cm_a");
            assert_eq!(linked.duplicate, duplicate);
        } else {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        let counts: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM pos_outbox WHERE business_id=1),
                    (SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1)",
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(counts, (0, 2));
        assert_eq!(movements().await?, original);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn terminal_assignment_is_checked_before_both_link_and_duplicate() -> sqlx::Result<()> {
    let pool = fixtures().await?;
    let device = actor(1, true, false, None);
    let s = service(&pool, device.clone());
    let body = request(&s);
    for (branch, active, expected) in [
        (3, true, None),
        (2, false, None),
        (2, true, Some(false)),
        (3, true, None),
        (2, false, None),
        (2, true, Some(true)),
    ] {
        sqlx::query(
            "UPDATE pos_terminals SET branch_id=?,is_active=? WHERE business_id=1 AND id=12",
        )
        .bind(branch)
        .bind(active)
        .execute(&pool)
        .await?;
        let result = send(&s, device.clone(), &body).await;
        match expected {
            None => assert_eq!(result, Err(StatusCode::CONFLICT)),
            Some(duplicate) => {
                let linked: LinkLegacyCashMovementResponse =
                    serde_json::from_value(result.unwrap()).unwrap();
                assert_eq!(linked.duplicate, duplicate);
                assert_eq!(linked.movement_id, 31);
            }
        }
    }
    let claims: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1")
        .fetch_one(&pool)
        .await?;
    assert_eq!(claims, 2);
    Ok(())
}

fn review_request(service: &Register) -> Value {
    json!({"business_id":"1","branch_id":"2","terminal_id":"12","session_id":"22",
        "operator_token":service.gate.issue(1,2,9,19,7).unwrap().0})
}

async fn review(app: &Router, device: AuthUser, input: &Value) -> Response {
    query_link(app, device, input, "/pos/cash/v1/legacy-links/review").await
}

async fn query_link(app: &Router, device: AuthUser, input: &Value, path: &str) -> Response {
    use tower::ServiceExt;
    app.clone()
        .oneshot(
            axum::http::Request::post(path)
                .extension(device)
                .header("X-Business-Id", input["business_id"].as_str().unwrap())
                .header("Content-Type", "application/json")
                .header("Idempotency-Key", "cash-review")
                .body(axum::body::Body::from(input.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn review_binds_manager_and_device_without_returning_or_changing_cash() -> sqlx::Result<()> {
    use onion_platform::idempotency::{idempotency_middleware, IdempotencyState};
    let pool = fixtures().await?;
    let device = member("pos:orders:view", "2", None);
    for manager in [
        actor(1, true, false, None),
        actor(1, false, true, None),
        member(APPROVE, "2", Some("2")),
    ] {
        let s = service(&pool, manager);
        let input = review_request(&s);
        let app = router(Arc::into_inner(s).unwrap()).layer(axum::middleware::from_fn_with_state(
            Arc::new(IdempotencyState::new(None)),
            idempotency_middleware,
        ));
        let response = review(&app, device.clone(), &input).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let data: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            data,
            json!({"business_id":"1","branch_id":"2","session_id":"22","terminal_id":"12",
          "device_user_id":"7","manager_user_id":"9","manager_pos_user_id":"19"})
        );
        for (change, restore) in [
            (
                "UPDATE pos_users SET is_active=0 WHERE business_id=1 AND id=19",
                "UPDATE pos_users SET is_active=1 WHERE business_id=1 AND id=19",
            ),
            (
                "UPDATE pos_terminals SET branch_id=3 WHERE business_id=1 AND id=12",
                "UPDATE pos_terminals SET branch_id=2 WHERE business_id=1 AND id=12",
            ),
            (
                "UPDATE pos_sessions SET staff_id=8 WHERE business_id=1 AND id=22",
                "UPDATE pos_sessions SET staff_id=7 WHERE business_id=1 AND id=22",
            ),
            (
                "UPDATE pos_sessions SET location_id=3 WHERE business_id=1 AND id=22",
                "UPDATE pos_sessions SET location_id=2 WHERE business_id=1 AND id=22",
            ),
        ] {
            sqlx::query(change).execute(&pool).await?;
            assert_eq!(
                review(&app, device.clone(), &input).await.status(),
                StatusCode::FORBIDDEN
            );
            sqlx::query(restore).execute(&pool).await?;
            assert_eq!(
                review(&app, device.clone(), &input).await.status(),
                StatusCode::OK
            );
        }
    }
    let counts: (i64,i64,i64) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM pos_cash_movements WHERE business_id=1),
        (SELECT COUNT(*) FROM pos_outbox WHERE business_id=1), (SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1)")
        .fetch_one(&pool).await?;
    assert_eq!(counts, (3, 0, 0));
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn review_rejects_scope_mismatches_and_unverified_tills() -> sqlx::Result<()> {
    let pool = fixtures().await?;
    let device = actor(1, true, false, None);
    for manager in [
        actor(1, false, false, Some("2")),
        member(APPROVE, "2", None),
        member(APPROVE, "3", Some("2")),
        member(APPROVE, "2", Some("3")),
    ] {
        let s = service(&pool, manager);
        let input = review_request(&s);
        let app = router(Arc::into_inner(s).unwrap());
        assert_eq!(
            review(&app, device.clone(), &input).await.status(),
            StatusCode::FORBIDDEN
        );
    }
    let s = service(&pool, device.clone());
    let input = review_request(&s);
    let app = router(Arc::into_inner(s).unwrap());
    let mixed = member("pos:cash:drop", "2", None);
    assert_eq!(
        review(&app, mixed, &input).await.status(),
        StatusCode::FORBIDDEN
    );
    for (key, value) in [
        ("business_id", "2"),
        ("branch_id", "3"),
        ("session_id", "24"),
        ("terminal_id", "14"),
        ("session_id", "26"),
        ("operator_token", "invalid"),
    ] {
        let mut invalid = input.clone();
        invalid[key] = value.into();
        assert_eq!(
            review(&app, device.clone(), &invalid).await.status(),
            StatusCode::FORBIDDEN
        );
    }
    for key in ["business_id", "branch_id", "session_id", "terminal_id"] {
        let mut invalid = input.clone();
        invalid[key] = "0".into();
        assert_eq!(
            review(&app, device.clone(), &invalid).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
    sqlx::query(
        "INSERT INTO pos_terminals(id,business_id,branch_id,name) VALUES(15,1,2,'Other till')",
    )
    .execute(&pool)
    .await?;
    let mut other = input.clone();
    other["terminal_id"] = "15".into();
    assert_eq!(
        review(&app, device.clone(), &other).await.status(),
        StatusCode::FORBIDDEN
    );
    sqlx::query("UPDATE pos_sessions SET terminal_id=NULL WHERE business_id=1 AND id=22")
        .execute(&pool)
        .await?;
    assert_eq!(
        review(&app, device.clone(), &other).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        review(&app, device.clone(), &input).await.status(),
        StatusCode::OK
    );
    sqlx::query("UPDATE pos_sessions SET location_id=NULL WHERE business_id=1 AND id=22")
        .execute(&pool)
        .await?;
    for (manager, expected) in [
        (member(APPROVE, "2", Some("")), StatusCode::FORBIDDEN),
        (member(APPROVE, "", Some("2")), StatusCode::FORBIDDEN),
        (member(APPROVE, "", Some("")), StatusCode::OK),
    ] {
        let s = service(&pool, manager);
        let app = router(Arc::into_inner(s).unwrap());
        assert_eq!(
            review(&app, device.clone(), &input).await.status(),
            expected
        );
    }
    Ok(())
}
