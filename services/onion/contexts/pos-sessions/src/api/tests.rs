use super::*;
use crate::infrastructure::SqlxSessionRepository;
use onion_platform::auth::PosLocationScope;
use onion_platform::tenant::TenantResolver;
use sqlx::mysql::MySqlPoolOptions;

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
    for counts in [closed, retry] {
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
impl crate::application::SessionBaseCurrencyReader for Tenant {
    async fn base_currency(&self, _: i64) -> Result<String, String> {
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
    let read = |user, id: i64| {
        get_session_cash(
            State(service.clone()),
            Extension(user),
            Path(id.to_string()),
        )
    };
    let close = |user, id: i64| {
        close_session(
            State(service.clone()),
            Extension(user),
            Path(id.to_string()),
            Request::new(axum::body::Body::from(r#"{"closing_float":5}"#)),
        )
    };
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
    assert_eq!(
        close(drawer_user(&[4], None), 10).await.status(),
        Status::OK
    );
    assert_eq!(close(reassigned, 10).await.status(), Status::FORBIDDEN);
    assert_eq!(close(allowed, 10).await.status(), Status::OK);
    assert_eq!(state().await, (1, 1, 1));
    assert_eq!(
        read(drawer_user(&[], Some(&[4])), 11).await.status(),
        Status::FORBIDDEN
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
        assert_eq!(close(user, id).await.status(), Status::OK);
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
        repository.close(&input, original.location_id).await,
        Err(SessionError::SessionNotFound)
    ));
    let service = SessionsService::new(Arc::new(repository.clone()), Arc::new(Tenant));
    service.close(&drawer_user(&[], None), input).await.unwrap();
    assert!(repository.close_counts(&original).await.unwrap().is_empty());
    let current = repository.get(1, 10).await.unwrap();
    assert_eq!(repository.close_counts(&current).await.unwrap().len(), 1);
}
