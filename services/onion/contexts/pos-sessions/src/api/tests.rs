use super::*;
use crate::infrastructure::SqlxSessionRepository;
use onion_platform::auth::PosLocationScope;
use onion_platform::tenant::TenantResolver;
use sqlx::mysql::MySqlPoolOptions;
use std::time::Duration;

struct Tenant;

#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

async fn session_pool() -> sqlx::MySqlPool {
    MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::Executor::execute(&mut *conn, include_str!("fixtures.sql")).await?;
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn session_timestamps_survive_cash_close_and_retry() {
    let pool = session_pool().await;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    assert!(service
        .list(1, PosLocationScope::BusinessWide)
        .await
        .unwrap()
        .is_empty());
    sqlx::query(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','EUR')",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash,status,opened_at,closed_at) VALUES
    (10,7,1,7,4,12.34,'open','2024-02-29 11:22:33',NULL),
    (11,7,1,7,NULL,NULL,'closed',NULL,'2020-01-01 00:00:01'),
    (12,7,2,7,NULL,NULL,'closed',NULL,NULL)",
    ).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO pos_cash_movements
         (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id) VALUES
         (1,4,10,7,'cash_in',1.235,'KWD','outside','drawer',10),
         (2,5,10,7,'cash_in',50,'EUR','outside','drawer',10)",
    ).execute(&pool).await.unwrap();
    let user = drawer_user(&[4], Some(&[4]));
    let input = CloseSessionInput {
        id: 10,
        owner_id: 7,
        business_id: 1,
        staff_id: 7,
        closing_float: 12.34,
        ..Default::default()
    };
    let rows = service
        .list(1, PosLocationScope::BusinessWide)
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, 10);
    assert_eq!(format_time(rows[0].opened_at), "2024-02-29T11:22:33Z");
    assert!(rows[0].closed_at.is_none());
    assert!(rows[1].opened_at.is_none());
    assert_eq!(format_time(rows[1].closed_at), "2020-01-01T00:00:01Z");
    assert_eq!(
        service
            .list(2, PosLocationScope::BusinessWide)
            .await
            .unwrap()[0]
            .id,
        12
    );
    assert!(matches!(
        service.cash(2, &user, 10).await,
        Err(SessionError::SessionNotFound)
    ));
    assert!(matches!(
        service
            .cash(
                1,
                &AuthUser {
                    user_id: 8,
                    ..user.clone()
                },
                10
            )
            .await,
        Err(SessionError::SessionNotFound)
    ));
    let cash = service.cash(1, &user, 10).await.unwrap();
    assert_eq!(cash.currency, "EUR");
    assert_eq!(cash.movement_totals.len(), 1);
    assert_eq!(cash.movement_totals[0].amount, "1.235");
    assert_eq!(cash.movement_totals[0].currency, "KWD");
    assert_eq!(cash.expected_cents(), 1234);
    assert!(matches!(
        service
            .close(
                &user,
                CloseSessionInput {
                    business_id: 2,
                    ..input.clone()
                }
            )
            .await,
        Err(SessionError::SessionNotFound)
    ));
    let closed = service.close(&user, input.clone()).await.unwrap();
    let saved = service.get(1, 10).await.unwrap();
    assert!(saved.closed_at.is_some());
    let after_close = service.cash(1, &user, 10).await.unwrap();
    assert_eq!(after_close.expected_cents(), 1234);
    assert_eq!(after_close.currency, "EUR");
    let payload = JsonSessionCash::from(session_cash_payload(after_close));
    assert!(serde_json::to_value(payload)
        .unwrap()
        .get("movement_totals")
        .is_none());
    let retry = service
        .close(
            &user,
            CloseSessionInput {
                closing_float: 99.0,
                ..input
            },
        )
        .await
        .unwrap();
    assert!(!closed.replayed);
    assert!(retry.replayed);
    for counts in [closed.counts, retry.counts] {
        assert_eq!(counts.len(), 2);
        assert_eq!(counts[0].currency, "EUR");
        assert_eq!(counts[0].counted, Some(CurrencyAmount(12340)));
        assert_eq!(counts[1].currency, "KWD");
        assert_eq!(counts[1].expected, CurrencyAmount(1235));
        assert!(counts[1].counted.is_none());
    }
    assert_eq!(service.get(1, 10).await.unwrap().closed_at, saved.closed_at);
    let history: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=10",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(history, 2);
}

#[tokio::test]
async fn session_permissions_allow_owners_admins_and_authorized_members() {
    use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
    let pool = MySqlPoolOptions::new().connect_lazy_with(Default::default());
    let service =
        SessionsService::new(Arc::new(SqlxSessionRepository::new(pool)), Arc::new(Tenant));
    for permission in ["pos:orders:view", "pos:orders:create"] {
        for (owner, admin, granted, allowed) in [
            (true, false, false, true),
            (false, true, false, true),
            (false, false, true, true),
            (false, false, false, false),
        ] {
            let grant = if granted {
                permission
            } else {
                "pos:products:view"
            }
            .to_string();
            let auth = AuthUser {
                user_id: 7,
                business_id: 1,
                effective_access: Some(EffectiveAccess {
                    is_owner: owner,
                    is_admin: admin,
                    apps: vec![EffectiveAppAccess {
                        app_id: APP_POS.into(),
                        licensed: true,
                        has_access: true,
                        permissions: vec![grant.clone()],
                        permission_scopes: [(grant, vec![])].into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            };
            let result = require_session_permission(&service, &auth, permission).await;
            if allowed {
                assert_eq!(result.unwrap(), 1);
            } else {
                assert_eq!(result.unwrap_err().status(), StatusCode::FORBIDDEN);
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn session_list_filters_order_view_locations_before_limiting() {
    use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    ));
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status,opened_at) VALUES
           (1,7,1,9,4,'closed','2024-01-01'),
           (2,7,1,7,5,'closed','2024-01-02'),
           (3,7,1,7,NULL,'closed','2024-01-03'),
           (4,7,2,7,4,'closed','2024-01-04')",
    ).execute(&pool).await.unwrap();

    let member = |ids: &[&str]| AuthUser {
        user_id: 7,
        business_id: 1,
        effective_access: Some(EffectiveAccess {
            apps: vec![EffectiveAppAccess {
                app_id: APP_POS.into(),
                licensed: true,
                has_access: true,
                permissions: vec!["pos:orders:view".into(), "pos:orders:create".into()],
                permission_scopes: [
                    (
                        "pos:orders:view".into(),
                        ids.iter()
                            .map(|id| Scope {
                                scope_type: "pos_location".into(),
                                id: id.to_string(),
                            })
                            .collect(),
                    ),
                    ("pos:orders:create".into(), vec![]),
                ]
                .into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let list = |auth| async {
        let response = list_sessions(State(service.clone()), Extension(auth)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
        payload["sessions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| row["id"].as_str().unwrap().parse::<i64>().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(list(member(&["4"])).await, [1]);
    assert_eq!(list(member(&["5"])).await, [2]);
    assert_eq!(list(member(&["4", "5"])).await, [2, 1]);
    assert!(list(member(&["6", "04"])).await.is_empty());
    assert_eq!(list(member(&[])).await, [3, 2, 1]);
    let mut revoked = member(&["4"]);
    let app = &mut revoked.effective_access.as_mut().unwrap().apps[0];
    app.permission_scopes.remove("pos:orders:view");
    assert!(list(revoked.clone()).await.is_empty());
    revoked.effective_access.as_mut().unwrap().apps[0]
        .permission_scopes
        .clear();
    assert!(list(revoked).await.is_empty());
    let mut other = member(&["4"]);
    other.business_id = 2;
    assert_eq!(list(other).await, [4]);
    for (owner, admin) in [(true, false), (false, true), (false, false)] {
        let mut auth = member(&["4"]);
        let access = auth.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        let app = &mut access.apps[0];
        app.permissions.remove(0);
        app.permission_scopes.remove("pos:orders:view");
        if owner || admin {
            assert_eq!(list(auth).await, [3, 2, 1]);
        } else {
            assert_eq!(
                list_sessions(State(service.clone()), Extension(auth))
                    .await
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
    }
    sqlx::query(
        "INSERT INTO pos_sessions (owner_id,business_id,staff_id,location_id,status,opened_at)
         WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<100)
         SELECT 7,1,7,5,'closed','2024-02-01' FROM seq",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(list(member(&["4"])).await, [1]);
    assert_eq!(list(member(&["5"])).await.len(), 100);
}

fn drawer_user(create: &[i64], cash: Option<&[i64]>) -> AuthUser {
    use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
    let mut app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        ..Default::default()
    };
    for (permission, ids) in [
        ("pos:orders:create", Some(create)),
        ("pos:cash:view", cash),
        ("pos:orders:view", Some(&[][..])),
    ] {
        if let Some(ids) = ids {
            app.permissions.push(permission.into());
            app.permission_scopes.insert(
                permission.into(),
                ids.iter()
                    .map(|id| Scope {
                        scope_type: "pos_location".into(),
                        id: id.to_string(),
                    })
                    .collect(),
            );
        }
    }
    AuthUser {
        business_id: 1,
        user_id: 7,
        effective_access: Some(EffectiveAccess {
            apps: vec![app],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[async_trait::async_trait]
impl crate::infrastructure::SessionBaseCurrencyReader for Tenant {
    async fn base_currency(&self, _: &mut sqlx::MySqlConnection, _: i64) -> Result<String, String> {
        Ok("USD".into())
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn drawer_and_close_enforce_current_grants_at_the_stored_location() {
    use StatusCode as Status;
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new_with_base_currency(
            pool.clone(),
            Arc::new(Tenant),
        )),
        Arc::new(Tenant),
    ));
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status) VALUES
         (10,7,1,7,4,'open'), (11,7,1,7,NULL,'open'), (12,7,2,7,4,'open'),
         (13,7,1,8,4,'open'), (14,7,1,7,4,'open'), (15,7,1,7,4,'open')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE pos_sessions SET opening_cash=8 WHERE business_id=1 AND id=10")
        .execute(&pool)
        .await
        .unwrap();
    let response_body = |response: Response| async move {
        assert_eq!(response.status(), Status::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };
    let read = |user, id: i64| {
        get_session_cash(
            State(service.clone()),
            Extension(user),
            Path(id.to_string()),
        )
    };
    let submit = |user, id: i64, amount: i64| {
        close_session(
            State(service.clone()),
            Extension(user),
            Path(id.to_string()),
            Request::new(axum::body::Body::from(
                serde_json::json!({"closing_float":amount}).to_string(),
            )),
        )
    };
    let close = |user, id| submit(user, id, 5);
    let allowed = drawer_user(&[4], Some(&[4]));
    let reassigned = drawer_user(&[5], Some(&[4]));
    let mut no_create = allowed.clone();
    no_create.effective_access.as_mut().unwrap().apps[0]
        .permissions
        .retain(|grant| grant != "pos:orders:create");
    for (user, id, status) in [
        (no_create, 10, Status::FORBIDDEN),
        (reassigned.clone(), 10, Status::FORBIDDEN),
        (allowed.clone(), 11, Status::FORBIDDEN),
        (allowed.clone(), 12, Status::NOT_FOUND),
        (allowed.clone(), 13, Status::NOT_FOUND),
    ] {
        assert_eq!(read(user.clone(), id).await.status(), status);
        assert_eq!(close(user, id).await.status(), status);
    }
    for user in [drawer_user(&[4], None), drawer_user(&[4], Some(&[5]))] {
        assert_eq!(read(user, 10).await.status(), Status::FORBIDDEN);
    }
    let state = || async {
        sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT (SELECT COUNT(*) FROM pos_sessions WHERE status='closed'),
                    (SELECT COUNT(*) FROM pos_session_close_counts),
                    (SELECT COUNT(*) FROM pos_audit_log)",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert_eq!(state().await, (0, 0, 0));
    assert_eq!(read(allowed.clone(), 10).await.status(), Status::OK);
    let blind = serde_json::json!({"message": "Session closed successfully"});
    assert_eq!(
        response_body(close(drawer_user(&[4], None), 10).await).await,
        blind
    );
    let original_event = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT id FROM pos_audit_log WHERE business_id=1 AND session_id=10
             AND branch_id=4 AND employee_id=7
             AND after_state=JSON_OBJECT('currency','USD','expected','8.00','counted','5.00','difference','-3.00')
             LIMIT 1",
        ).fetch_one(&pool).await.unwrap()
    };
    let event_id = original_event().await;
    assert_eq!(close(reassigned, 10).await.status(), Status::FORBIDDEN);
    let saved = response_body(close(allowed, 10).await).await;
    assert_eq!(saved["replayed"], true);
    assert_eq!(
        saved["counts"],
        serde_json::json!([{
            "currency":"USD", "expected":8, "counted":5, "difference":-3
        }])
    );
    let replay = serde_json::json!({"message": "Session closed successfully", "replayed": true});
    for user in [drawer_user(&[4], None), drawer_user(&[4], Some(&[5]))] {
        for amount in [5, 8, 12] {
            assert_eq!(
                response_body(submit(user.clone(), 10, amount).await).await,
                replay
            );
        }
    }
    assert_eq!(original_event().await, event_id);
    assert_eq!(state().await, (1, 1, 1));
    assert_eq!(
        read(drawer_user(&[], Some(&[4])), 11).await.status(),
        Status::FORBIDDEN
    );
    let other_business = AuthUser {
        business_id: 2,
        ..drawer_user(&[4], Some(&[4]))
    };
    assert_eq!(
        close(other_business.clone(), 10).await.status(),
        Status::NOT_FOUND
    );
    assert_eq!(
        response_body(close(other_business, 12).await).await["counts"][0]["counted"],
        5
    );
    let wide = drawer_user(&[], Some(&[]));
    assert_eq!(read(wide.clone(), 11).await.status(), Status::OK);
    assert_eq!(close(wide, 11).await.status(), Status::OK);
    for (id, owner, admin) in [(14, true, false), (15, false, true)] {
        let mut user = drawer_user(&[5], None);
        let access = user.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        assert_eq!(read(user.clone(), 13).await.status(), Status::NOT_FOUND);
        assert_eq!(close(user.clone(), 13).await.status(), Status::NOT_FOUND);
        assert_eq!(read(user.clone(), id).await.status(), Status::OK);
        assert_eq!(
            response_body(close(user, id).await).await["counts"][0]["counted"],
            5
        );
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn changed_location_invalidates_drawer_close_and_stored_counts() {
    use crate::application::SessionRepository;

    let pool = session_pool().await;
    let repository = SqlxSessionRepository::new_with_base_currency(pool.clone(), Arc::new(Tenant));
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
         VALUES (10,7,1,7,4,'open')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let original = repository.get(1, 10).await.unwrap();
    sqlx::query("UPDATE pos_sessions SET location_id=NULL WHERE business_id=1 AND id=10")
        .execute(&pool)
        .await
        .unwrap();
    let input = CloseSessionInput {
        id: 10,
        business_id: 1,
        owner_id: 7,
        staff_id: 7,
        ..Default::default()
    };
    assert!(matches!(
        repository.session_cash(&original).await,
        Err(SessionError::SessionNotFound)
    ));
    assert!(matches!(
        repository
            .close(
                &input,
                original.location_id,
                crate::application::CloseLock::ById
            )
            .await,
        Err(SessionError::SessionNotFound)
    ));
    assert!(matches!(
        repository
            .close(
                &input,
                original.location_id,
                crate::application::CloseLock::Current(PosLocationScope::BusinessWide)
            )
            .await,
        Err(SessionError::SessionNotFound)
    ));
    let service = SessionsService::new(Arc::new(repository.clone()), Arc::new(Tenant));
    service.close(&drawer_user(&[], None), input).await.unwrap();
    assert!(matches!(
        repository.close_counts(&original).await,
        Err(SessionError::SessionNotFound)
    ));
    let current = repository.get(1, 10).await.unwrap();
    assert_eq!(repository.close_counts(&current).await.unwrap().len(), 1);
    sqlx::query("UPDATE pos_sessions SET location_id=4 WHERE business_id=1 AND id=10")
        .execute(&pool)
        .await
        .unwrap();
    let moved = repository.get(1, 10).await.unwrap();
    assert!(matches!(
        repository.close_counts(&moved).await,
        Err(SessionError::SessionNotFound)
    ));
    assert!(matches!(
        repository.session_cash(&moved).await,
        Err(SessionError::SessionNotFound)
    ));
}

#[tokio::test]
#[ignore = "requires migrated MySQL, CREATE DATABASE and performance_schema lock visibility"]
async fn close_includes_movements_committed_while_waiting_for_the_session() -> sqlx::Result<()> {
    let url = std::env::var("ONION_TEST_DATABASE_URL").unwrap();
    let admin = sqlx::MySqlPool::connect(&url).await?;
    let id: u64 = sqlx::query_scalar("SELECT UUID_SHORT()")
        .fetch_one(&admin)
        .await?;
    let schema = format!("close_test_{id}");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {schema}")))
        .execute(&admin)
        .await?;
    let result = tokio::spawn(close_with_writer(admin.clone(), schema.clone())).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE {schema}")))
        .execute(&admin)
        .await?;
    result.unwrap()
}

async fn close_with_writer(admin: sqlx::MySqlPool, schema: String) -> sqlx::Result<()> {
    for table in [
        "pos_sessions",
        "pos_locations",
        "pos_terminals",
        "pos_session_close_counts",
        "pos_cash_movements",
        "pos_orders",
        "pos_order_cash_lines",
        "pos_refunds",
        "pos_audit_log",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TABLE {schema}.{table} LIKE {table}"
        )))
        .execute(&admin)
        .await?;
    }
    let pool = MySqlPoolOptions::new()
        .max_connections(3)
        .connect_with(admin.connect_options().as_ref().clone().database(&schema))
        .await?;
    sqlx::raw_sql(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','EUR');
         INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash)
           VALUES (10,7,1,7,4,12);"
    ).execute(&pool).await?;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    let input = CloseSessionInput {
        id: 10,
        owner_id: 7,
        business_id: 1,
        staff_id: 7,
        closing_float: 16.0,
        ..Default::default()
    };
    for (business_id, staff_id) in [(2, 7), (1, 8)] {
        assert!(matches!(
            service
                .close(
                    &drawer_user(&[], Some(&[])),
                    CloseSessionInput {
                        business_id,
                        staff_id,
                        ..input.clone()
                    }
                )
                .await,
            Err(SessionError::SessionNotFound)
        ));
    }
    // A settlement can hold the order while waiting to acquire the session.
    sqlx::raw_sql(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash)
           VALUES (11,7,1,7,4,NULL);
         INSERT INTO pos_orders (owner_id,business_id,session_id,order_number,status,total,payment_method,payment_status)
           VALUES (7,1,11,'sale','paid',16,'cash','paid');"
    ).execute(&pool).await?;
    let mut settlement = pool.begin().await?;
    sqlx::query("SELECT id FROM pos_orders WHERE business_id=1 AND session_id=11 FOR UPDATE")
        .fetch_one(&mut *settlement)
        .await?;
    let saved = tokio::time::timeout(
        Duration::from_secs(5),
        service.close(
            &drawer_user(&[], Some(&[])),
            CloseSessionInput {
                id: 11,
                ..input.clone()
            },
        ),
    )
    .await
    .expect("close must not wait for the order lock")
    .unwrap();
    assert_eq!(saved.counts[0].expected, CurrencyAmount::from_cents(1600));
    settlement.rollback().await?;

    close_before_writer(&pool, &service, &input).await?;

    let mut writer = pool.begin().await?;
    let blocker = lock_drawer(&mut writer, 10).await?.unwrap();
    sqlx::query(
        "INSERT INTO pos_cash_movements
         (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id)
         VALUES (1,4,10,7,'cash_in',5,'EUR','outside','drawer',10),
                (2,5,10,7,'cash_in',50,'EUR','outside','drawer',10)"
    ).execute(&mut *writer).await?;
    sqlx::query(
        "INSERT INTO pos_cash_movements
         (business_id,branch_id,session_id,employee_id,swap_key,type,amount,currency,from_place,from_place_id,to_place,to_place_id)
         VALUES (1,4,10,7,'pair','swap_out',4,'USD','drawer',10,'exchange',NULL),
                (1,4,10,7,'pair','swap_in',1.235,'KWD','exchange',NULL,'drawer',10)"
    ).execute(&mut *writer).await?;
    // A card order with 5 in cash, whose cash went back before the close: it
    // leaves the figures below as they are only if that cash part is counted.
    sqlx::raw_sql(
        "INSERT INTO pos_orders (id,owner_id,business_id,session_id,order_number,status,total,payment_method,payment_status,cash_amount)
           VALUES (90,7,1,10,'split','refunded',20,'card','refunded',5);
         INSERT INTO pos_refunds (owner_id,business_id,order_id,session_id,amount,cash_amount) VALUES (7,1,90,10,20,5);",
    )
    .execute(&mut *writer)
    .await?;
    let user = drawer_user(&[], Some(&[]));
    let close = service.close(&user, input);
    tokio::pin!(close);
    tokio::select! {
        result = &mut close => panic!("close finished before the writer committed: {result:?}"),
        wait = wait_for_lock(&mut writer, Some(blocker), "pos_sessions", "X%") => { wait?; }
    }
    writer.commit().await?;
    let counts = close.await.unwrap().counts;
    assert_eq!(counts.len(), 3);
    for (currency, expected) in [("EUR", 17000), ("USD", -4000), ("KWD", 1235)] {
        let count = counts.iter().find(|c| c.currency == currency).unwrap();
        assert_eq!(count.expected, CurrencyAmount(expected));
    }
    let persisted: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_sessions s
         JOIN pos_session_close_counts c ON c.business_id=s.business_id AND c.session_id=s.id
         WHERE s.business_id=1 AND s.id=10 AND s.status='closed'
           AND s.expected_cash=17 AND s.cash_difference=-1
           AND ((c.currency='EUR' AND c.expected=17 AND c.counted=16 AND c.difference=-1)
             OR (c.currency='USD' AND c.expected=-4 AND c.counted IS NULL)
             OR (c.currency='KWD' AND c.expected=1.235 AND c.counted IS NULL))",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(persisted, 3);
    Ok(())
}

async fn lock_drawer(conn: &mut sqlx::MySqlConnection, session: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT CAST(CONNECTION_ID() AS SIGNED) FROM pos_sessions
         WHERE id=? AND business_id=1 AND staff_id=7 AND status='open'
           AND (location_id=4 OR (? AND location_id IS NULL)) FOR SHARE",
    )
    .bind(session)
    .bind(true)
    .fetch_optional(conn)
    .await
}

async fn close_before_writer(
    pool: &sqlx::MySqlPool,
    service: &SessionsService,
    input: &CloseSessionInput,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash)
                 VALUES (12,7,1,7,4,16)",
    )
    .execute(pool)
    .await?;
    // Reserve the unique count key to pause the real close after it locks the session.
    let mut gate = pool.begin().await?;
    sqlx::query(
        "INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected)
                 VALUES (1,12,'EUR',0)",
    )
    .execute(&mut *gate)
    .await?;
    let user = drawer_user(&[], Some(&[]));
    let close = service.close(
        &user,
        CloseSessionInput {
            id: 12,
            ..input.clone()
        },
    );
    tokio::pin!(close);
    // InnoDB may attribute an implicit insert lock to the waiting thread.
    let closer = tokio::select! {
        result = &mut close => panic!("close finished before the count key was released: {result:?}"),
        wait = wait_for_lock(&mut gate, None, "pos_session_close_counts", "S%") => wait?,
    };
    let mut writer = pool.begin().await?;
    let shared = lock_drawer(&mut writer, 12);
    tokio::pin!(shared);
    tokio::select! {
        result = &mut close => panic!("close finished while the count key was held: {result:?}"),
        result = &mut shared => panic!("writer finished before close committed: {result:?}"),
        wait = wait_for_lock(&mut gate, Some(closer), "pos_sessions", "S%") => { wait?; }
    }
    gate.rollback().await?;
    let (closed, open_session) = tokio::join!(close, shared);
    assert_eq!(
        closed.unwrap().counts[0].expected,
        CurrencyAmount::from_cents(1600)
    );
    assert_eq!(open_session?, None);
    let delivered: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=12
         AND history_key='session.close.counted:12:EUR'",
    )
    .fetch_one(pool)
    .await?;
    assert_eq!(delivered, 1);
    Ok(())
}

async fn wait_for_lock(
    observer: &mut sqlx::MySqlConnection,
    blocker: Option<i64>,
    table: &str,
    mode: &str,
) -> sqlx::Result<i64> {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let waiting = sqlx::query_scalar(
                "SELECT CAST(requester.PROCESSLIST_ID AS SIGNED) FROM performance_schema.data_lock_waits w
                 JOIN performance_schema.threads t ON t.THREAD_ID=w.BLOCKING_THREAD_ID
                 JOIN performance_schema.threads requester ON requester.THREAD_ID=w.REQUESTING_THREAD_ID
                 JOIN performance_schema.data_locks l ON l.ENGINE_LOCK_ID=w.REQUESTING_ENGINE_LOCK_ID
                 WHERE (? IS NULL OR t.PROCESSLIST_ID=?) AND l.OBJECT_SCHEMA=DATABASE()
                   AND l.OBJECT_NAME=? AND l.LOCK_MODE LIKE ? LIMIT 1"
            )
            .bind(blocker)
            .bind(blocker)
            .bind(table)
            .bind(mode)
            .fetch_optional(&mut *observer)
            .await?;
            if let Some(id) = waiting {
                return Ok(id);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {mode} lock wait on {table} with blocker {blocker:?}"))
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn close_retry_validates_only_against_authorized_stored_currencies() -> sqlx::Result<()> {
    use crate::domain::CurrencyCount;
    let pool = session_pool().await;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    sqlx::raw_sql(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','EUR');
         INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
           VALUES (10,7,1,7,4,'closed'),(11,7,1,7,4,'closed');
         INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected,counted,difference)
           VALUES (1,10,'EUR',10,12,2),(1,10,'CLP',100,NULL,NULL);
         UPDATE pos_session_close_counts SET created_at='2024-01-02 03:04:05'
           WHERE business_id=1 AND session_id=10;
         UPDATE pos_locations SET currency='JPY' WHERE business_id=1 AND id=4;"
    ).execute(&pool).await?;
    let input = CloseSessionInput {
        id: 10,
        owner_id: 7,
        business_id: 1,
        staff_id: 7,
        closing_float: 12.34,
        ..Default::default()
    };
    let count = |currency: &str, amount| CurrencyCount {
        currency: currency.to_owned(),
        counted: CurrencyAmount(amount),
    };
    for (id, business_id, staff_id) in [(10, 2, 7), (10, 1, 8), (11, 1, 7)] {
        assert!(matches!(
            service
                .close(
                    &drawer_user(&[], Some(&[])),
                    CloseSessionInput {
                        id,
                        business_id,
                        staff_id,
                        counts: vec![count("EUR", 1)],
                        ..input.clone()
                    }
                )
                .await,
            Err(SessionError::SessionNotFound)
        ));
    }
    for (closing_float, counts) in [
        (12.345, vec![]),
        (12.3456, vec![]),
        (12.0, vec![count("CLP", -1000)]),
        (12.0, vec![count("CLP", 1)]),
        (12.0, vec![count("CLP", 0), count(" clp ", 1000)]),
        (12.0, vec![count(" eur ", 1000)]),
        (12.0, vec![count("JPY", 1000)]),
    ] {
        let result = service
            .close(
                &drawer_user(&[], Some(&[])),
                CloseSessionInput {
                    closing_float,
                    counts,
                    ..input.clone()
                },
            )
            .await;
        assert!(
            matches!(result, Err(SessionError::InvalidClose(_))),
            "{result:?}"
        );
    }
    let events: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=10",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(events, 0);

    let saved = service
        .close(
            &drawer_user(&[], Some(&[])),
            CloseSessionInput {
                counts: vec![count(" clp ", 1000)],
                ..input
            },
        )
        .await
        .unwrap()
        .counts;
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0].currency, "EUR");
    assert_eq!(saved[0].counted, Some(CurrencyAmount(12000)));
    assert_eq!(saved[0].difference, Some(CurrencyAmount(2000)));
    assert_eq!(saved[1].currency, "CLP");
    assert_eq!(saved[1].counted, None);
    assert_eq!(saved[1].difference, None);
    let recorded: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=10
         AND created_at='2024-01-02 03:04:05'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(recorded, 2);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn close_retry_accepts_a_currency_on_the_second_page() -> sqlx::Result<()> {
    let pool = session_pool().await;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,status)
                 VALUES (10,7,1,7,'closed')",
    )
    .execute(&pool)
    .await?;
    let codes =
        "USD AED AFN ALL AMD AOA ARS AUD AWG AZN BAM BBD BDT BHD BIF BMD BND BOB BRL BSD BTN
                 BWP BYN BZD CAD CDF CHF CLP CNY COP CRC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB
                 EUR FJD FKP GBP GEL GHS GIP GMD GNF KWD";
    let mut insert = sqlx::QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected,counted) ",
    );
    insert.push_values(codes.split_whitespace(), |mut row, code| {
        row.push_bind(1)
            .push_bind(10)
            .push_bind(code)
            .push_bind(1)
            .push_bind(1);
    });
    insert.build().execute(&pool).await?;
    let saved = service
        .close(
            &drawer_user(&[], Some(&[])),
            CloseSessionInput {
                id: 10,
                owner_id: 7,
                business_id: 1,
                staff_id: 7,
                closing_float: 2.0,
                counts: vec![crate::domain::CurrencyCount {
                    currency: "KWD".into(),
                    counted: CurrencyAmount(1235),
                }],
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .counts;
    assert_eq!(saved.len(), 51);
    assert_eq!(saved[50].currency, "KWD");
    assert_eq!(saved[50].counted, Some(CurrencyAmount(1000)));
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn repair_pages_past_conflicts_and_preserves_original_close_metadata() {
    use crate::infrastructure::repair_due_history;
    let pool = session_pool().await;
    sqlx::raw_sql(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
         WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<102)
         SELECT n,7,1,88,99,'closed' FROM seq;
         INSERT INTO pos_session_close_counts
           (business_id,session_id,currency,expected,created_at,history_branch_id,history_actor_id,history_due_at)
         SELECT business_id,id,'KWD',1.235,'2024-02-03 04:05:06',4,7,NOW()
         FROM pos_sessions WHERE business_id=1 ORDER BY id;
         INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected)
         VALUES (1,1,'EUR',5);
         INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,action,entity_type,history_key)
         VALUES (1,5,1,8,'other','session','session.close.counted:1:KWD'),
                (2,5,2,8,'other','session','session.close.counted:2:KWD');",
    ).execute(&pool).await.unwrap();
    let mut conn = pool.acquire().await.unwrap();
    assert!(repair_due_history(&mut conn)
        .await
        .unwrap_err()
        .contains("1 session history"));
    let deferred: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_session_close_counts WHERE business_id=1 AND session_id=1
         AND currency='KWD' AND history_due_at > NOW()",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(deferred, 1);
    sqlx::query(
        "UPDATE pos_session_close_counts SET history_due_at=NOW()
                 WHERE business_id=1 AND session_id=2 AND currency='KWD'",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    repair_due_history(&mut conn).await.unwrap();
    let delivered: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log h JOIN pos_session_close_counts c
         ON c.business_id=h.business_id AND c.session_id=h.session_id AND c.currency='KWD'
         WHERE h.business_id=1 AND h.action='session.close.counted' AND h.created_at='2024-02-03 04:05:06'
           AND h.employee_id=7 AND h.recorded_by_user_id=7 AND h.branch_id=4
           AND h.after_state=JSON_OBJECT('currency','KWD','expected','1.235')
           AND c.history_actor_id=7 AND c.history_branch_id=4 AND c.history_due_at IS NULL",
    ).fetch_one(&mut *conn).await.unwrap();
    assert_eq!(delivered, 101);
    let existing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id IN (1,2) AND action='other' AND employee_id=8"
    ).fetch_one(&mut *conn).await.unwrap();
    assert_eq!(existing, 2);
    let legacy: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=1 AND action='session.close.counted'"
    ).fetch_one(&mut *conn).await.unwrap();
    assert_eq!(legacy, 0);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn history_failure_keeps_the_close_and_worker_retries_original_counts() {
    use crate::infrastructure::repair_due_history;
    let pool = session_pool().await;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    sqlx::raw_sql(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','EUR');
         INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash,status)
           VALUES (10,7,1,7,4,12.34,'open');
         INSERT INTO pos_cash_movements
           (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id)
           VALUES (1,4,10,7,'cash_in',1.235,'KWD','outside','drawer',10);
         ALTER TABLE pos_audit_log ADD CONSTRAINT reject_eur CHECK (history_key <> 'session.close.counted:10:EUR');"
    ).execute(&pool).await.unwrap();
    let input = CloseSessionInput {
        id: 10,
        owner_id: 7,
        business_id: 1,
        staff_id: 7,
        closing_float: 12.0,
        ..Default::default()
    };
    let counts = service
        .close(&drawer_user(&[], Some(&[])), input.clone())
        .await
        .unwrap()
        .counts;
    assert_eq!(counts.len(), 2);
    assert_eq!(counts[0].difference, Some(CurrencyAmount(-340)));
    assert!(service.get(1, 10).await.unwrap().is_closed());
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_session_close_counts c JOIN pos_sessions s
         ON s.business_id=c.business_id AND s.id=c.session_id
         WHERE c.business_id=1 AND c.session_id=10 AND c.currency='EUR'
           AND c.history_due_at IS NOT NULL AND c.created_at=s.closed_at",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(pending, 1);
    let immediate: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=10
          AND history_key='session.close.counted:10:KWD'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(immediate, 1);
    // A failure with a durable retry marker must still return the committed counts.
    let pending_retry = service
        .close(&drawer_user(&[], Some(&[])), input.clone())
        .await
        .unwrap();
    assert_eq!(pending_retry.counts[0].counted, Some(CurrencyAmount(12000)));
    sqlx::query("ALTER TABLE pos_audit_log DROP CHECK reject_eur")
        .execute(&pool)
        .await
        .unwrap();
    repair_due_history(&mut pool.acquire().await.unwrap())
        .await
        .unwrap();
    let retry = service
        .close(
            &drawer_user(&[], Some(&[])),
            CloseSessionInput {
                closing_float: 90.0,
                ..input
            },
        )
        .await
        .unwrap();
    assert_eq!(retry.counts[0].counted, Some(CurrencyAmount(12000)));
    let saved: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log h JOIN pos_session_close_counts c
         ON h.session_id=c.session_id AND h.business_id=c.business_id
            AND h.history_key=CONCAT('session.close.counted:10:',c.currency)
         WHERE c.business_id=1 AND c.session_id=10 AND c.history_due_at IS NULL
           AND h.created_at=c.created_at AND h.branch_id=4 AND h.employee_id=7",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(saved, 2);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn legacy_repair_rechecks_the_authorized_location_under_lock() -> sqlx::Result<()> {
    use crate::application::SessionRepository;

    let pool = session_pool().await;
    let repository = SqlxSessionRepository::new(pool.clone());
    sqlx::raw_sql(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status,closed_at)
           VALUES (10,7,1,7,4,'closed',NOW()), (11,7,1,7,NULL,'closed',NOW());
         INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected,counted,difference)
           VALUES (1,10,'EUR',9,8,-1),(1,11,'EUR',9,8,-1);"
    ).execute(&pool).await?;
    for id in [10, 11] {
        let authorized = repository.get(1, id).await.unwrap();
        assert_eq!(repository.close_counts(&authorized).await.unwrap().len(), 1);
        sqlx::query("UPDATE pos_sessions SET location_id=5 WHERE business_id=1 AND id=?")
            .bind(id)
            .execute(&pool)
            .await?;
        let delivery = repository.deliver_history(&authorized, true).await;
        let branches =
            || async {
                sqlx::query_scalar::<_, i64>(
                "SELECT branch_id FROM pos_audit_log WHERE business_id=1 AND session_id=? LIMIT 2"
            ).bind(id).fetch_all(&pool).await.unwrap()
            };
        assert!(branches().await.is_empty());
        assert!(delivery.is_err());
        sqlx::query("UPDATE pos_sessions SET location_id=? WHERE business_id=1 AND id=?")
            .bind(authorized.location_id)
            .bind(id)
            .execute(&pool)
            .await?;
        for _ in 0..2 {
            repository.deliver_history(&authorized, true).await.unwrap();
        }
        assert_eq!(
            branches().await,
            authorized.location_id.into_iter().collect::<Vec<_>>()
        );
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn legacy_history_is_repaired_only_on_authorized_replay() {
    let pool = session_pool().await;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    sqlx::raw_sql(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','EUR');
         INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status,closed_at)
           VALUES (11,7,1,7,4,'closed','2024-02-03 04:05:06');
         INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected,counted,difference)
           VALUES (1,11,'EUR',9,8,-1),(1,11,'KWD',1.235,NULL,NULL);
         INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,recorded_by_user_id,
                                    action,entity_type,entity_id,history_key,created_at)
           VALUES (1,4,11,7,7,'session.close.counted','session',11,'session.close.counted:11:EUR','2024-02-03 04:05:07');"
    ).execute(&pool).await.unwrap();
    use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
    let service = Arc::new(service);
    let replay = |business_id, user_id, is_owner, is_admin, permission: &str| {
        let user = AuthUser {
            user_id,
            business_id,
            effective_access: Some(EffectiveAccess {
                is_owner,
                is_admin,
                apps: vec![EffectiveAppAccess {
                    app_id: APP_POS.into(),
                    licensed: true,
                    has_access: true,
                    permissions: vec![permission.into()],
                    permission_scopes: [(permission.into(), vec![])].into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        close_session(
            State(service.clone()),
            Extension(user),
            Path("11".into()),
            Request::new(axum::body::Body::from(r#"{"closing_float":9}"#)),
        )
    };
    for (business, user, owner, admin, grant, status) in [
        (2, 7, true, false, "pos:orders:view", StatusCode::NOT_FOUND),
        (1, 8, false, true, "pos:orders:view", StatusCode::NOT_FOUND),
        (1, 7, false, false, "pos:orders:view", StatusCode::FORBIDDEN),
    ] {
        assert_eq!(
            replay(business, user, owner, admin, grant).await.status(),
            status
        );
    }
    let repaired = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=11
             AND history_key='session.close.counted:11:KWD' AND employee_id=7 AND branch_id=4
             AND created_at='2024-02-03 04:05:06'
             AND after_state=JSON_OBJECT('currency','KWD','expected','1.235')",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert_eq!(repaired().await, 0);
    sqlx::query(
        "ALTER TABLE pos_audit_log ADD CONSTRAINT reject_legacy
         CHECK (history_key <> 'session.close.counted:11:KWD')",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        replay(1, 7, false, false, "pos:orders:create")
            .await
            .status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(repaired().await, 0);
    assert!(service.get(1, 11).await.unwrap().is_closed());
    sqlx::query("ALTER TABLE pos_audit_log DROP CHECK reject_legacy")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        replay(1, 7, false, false, "pos:orders:create")
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(repaired().await, 1);
    let existing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=11
         AND history_key='session.close.counted:11:EUR' AND after_state IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(existing, 1);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn legacy_replay_checks_event_identity_and_currency_state_without_rewriting_history(
) -> sqlx::Result<()> {
    let pool = session_pool().await;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    sqlx::raw_sql(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status,closed_at)
         WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<6)
         SELECT n,7,1,7,4,'closed','2024-02-03 04:05:06' FROM seq;
         INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected,counted,difference)
         SELECT business_id,id,'EUR',9,8,-1 FROM pos_sessions WHERE business_id=1;
         INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,recorded_by_user_id,
                                    action,entity_type,entity_id,history_key,after_state,created_at)
         SELECT 1,IF(id=3,5,4),id,7,IF(id=4,NULL,7),'session.close.counted','session',id,
                CONCAT('session.close.counted:',id,':EUR'),
                IF(id=4,NULL,JSON_OBJECT('currency','EUR','expected','9.00','counted',IF(id=2,'7.00','8.00'),'difference','-1.00')),
                IF(id=5,'2024-02-03 04:05:05','2024-02-03 04:05:07')
         FROM pos_sessions WHERE business_id=1 AND id<6;
         INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,recorded_by_user_id,
                                    action,entity_type,entity_id,history_key,after_state)
         VALUES (2,4,6,7,7,'session.close.counted','session',6,'session.close.counted:6:EUR',JSON_OBJECT('expected','55.00'));"
    ).execute(&pool).await?;
    for id in 1..=6 {
        let result = service
            .close(
                &drawer_user(&[], Some(&[])),
                CloseSessionInput {
                    id,
                    business_id: 1,
                    owner_id: 7,
                    staff_id: 7,
                    closing_float: 8.0,
                    ..Default::default()
                },
            )
            .await;
        if matches!(id, 1 | 6) {
            assert!(result.is_ok(), "session {id}: {result:?}");
        } else {
            assert!(
                matches!(result, Err(SessionError::Other(_))),
                "session {id}: {result:?}"
            );
        }
    }
    let preserved: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND
            ((session_id=1 AND created_at='2024-02-03 04:05:07')
          OR (session_id=2 AND after_state->>'$.counted'='7.00')
          OR (session_id=3 AND branch_id=5)
          OR (session_id=4 AND recorded_by_user_id IS NULL AND after_state IS NULL)
          OR (session_id=5 AND created_at='2024-02-03 04:05:05')
          OR (session_id=6 AND after_state->>'$.expected'='9.00'))",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(preserved, 6);
    let other: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=2 AND session_id=6
         AND after_state=JSON_OBJECT('expected','55.00')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(other, 1);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn close_requires_positive_staff_before_closing_or_replaying() -> sqlx::Result<()> {
    let pool = session_pool().await;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    sqlx::raw_sql(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','EUR');
         INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
           VALUES (10,7,1,7,4,'open'),(11,7,1,7,4,'closed');
         INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected)
           VALUES (1,11,'EUR',5);",
    ).execute(&pool).await?;
    for staff_id in [0, -1] {
        for id in [11, 10] {
            let result = service
                .close(
                    &drawer_user(&[], Some(&[])),
                    CloseSessionInput {
                        id,
                        business_id: 1,
                        owner_id: 7,
                        staff_id,
                        closing_float: 5.0,
                        ..Default::default()
                    },
                )
                .await;
            assert!(
                matches!(result, Err(SessionError::SessionNotFound)),
                "{result:?}"
            );
        }
    }
    assert!(!service.get(1, 10).await.unwrap().is_closed());
    let events: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id IN (10,11)",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(events, 0);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn worker_recovers_after_commit_before_delivery_and_skips_locationless_counts() {
    use crate::application::SessionRepository;
    use crate::infrastructure::repair_due_history;
    use crate::infrastructure::SessionBaseCurrencyReader;
    struct BaseCurrency;

    #[async_trait::async_trait]
    impl SessionBaseCurrencyReader for BaseCurrency {
        async fn base_currency(
            &self,
            _: &mut sqlx::MySqlConnection,
            _: i64,
        ) -> Result<String, String> {
            Ok("JPY".into())
        }
    }

    let pool = session_pool().await;
    let repository =
        SqlxSessionRepository::new_with_base_currency(pool.clone(), Arc::new(BaseCurrency));
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
         VALUES (20,7,1,7,4,'open'), (21,7,1,7,NULL,'open')",
    )
    .execute(&pool)
    .await
    .unwrap();
    // Stop at the commit boundary without running the service's immediate delivery.
    for id in [20, 21] {
        repository
            .close(
                &CloseSessionInput {
                    id,
                    business_id: 1,
                    owner_id: 7,
                    staff_id: 7,
                    closing_float: 1.0,
                    ..Default::default()
                },
                (id == 20).then_some(4),
                crate::application::CloseLock::ById,
            )
            .await
            .unwrap();
    }
    let snapshots = sqlx::query_as::<_, (i64, Option<i64>, i64)>(
        "SELECT history_actor_id,history_branch_id,CAST(history_due_at IS NOT NULL AS SIGNED)
         FROM pos_session_close_counts WHERE business_id=1 ORDER BY id LIMIT 2",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(snapshots, [(7, Some(4), 1), (7, None, 0)]);
    sqlx::query(
        "UPDATE pos_sessions SET staff_id=8,location_id=9 WHERE business_id=1 AND id IN (20,21)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let reassigned = repository.get(1, 20).await.unwrap();
    assert!(matches!(
        repository.close_counts(&reassigned).await,
        Err(SessionError::SessionNotFound)
    ));
    repair_due_history(&mut pool.acquire().await.unwrap())
        .await
        .unwrap();
    let events = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT session_id,employee_id,branch_id FROM pos_audit_log WHERE business_id=1 ORDER BY id LIMIT 2",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(events, [(20, 7, 4)]);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn repair_accepts_only_matching_events_written_between_close_and_now() {
    use crate::infrastructure::repair_due_history;

    let pool = session_pool().await;
    sqlx::raw_sql(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
         VALUES (1,7,1,7,4,'closed'),(2,7,1,7,4,'closed'),(3,7,1,7,4,'closed'),
                (4,7,1,7,4,'closed'),(5,7,1,7,4,'closed'),(6,7,1,7,4,'closed');
         INSERT INTO pos_session_close_counts
           (business_id,session_id,currency,expected,created_at,history_branch_id,history_actor_id,history_due_at)
         SELECT business_id,id,'KWD',1.235,'2024-01-01 00:00:00',4,7,NOW()
         FROM pos_sessions WHERE business_id=1;
         INSERT INTO pos_audit_log
           (business_id,branch_id,session_id,employee_id,recorded_by_user_id,action,entity_type,
            entity_id,history_key,after_state,created_at)
         SELECT business_id,4,id,7,IF(id=6,8,7),'session.close.counted','session',id,
                CONCAT('session.close.counted:',id,':KWD'),
                JSON_OBJECT('currency','KWD','expected',IF(id=2,'1.236','1.235')),
                CASE id WHEN 3 THEN '2023-12-31 23:59:59'
                        WHEN 4 THEN NOW() + INTERVAL 1 DAY
                        WHEN 5 THEN NULL ELSE '2024-01-01 00:00:10' END
         FROM pos_sessions WHERE business_id=1;",
    )
    .execute(&pool)
    .await
    .unwrap();

    let events = || async {
        sqlx::query_as::<_, (i64, i64, i64, String, String, Option<chrono::NaiveDateTime>)>(
            "SELECT id,session_id,recorded_by_user_id,history_key,CAST(after_state AS CHAR),
                    CAST(created_at AS DATETIME)
             FROM pos_audit_log WHERE business_id=1 ORDER BY id LIMIT 7",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = events().await;
    assert_eq!(before.len(), 6);
    let failure = repair_due_history(&mut pool.acquire().await.unwrap())
        .await
        .unwrap_err();
    assert_eq!(events().await, before);
    let delivered = sqlx::query_scalar::<_, i64>(
        "SELECT session_id FROM pos_session_close_counts
         WHERE business_id=1 AND history_due_at IS NULL AND created_at='2024-01-01 00:00:00'
         ORDER BY session_id LIMIT 7",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(delivered, [1]);
    assert!(failure.contains("5 session history events deferred"));
}

async fn drawer_with_paged_currencies() -> (sqlx::MySqlPool, Arc<SessionsService>, &'static str) {
    let pool = session_pool().await;
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name,currency)
            VALUES (4,7,1,'Till','USD'),(5,7,2,'Other','EUR');
         INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,opening_cash)
            VALUES (10,7,1,7,4,10),(11,7,2,7,5,20);
         INSERT INTO pos_cash_movements
            (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id)
            VALUES (2,5,10,7,'cash_in',500,'USD','outside','drawer',10);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let codes = "AED AFN ALL AMD AOA ARS AUD AWG AZN BAM BBD BDT BHD BIF BMD BND BOB BRL BSD BTN
        BWP BYN BZD CAD CDF CHF CLP CNY COP CRC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB
        EUR FJD FKP GBP GEL GHS GIP GMD GNF GTQ KWD USD";
    for (index, code) in codes.split_whitespace().enumerate() {
        let id = index as i64 + 1;
        // The page boundary must use the same normalization as the currency groups.
        let code = if code == "GTQ" { " gtq " } else { code };
        sqlx::query(
            "INSERT INTO pos_cash_movements
                (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id)
             VALUES (1,4,10,7,'cash_in',?,?,'outside','drawer',10)",
        )
        .bind(if code == "KWD" { "1.235" } else { "1" })
        .bind(code)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO pos_orders(id,owner_id,business_id,order_number,session_id,payment_status,total)
             VALUES (?,7,1,?,10,'paid',2)",
        )
        .bind(id)
        .bind(id.to_string())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO pos_order_cash_lines
                (business_id,order_id,session_id,direction,currency,amount,exchange_rate,
                 base_amount,order_currency,order_exchange_rate)
             VALUES (1,?,10,'tendered',?,3,1,3,'USD',1),(1,?,10,'change',?,1,1,1,'USD',1)",
        )
        .bind(id)
        .bind(code)
        .bind(id)
        .bind(code)
        .execute(&pool)
        .await
        .unwrap();
    }

    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    ));
    (pool, service, codes)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn count_currencies_include_movements_and_sales_past_the_first_page() {
    let (pool, service, codes) = drawer_with_paged_currencies().await;
    let cash = service
        .cash(1, &drawer_user(&[4], Some(&[4])), 10)
        .await
        .unwrap();
    assert_eq!((cash.paid_ins, cash.cash_sales), (100, 200));
    assert_eq!(cash.other_currencies.len(), 51);
    assert_eq!(cash.movement_totals.len(), 52);
    assert!(cash.movement_totals.iter().any(|row| row.currency == "GTQ"));
    assert_eq!(
        cash.other_currencies.last().unwrap().expected(),
        CurrencyAmount(3235)
    );
    let projected = service
        .count_currencies(1, &drawer_user(&[4], None), 10)
        .await
        .unwrap();
    assert_eq!(projected.base_currency, "USD");
    assert_eq!(
        projected.other_currencies,
        codes.split_whitespace().take(51).collect::<Vec<_>>()
    );

    let close = |user, counts: Vec<serde_json::Value>| {
        let payload = serde_json::json!({"closing_float": 13, "counts": counts});
        close_session(
            State(service.clone()),
            Extension(user),
            Path("10".into()),
            Request::new(axum::body::Body::from(payload.to_string())),
        )
    };
    // The wire limit applies before null entries are removed.
    let oversized = close(drawer_user(&[4], None), vec![serde_json::Value::Null; 201]).await;
    assert_eq!(oversized.status(), StatusCode::BAD_REQUEST);
    assert!(service.get(1, 10).await.unwrap().is_open());

    let counts = projected
        .other_currencies
        .iter()
        .map(|code| {
            let amount = if code == "KWD" { 3.235 } else { 3.0 };
            serde_json::json!({"currency":code, "counted":amount})
        })
        .collect();
    let closed = close(drawer_user(&[4], None), counts).await;
    assert_eq!(closed.status(), StatusCode::OK);
    let verified: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_session_close_counts c
         JOIN pos_audit_log h ON h.business_id=c.business_id AND h.session_id=c.session_id
           AND h.history_key=CONCAT('session.close.counted:10:',c.currency)
         WHERE c.business_id=1 AND c.session_id=10 AND c.counted=c.expected
           AND c.difference=0 AND c.history_due_at IS NULL
           AND h.branch_id=4 AND h.employee_id=7 AND h.created_at=c.created_at",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(verified, 52);

    let changed = projected
        .other_currencies
        .iter()
        .map(|code| serde_json::json!({"currency":code, "counted":0}))
        .collect();
    let replay = close(drawer_user(&[4], Some(&[4])), changed).await;
    assert_eq!(replay.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(replay.into_body(), 1 << 20)
        .await
        .unwrap();
    let payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let saved = payload["counts"].as_array().unwrap();
    assert_eq!(saved.len(), 52);
    assert_eq!(saved[0]["currency"], "USD");
    assert_eq!(saved[0]["counted"], 13);
    for (row, code) in saved[1..].iter().zip(&projected.other_currencies) {
        assert_eq!(row["currency"], code.as_str());
        assert_eq!(row["counted"], row["expected"]);
        assert_eq!(row["difference"], 0);
    }
    assert_eq!(saved.last().unwrap()["counted"], 3.235);
    let events: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=10",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(events, 52);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn blind_count_requires_create_at_the_open_drawer_and_returns_only_currency_precision(
) -> sqlx::Result<()> {
    use crate::application::SessionRepository;
    use onion_platform::feature_access::feature_permission_for_request;
    use StatusCode as Status;

    let pool = session_pool().await;
    let repository = SqlxSessionRepository::new_with_base_currency(pool.clone(), Arc::new(Tenant));
    let service = Arc::new(SessionsService::new(
        Arc::new(repository.clone()),
        Arc::new(Tenant),
    ));
    sqlx::raw_sql(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','JPY');
         INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash,status)
          VALUES (10,7,1,7,4,975,'open'),(11,7,1,8,4,0,'open'),(12,7,2,7,4,60,'open'),
                 (13,7,1,7,NULL,0,'open'),(14,7,1,7,4,0,'closed');
         INSERT INTO pos_cash_movements
           (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id)
          VALUES (1,4,10,7,'cash_in',1.235,'KWD','outside','drawer',10),
                 (1,4,10,7,'cash_in',3,'EUR','outside','drawer',10),
                 (2,4,10,7,'cash_in',25,'GBP','outside','drawer',10);"
    ).execute(&pool).await?;
    let read = |user, id: i64| {
        get_session_count_currencies(
            State(service.clone()),
            Extension(user),
            Path(id.to_string()),
        )
    };
    let body = |response: Response| async move {
        assert_eq!(response.status(), Status::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
    };
    let mut cashier = drawer_user(&[4], None);
    let app = &mut cashier.effective_access.as_mut().unwrap().apps[0];
    app.permissions.retain(|key| key == "pos:orders:create");
    app.permission_scopes
        .retain(|key, _| key == "pos:orders:create");
    if let Some((app, permission)) = feature_permission_for_request(
        &axum::http::Method::GET,
        "/pos/session/v1/sessions/10/count-currencies",
    ) {
        assert!(cashier.has_app_permission(app, permission));
    }
    assert_eq!(
        body(read(cashier.clone(), 10).await).await,
        serde_json::json!({
            "base_currency": {"currency":"JPY","minor_units":0},
            "other_currencies": [{"currency":"EUR","minor_units":2},{"currency":"KWD","minor_units":3}]
        })
    );
    let empty = serde_json::json!({
        "base_currency": {"currency":"USD","minor_units":2},
        "other_currencies": []
    });
    assert_eq!(body(read(drawer_user(&[], None), 13).await).await, empty);
    assert_eq!(
        body(
            read(
                AuthUser {
                    business_id: 2,
                    ..cashier.clone()
                },
                12
            )
            .await
        )
        .await,
        empty
    );
    for id in [11, 12, 14] {
        assert_eq!(read(cashier.clone(), id).await.status(), Status::NOT_FOUND);
    }
    assert_eq!(read(cashier.clone(), 13).await.status(), Status::FORBIDDEN);
    assert_eq!(
        read(drawer_user(&[5], Some(&[4])), 10).await.status(),
        Status::FORBIDDEN
    );
    cashier.effective_access.as_mut().unwrap().apps[0]
        .permissions
        .clear();
    assert_eq!(read(cashier.clone(), 10).await.status(), Status::FORBIDDEN);
    for (owner, admin) in [(true, false), (false, true)] {
        let mut user = cashier.clone();
        let access = user.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        assert_eq!(read(user.clone(), 10).await.status(), Status::OK);
        assert_eq!(read(user, 11).await.status(), Status::NOT_FOUND);
    }
    let open = repository.get(1, 10).await.unwrap();
    sqlx::query("UPDATE pos_sessions SET status='closed' WHERE business_id=1 AND id=10")
        .execute(&pool)
        .await?;
    assert!(matches!(
        repository.session_cash(&open).await,
        Err(SessionError::SessionNotFound)
    ));
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn lost_close_acknowledgement_survives_revocation_and_worker_repair() -> sqlx::Result<()> {
    use crate::infrastructure::repair_due_history;
    use serde_json::json;
    let (pool, service, codes) = drawer_with_paged_currencies().await;
    let other: Vec<_> = codes.split_whitespace().take(51).collect();
    assert_eq!(other[50], "KWD");
    let submit = |user| {
        let payload = json!({"closing_float":13, "counts":[{"currency":"KWD","counted":3.125}]});
        close_session(
            State(service.clone()),
            Extension(user),
            Path("10".into()),
            Request::new(axum::body::Body::from(payload.to_string())),
        )
    };
    sqlx::query("ALTER TABLE pos_audit_log ADD CONSTRAINT reject_kwd CHECK (history_key <> 'session.close.counted:10:KWD')")
        .execute(&pool).await?;
    let cashier = drawer_user(&[4], Some(&[4]));
    let lost = submit(cashier.clone()).await;
    assert_eq!(lost.status(), StatusCode::OK);
    drop(lost);
    sqlx::raw_sql(
        "ALTER TABLE pos_audit_log DROP CHECK reject_kwd;
         UPDATE pos_cash_movements SET amount=99 WHERE business_id=1 AND session_id=10;",
    )
    .execute(&pool)
    .await?;
    let denied = submit(drawer_user(&[5], Some(&[4]))).await;
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_session_close_counts
         WHERE business_id=1 AND session_id=10 AND currency='KWD' AND history_due_at IS NOT NULL",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(pending, 1);
    repair_due_history(&mut *pool.acquire().await?)
        .await
        .unwrap();
    let repaired: String = sqlx::query_scalar(
        "SELECT CAST(h.after_state AS CHAR) FROM pos_audit_log h
         JOIN pos_session_close_counts c ON h.business_id=c.business_id AND h.session_id=c.session_id
         WHERE h.business_id=1 AND h.session_id=10 AND h.history_key='session.close.counted:10:KWD'
           AND h.branch_id=4 AND h.employee_id=7 AND h.created_at=c.created_at
           AND c.currency='KWD' AND c.history_due_at IS NULL",
    ).fetch_one(&pool).await?;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&repaired).unwrap(),
        json!({"currency":"KWD","expected":"3.235","counted":"3.125","difference":"-0.110"})
    );

    let replay = submit(cashier).await;
    assert_eq!(replay.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(replay.into_body(), 1 << 20)
        .await
        .unwrap();
    let payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(payload["replayed"], true);
    let saved = payload["counts"].as_array().unwrap();
    assert_eq!(saved.len(), 52);
    assert_eq!(
        saved[0],
        json!({"currency":"USD","expected":13,"counted":13,"difference":0})
    );
    for (row, code) in saved[1..51].iter().zip(&other) {
        assert_eq!(row, &json!({"currency":code,"expected":3}));
    }
    assert_eq!(
        saved[51],
        json!({"currency":"KWD","expected":3.235,"counted":3.125,"difference":-0.11})
    );
    let events: (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(DISTINCT history_key),
                COUNT(CASE WHEN JSON_EXTRACT(after_state,'$.counted') IS NULL
                            AND JSON_EXTRACT(after_state,'$.difference') IS NULL THEN 1 END)
         FROM pos_audit_log WHERE business_id=1 AND session_id=10",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(events, (52, 52, 50));
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn current_session_finds_only_the_authorized_staff_drawer() -> sqlx::Result<()> {
    use onion_platform::feature_access::feature_permission_for_request;
    use serde_json::json;
    use StatusCode as Status;

    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    ));
    let read = |user| get_current_session(State(service.clone()), Extension(user));
    let body = |response: Response, status| async move {
        assert_eq!(response.status(), status);
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
    };
    let mut cashier = drawer_user(&[4, 6], None);
    let app = &mut cashier.effective_access.as_mut().unwrap().apps[0];
    app.permissions.retain(|key| key == "pos:orders:create");
    app.permission_scopes
        .retain(|key, _| key == "pos:orders:create");
    if let Some((app, permission)) =
        feature_permission_for_request(&axum::http::Method::GET, "/pos/session/v1/sessions/current")
    {
        assert!(cashier.has_app_permission(app, permission));
    }
    let mut viewer = drawer_user(&[], Some(&[]));
    let app = &mut viewer.effective_access.as_mut().unwrap().apps[0];
    app.permissions.retain(|key| key != "pos:orders:create");
    app.permission_scopes.remove("pos:orders:create");
    sqlx::query(
        "INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,status,opened_at)
         VALUES (11,7,2,7,4,'open',NULL),(12,7,1,8,4,'open',NULL),
                (13,7,1,7,4,'closed',NULL),(14,7,1,0,4,'open',NULL)",
    )
    .execute(&pool)
    .await?;
    let none = json!({"has_open_session":false});
    let forbidden = json!({"message":PERMISSION_DENIED});
    assert_eq!(body(read(cashier.clone()).await, Status::OK).await, none);
    for user in [
        viewer.clone(),
        drawer_user(&[0, -1], Some(&[])),
        AuthUser {
            user_id: 0,
            ..cashier.clone()
        },
    ] {
        assert_eq!(body(read(user).await, Status::FORBIDDEN).await, forbidden);
    }
    assert_eq!(
        body(
            read(AuthUser {
                business_id: 2,
                ..cashier.clone()
            })
            .await,
            Status::OK
        )
        .await,
        json!({"has_open_session":true,"session":{"id":"11","location_id":"4"}})
    );

    sqlx::query(
        "INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,opening_cash,status,opened_at)
         VALUES (10,7,1,7,4,975,'open','2024-01-01')",
    ).execute(&pool).await?;
    let mut insert = sqlx::QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,status,opened_at) ",
    );
    insert.push_values(100..200, |mut row, id| {
        row.push_bind(id)
            .push_bind(7)
            .push_bind(1)
            .push_bind(7)
            .push_bind(4)
            .push_bind("closed")
            .push_bind("2024-01-02");
    });
    insert.build().execute(&pool).await?;
    let page = service
        .list(1, PosLocationScope::BusinessWide)
        .await
        .unwrap();
    assert_eq!(page.len(), 100);
    assert!(page.iter().all(|session| session.id != 10));
    let opened = "2024-01-01T00:00:00Z";
    let located = json!({"has_open_session":true,
        "session":{"id":"10","location_id":"4","opened_at":opened}});
    assert_eq!(body(read(cashier.clone()).await, Status::OK).await, located);
    assert_eq!(
        body(read(viewer.clone()).await, Status::FORBIDDEN).await,
        forbidden
    );
    assert_eq!(
        body(read(drawer_user(&[5], Some(&[4]))).await, Status::FORBIDDEN).await,
        forbidden
    );
    for (owner, admin) in [(true, false), (false, true)] {
        let mut user = viewer.clone();
        let access = user.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        assert_eq!(body(read(user).await, Status::OK).await, located);
    }

    sqlx::query("UPDATE pos_sessions SET location_id=NULL WHERE business_id=1 AND id=10")
        .execute(&pool)
        .await?;
    assert_eq!(
        body(read(cashier.clone()).await, Status::FORBIDDEN).await,
        forbidden
    );
    assert_eq!(
        body(read(drawer_user(&[], None)).await, Status::OK).await,
        json!({"has_open_session":true,"session":{"id":"10","opened_at":opened}})
    );
    sqlx::query("UPDATE pos_sessions SET status='open' WHERE business_id=1 AND id=13")
        .execute(&pool)
        .await?;
    assert_eq!(
        body(read(cashier).await, Status::FORBIDDEN).await,
        forbidden
    );
    assert_eq!(
        body(read(drawer_user(&[], None)).await, Status::CONFLICT).await,
        json!({"message":"Multiple open sessions"})
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn bound_close_only_replays_a_closed_drawer_and_preserves_its_successor() -> sqlx::Result<()>
{
    use serde_json::json;
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new_with_base_currency(
            pool.clone(),
            Arc::new(Tenant),
        )),
        Arc::new(Tenant),
    ));
    sqlx::raw_sql(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency)
          VALUES (4,7,1,'Till','USD'),(5,7,1,'Other','USD');
         INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash,status)
          VALUES (10,7,1,7,4,45,'open');
         INSERT INTO pos_cash_movements
           (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id)
          VALUES (1,4,10,7,'cash_in',1.235,'KWD','outside','drawer',10);"
    ).execute(&pool).await?;
    let send = |user, id: i64, mode: &str, location: &str, count: f64| {
        let payload = json!({
            "mode": mode, "expected_staff_id":"7", "locationless":false,
            "expected_location_id":location, "closing_float":count,
            "counts":[{"currency":"KWD","counted":1.235}]
        });
        bound_close_session(
            State(service.clone()),
            Extension(user),
            Path(id.to_string()),
            axum::http::Request::builder()
                .header("X-Business-Id", "1")
                .body(axum::body::Body::from(payload.to_string()))
                .unwrap(),
        )
    };
    let cashier = drawer_user(&[4, 5], Some(&[4, 5]));
    let replay = send(cashier.clone(), 10, "closed_only", "4", 45.).await;
    assert_eq!(replay.status(), StatusCode::NOT_FOUND);
    assert!(service.get(1, 10).await.unwrap().is_open());
    assert_eq!(
        send(cashier.clone(), 10, "verified_current", "5", 45.)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert!(service.get(1, 10).await.unwrap().is_open());
    let lost = send(cashier.clone(), 10, "verified_current", "4", 45.).await;
    assert_eq!(lost.status(), StatusCode::OK);
    drop(lost);
    sqlx::query("INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash,status)
        VALUES (11,7,1,7,4,22,'open')").execute(&pool).await?;
    let body = |response: Response| async move {
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
    };
    for count in [45., 30.] {
        let blind = send(drawer_user(&[4], None), 10, "closed_only", "4", count).await;
        assert_eq!(
            body(blind).await,
            json!({"message":"Session closed successfully","replayed":true})
        );
        let visible = body(send(cashier.clone(), 10, "closed_only", "4", count).await).await;
        assert_eq!(visible["replayed"], true);
        assert_eq!(visible["counts"][0]["counted"], 45.);
        assert_eq!(visible["counts"][1]["counted"], 1.235);
    }
    assert!(service.get(1, 11).await.unwrap().is_open());
    let events: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND action='session.close.counted'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(events, 2);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn bound_close_rejects_malformed_identity_and_keeps_deliberate_zero() -> sqlx::Result<()> {
    use serde_json::{json, Value};
    use StatusCode as Status;
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new_with_base_currency(
            pool.clone(),
            Arc::new(Tenant),
        )),
        Arc::new(Tenant),
    ));
    sqlx::raw_sql(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
          VALUES (10,7,1,7,4,'open');
         INSERT INTO pos_cash_movements
           (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id)
          VALUES (1,4,10,7,'cash_in',1.235,'KWD','outside','drawer',10),
                 (1,4,10,7,'cash_in',1,'EUR','outside','drawer',10);"
    ).execute(&pool).await?;
    let send = |id: &str, headers: &[&str], payload: &Value| {
        let mut req = axum::http::Request::builder();
        for header in headers {
            req = req.header("X-Business-Id", *header);
        }
        bound_close_session(
            State(service.clone()),
            Extension(drawer_user(&[], Some(&[]))),
            Path(id.to_owned()),
            req.body(axum::body::Body::from(payload.to_string()))
                .unwrap(),
        )
    };
    let valid = json!({
        "id":"10","mode":"verified_current","expected_staff_id":"7","locationless":false,
        "expected_location_id":"4","closing_float":0,"counts":[{"currency":"KWD","counted":0}]
    });
    for field in [
        "mode",
        "expected_staff_id",
        "locationless",
        "expected_location_id",
        "closing_float",
    ] {
        let mut body = valid.clone();
        body.as_object_mut().unwrap().remove(field);
        assert_eq!(
            send("10", &["1"], &body).await.status(),
            Status::BAD_REQUEST,
            "{field}"
        );
    }
    for (field, bad) in [
        ("id", json!("11")),
        ("id", json!(null)),
        ("id", json!(10)),
        ("expected_staff_id", json!("07")),
        ("expected_staff_id", json!(7)),
        ("mode", json!("legacy")),
        ("mode", json!("verified_current ")),
        ("locationless", json!(true)),
        ("locationless", json!("false")),
        ("expected_location_id", json!("0")),
        ("expected_location_id", json!("04")),
        ("expected_location_id", json!(null)),
        ("terminal_id", json!("0")),
        ("terminal_id", json!(3)),
        ("terminal_id", json!(null)),
        ("closing_float", json!(null)),
        ("counts", json!(null)),
        ("counts", json!([null])),
        ("counts", json!({})),
        ("counts", json!([{"currency":"KWD"}])),
        ("counts", json!([{"counted":0}])),
        ("counts", json!([{"currency":"KWD","counted":null}])),
        ("counts", json!([{"currency":"KWD","counted":"0"}])),
        ("counts", json!([{"currency":"KWD","counted":-1}])),
        ("counts", json!([{"currency":"KWD","counted":0.0001}])),
        ("counts", json!([["KWD", 0]])),
        ("locationId", json!("4")),
        (
            "counts",
            json!([{"currency":"KWD","counted":0,"other":false}]),
        ),
    ] {
        let mut body = valid.clone();
        body[field] = bad;
        assert_eq!(
            send("10", &["1"], &body).await.status(),
            Status::BAD_REQUEST,
            "{body}"
        );
    }
    for headers in [&[][..], &["1", "1"], &["01"], &["0"]] {
        assert_eq!(
            send("10", headers, &valid).await.status(),
            Status::BAD_REQUEST
        );
    }
    assert_eq!(
        send("010", &["1"], &valid).await.status(),
        Status::BAD_REQUEST
    );
    assert_eq!(send("10", &["2"], &valid).await.status(), Status::FORBIDDEN);
    let mut other = valid.clone();
    other["expected_staff_id"] = json!("8");
    assert_eq!(send("10", &["1"], &other).await.status(), Status::FORBIDDEN);
    assert_eq!(
        send(
            "10",
            &["1"],
            &json!(["10", "verified_current", "7", false, "4", 0, []])
        )
        .await
        .status(),
        Status::BAD_REQUEST
    );

    // Force the final currency insert to fail after the status update and earlier inserts.
    sqlx::query(
        "INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected)
        VALUES (1,10,'KWD',1)",
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        send("10", &["1"], &valid).await.status(),
        Status::INTERNAL_SERVER_ERROR
    );
    assert!(service.get(1, 10).await.unwrap().is_open());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM pos_session_close_counts
        WHERE business_id=1 AND session_id=10"
        )
        .fetch_one(&pool)
        .await?,
        1
    );
    sqlx::query("DELETE FROM pos_session_close_counts WHERE business_id=1 AND session_id=10 AND currency='KWD'").execute(&pool).await?;
    let first = send("10", &["1"], &valid).await;
    assert_eq!(first.status(), Status::OK);
    let bytes = axum::body::to_bytes(first.into_body(), 4096).await.unwrap();
    let ack: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(ack["replayed"], false);
    assert_eq!(ack["counts"][0]["counted"], 0.);
    assert_eq!(ack["counts"][1], json!({"currency":"EUR","expected":1}));
    assert_eq!(ack["counts"][2]["counted"], 0.);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn bound_close_requires_the_original_business_staff_location_and_current_grant(
) -> sqlx::Result<()> {
    use serde_json::json;
    use StatusCode as Status;
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new_with_base_currency(
            pool.clone(),
            Arc::new(Tenant),
        )),
        Arc::new(Tenant),
    ));
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
          VALUES (10,7,1,7,4,'open'),(11,7,1,7,5,'open'),(12,7,2,7,4,'open'),(13,7,1,8,4,'open')",
    )
    .execute(&pool)
    .await?;
    let send = |user: AuthUser, id: i64, location: Option<i64>, mode: &str| {
        let mut payload = json!({
            "mode":mode,"expected_staff_id":"7","locationless":location.is_none(),"closing_float":0
        });
        if let Some(id) = location {
            payload["expected_location_id"] = json!(id.to_string());
        }
        let req = axum::http::Request::builder()
            .header("X-Business-Id", user.business_id)
            .body(axum::body::Body::from(payload.to_string()))
            .unwrap();
        bound_close_session(
            State(service.clone()),
            Extension(user),
            Path(id.to_string()),
            req,
        )
    };
    let mut viewer = drawer_user(&[], Some(&[]));
    viewer.effective_access.as_mut().unwrap().apps[0]
        .permissions
        .retain(|p| p != "pos:orders:create");
    let wide = drawer_user(&[], None);
    let current = "verified_current";
    let replay = "closed_only";
    for mode in [current, replay] {
        for user in [viewer.clone(), drawer_user(&[5], Some(&[4]))] {
            assert_eq!(
                send(user, 10, Some(4), mode).await.status(),
                Status::FORBIDDEN
            );
        }
        for id in [12, 13] {
            assert_eq!(
                send(wide.clone(), id, Some(4), mode).await.status(),
                Status::NOT_FOUND
            );
        }
    }
    assert_eq!(
        send(wide.clone(), 10, Some(4), current).await.status(),
        Status::CONFLICT
    );
    assert_eq!(
        send(drawer_user(&[4], None), 10, Some(4), current)
            .await
            .status(),
        Status::FORBIDDEN
    );
    assert!(service.get(1, 10).await.unwrap().is_open());
    assert!(service.get(1, 11).await.unwrap().is_open());
    sqlx::query("UPDATE pos_sessions SET status='closed' WHERE business_id=1 AND id=11")
        .execute(&pool)
        .await?;
    assert_eq!(
        send(wide.clone(), 11, Some(5), replay).await.status(),
        Status::NOT_FOUND
    );
    assert_eq!(
        send(wide.clone(), 10, None, current).await.status(),
        Status::NOT_FOUND
    );
    assert_eq!(
        send(wide.clone(), 10, Some(4), current).await.status(),
        Status::OK
    );
    for (owner, admin) in [(true, false), (false, true)] {
        let mut user = viewer.clone();
        let access = user.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        assert_eq!(
            send(user.clone(), 13, Some(4), current).await.status(),
            Status::NOT_FOUND
        );
        assert_eq!(
            send(user.clone(), 10, Some(5), replay).await.status(),
            Status::NOT_FOUND
        );
        assert_eq!(send(user, 10, Some(4), replay).await.status(), Status::OK);
    }
    assert_eq!(
        send(viewer, 10, Some(4), replay).await.status(),
        Status::FORBIDDEN
    );
    sqlx::query("UPDATE pos_sessions SET location_id=5 WHERE business_id=1 AND id=10")
        .execute(&pool)
        .await?;
    for location in [4, 5] {
        assert_eq!(
            send(wide.clone(), 10, Some(location), replay)
                .await
                .status(),
            Status::NOT_FOUND
        );
    }
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
        VALUES (14,7,1,7,NULL,'open')",
    )
    .execute(&pool)
    .await?;
    for mode in [current, replay] {
        assert_eq!(
            send(wide.clone(), 14, Some(4), mode).await.status(),
            Status::NOT_FOUND
        );
        assert_eq!(
            send(drawer_user(&[4], None), 14, None, mode).await.status(),
            Status::FORBIDDEN
        );
        assert_eq!(
            send(wide.clone(), 14, None, mode).await.status(),
            Status::OK
        );
    }
    assert!(service.get(2, 12).await.unwrap().is_open());
    assert!(service.get(1, 13).await.unwrap().is_open());
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn keyed_close_rechecks_access_before_replaying_the_recorded_counts() -> sqlx::Result<()> {
    use onion_platform::idempotency::{
        idempotency_middleware, IdempotencyState, IDEMPOTENCY_MAX_LEN,
    };
    use serde_json::json;
    use tower::ServiceExt;

    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new_with_base_currency(
            pool.clone(),
            Arc::new(Tenant),
        )),
        Arc::new(Tenant),
    ));
    let app = router(service).layer(axum::middleware::from_fn_with_state(
        Arc::new(IdempotencyState::new(None)),
        idempotency_middleware,
    ));
    for (id, route) in [(10, "close"), (11, "bound-close")] {
        sqlx::query("INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash,status)
            VALUES (?,7,1,7,4,45,'open')").bind(id).execute(&pool).await?;
        let uri = format!("/pos/session/v1/sessions/{id}/{route}");
        let payload = if route == "bound-close" {
            json!({"mode":"verified_current","expected_staff_id":"7","locationless":false,
                "expected_location_id":"4","closing_float":42})
        } else {
            json!({"closing_float":42})
        };
        let send = |user: AuthUser, key: Option<&str>| {
            let mut req = axum::http::Request::post(&uri)
                .extension(user)
                .header("X-Business-Id", "1")
                .header("Content-Type", "application/json");
            if let Some(value) = key {
                req = req.header("Idempotency-Key", value);
            }
            app.clone().oneshot(
                req.body(axum::body::Body::from(payload.to_string()))
                    .unwrap(),
            )
        };
        let visible = drawer_user(&[4], Some(&[4]));
        let long = "x".repeat(IDEMPOTENCY_MAX_LEN + 1);
        assert_eq!(
            send(visible.clone(), Some(&long)).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        let key = format!("close-{id}");
        let first = send(visible.clone(), Some(&key)).await.unwrap();
        assert_eq!(first.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(first.into_body(), 4096).await.unwrap();
        let original: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            original["counts"][0],
            json!({"currency":"USD","expected":45,"counted":42,"difference":-3})
        );

        let blind = send(drawer_user(&[4], None), Some(&key)).await.unwrap();
        assert_eq!(blind.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(blind.into_body(), 4096).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            json!({"message":"Session closed successfully","replayed":true}),
            "{route}"
        );
        let revoked = send(drawer_user(&[5], Some(&[4])), Some(&key))
            .await
            .unwrap();
        assert_eq!(revoked.status(), StatusCode::FORBIDDEN);
        let restored = send(visible, None).await.unwrap();
        assert_eq!(restored.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(restored.into_body(), 4096)
            .await
            .unwrap();
        let replay: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(replay["replayed"], true);
        assert_eq!(replay["counts"], original["counts"]);
    }
    let events: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log
        WHERE business_id=1 AND action='session.close.counted'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(events, 2);
    Ok(())
}

mod close_bounds;
mod close_register;
mod open_scope;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_undone_entry_leaves_every_cash_figure_as_if_it_was_never_made() {
    // Intentionally leave the drop approved: its linked reversal alone must
    // exclude it, even if the original's review status was never updated.
    let pool = session_pool().await;
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','USD');
         INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,opening_cash) VALUES (10,7,1,7,4,10);
         INSERT INTO pos_cash_movements
            (id,business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,from_place_id,to_place,to_place_id,void_of_id,review_status)
            VALUES (1,1,4,10,7,'drop',30,'USD','drawer',10,'safe',4,NULL,'approved'),
                (2,1,4,10,7,'cash_in',5,'USD','outside',NULL,'drawer',10,NULL,'voided'),
                (3,1,4,10,7,'cash_out',7,'USD','drawer',10,'outside',NULL,NULL,'voided'),
                (4,1,4,10,7,'swap_out',4,'USD','drawer',10,'exchange',NULL,NULL,'voided'),
                (5,1,4,10,7,'swap_in',3,'EUR','exchange',NULL,'drawer',10,NULL,'voided'),
                (6,1,4,10,7,'cash_in',2,'USD','outside',NULL,'drawer',10,NULL,'pending'),
                (11,1,4,10,7,'void',30,'USD','safe',4,'drawer',10,1,'none'),
                (12,1,4,10,7,'void',5,'USD','drawer',10,'outside',NULL,2,'none'),
                (13,1,4,10,7,'void',7,'USD','outside',NULL,'drawer',10,3,'none'),
                (14,1,4,10,7,'void',4,'USD','exchange',NULL,'drawer',10,4,'none'),
                (15,1,4,10,7,'void',3,'EUR','drawer',10,'exchange',NULL,5,'none')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service =
        SessionsService::new(Arc::new(SqlxSessionRepository::new(pool)), Arc::new(Tenant));
    let cash = service
        .cash(1, &drawer_user(&[4], Some(&[4])), 10)
        .await
        .unwrap();
    assert_eq!(
        (
            cash.drops,
            cash.paid_ins,
            cash.paid_outs,
            cash.swaps_in,
            cash.swaps_out
        ),
        (0, 200, 0, 0, 0)
    );
    assert!(cash
        .other_currencies
        .iter()
        .all(|other| other.expected() == CurrencyAmount(0)));
    assert_eq!(cash.movement_totals.len(), 1);
    assert_eq!(cash.movement_totals[0].kind, "cash_in");
    assert_eq!(cash.movement_totals[0].amount, "2.000");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn refunds_count_the_cash_part_in_the_drawer_that_paid_it() {
    let pool = session_pool().await;
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','KWD');
         INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,opening_cash) VALUES
            (10,7,1,7,4,100),(11,7,1,7,4,100);
         INSERT INTO pos_orders(id,owner_id,business_id,session_id,order_number,total,payment_method,payment_status,cash_amount) VALUES
            (1,7,1,10,'mostly card',10,'card','refunded',4),
            (2,7,1,10,'mostly cash',10,'cash','refunded',6),
            (3,7,1,10,'unsaid cash',10,'cash','paid',10),
            (4,7,1,10,'unsaid card',10,'card','paid',4),
            (5,7,2,10,'another business',10,'cash','refunded',10);
         INSERT INTO pos_refunds(owner_id,business_id,order_id,session_id,amount,cash_amount) VALUES
            (7,1,1,NULL,6,2.75),(7,1,1,11,4,1.25),
            (7,1,2,10,10,0),
            (7,1,3,10,1.05,NULL),(7,1,4,10,1.05,NULL),
            (7,2,5,10,10,10)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service =
        SessionsService::new(Arc::new(SqlxSessionRepository::new(pool)), Arc::new(Tenant));
    let user = drawer_user(&[4], Some(&[4]));
    let sold = service.cash(1, &user, 10).await.unwrap();
    assert_eq!(
        (sold.currency.as_str(), sold.cash_sales, sold.cash_refunds),
        ("KWD", 2400, 380)
    );
    assert_eq!(sold.expected_cents(), 12020);
    let paid = service.cash(1, &user, 11).await.unwrap();
    assert_eq!((paid.cash_refunds, paid.expected_cents()), (125, 9875));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn movement_totals_keep_kinds_methods_and_currencies_separate() {
    use crate::application::SessionRepository;

    let pool = session_pool().await;
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','USD');
         INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,opening_cash)
            VALUES (10,7,1,7,4,10);
         INSERT INTO pos_cash_movements
            (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,from_place_id,to_place,to_place_id,supplier_id,payment_method)
         VALUES (1,4,10,7,'expense',1.10,'USD','drawer',10,'outside',NULL,NULL,'cash'),
                (1,4,10,7,'expense',0.20,'USD','drawer',10,'outside',NULL,NULL,'cash'),
                (1,4,10,7,'expense',2.125,'KWD','drawer',10,'outside',NULL,NULL,'cash'),
                (1,4,10,7,'expense',5,'USD','drawer',10,'outside',NULL,8,'cash'),
                (1,4,10,7,'cash_in',4,'USD','safe',4,'drawer',10,NULL,'cash'),
                (1,4,10,7,'customer_payment',7,'USD','outside',NULL,'outside',NULL,NULL,'card'),
                (1,4,10,7,'customer_payment',3,'USD','outside',NULL,'drawer',10,NULL,'cash'),
                (1,4,11,7,'drop',99,'USD','drawer',11,'safe',4,NULL,'cash'),
                (1,5,10,7,'expense',99,'USD','outside',NULL,'outside',NULL,NULL,'cash');",
    ).execute(&pool).await.unwrap();
    let repository = Arc::new(SqlxSessionRepository::new(pool.clone()));
    let service = SessionsService::new(repository.clone(), Arc::new(Tenant));
    let cash = service
        .cash(1, &drawer_user(&[4], Some(&[4])), 10)
        .await
        .unwrap();
    assert_eq!(cash.expected_cents(), 1070);
    let wire = serde_json::to_value(JsonSessionCash::from(session_cash_payload(cash))).unwrap();
    let totals = wire["movement_totals"].as_array().unwrap();
    assert_eq!(totals.len(), 6);
    for (code, kind, method, amount) in [
        ("USD", "expense", "cash", "1.300"),
        ("KWD", "expense", "cash", "2.125"),
        ("USD", "supplier_payment", "cash", "5.000"),
        ("USD", "top_up", "cash", "4.000"),
        ("USD", "customer_payment", "cash", "3.000"),
        ("USD", "customer_payment", "card", "7.000"),
    ] {
        assert!(totals.iter().any(|r| r["currency"] == code
            && r["kind"] == kind
            && r["payment_method"] == method
            && r["amount"] == amount));
    }

    let session = service.get(1, 10).await.unwrap();
    let blind = repository.count_cash(&session).await.unwrap();
    assert!(blind.movement_totals.is_empty());

    // Break only the optional projection on this connection's temporary table.
    sqlx::query("ALTER TABLE pos_cash_movements RENAME COLUMN supplier_id TO hidden_supplier_id")
        .execute(&pool)
        .await
        .unwrap();
    let fallback = service
        .cash(1, &drawer_user(&[4], Some(&[4])), 10)
        .await
        .unwrap();
    assert_eq!(fallback.expected_cents(), 1070);
    assert_eq!(fallback.other_currencies[0].expected(), CurrencyAmount(-2125));
    assert!(fallback.movement_totals.is_empty());
    let currencies = service
        .count_currencies(1, &drawer_user(&[4], None), 10)
        .await
        .unwrap();
    assert_eq!(currencies.base_currency, "USD");
    assert_eq!(currencies.other_currencies, vec!["KWD"]);
}
