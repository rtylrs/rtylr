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
        service.cash(2, 7, 10).await,
        Err(SessionError::SessionNotFound)
    ));
    assert!(matches!(
        service.cash(1, 8, 10).await,
        Err(SessionError::SessionNotFound)
    ));
    let cash = service.cash(1, 7, 10).await.unwrap();
    assert_eq!(cash.currency, "EUR");
    assert_eq!(cash.expected_cents(), 1234);
    assert!(matches!(
        service
            .close(CloseSessionInput {
                business_id: 2,
                ..input.clone()
            })
            .await,
        Err(SessionError::SessionNotFound)
    ));
    let closed = service.close(input.clone()).await.unwrap();
    let saved = service.get(1, 10).await.unwrap();
    assert!(saved.closed_at.is_some());
    let retry = service
        .close(CloseSessionInput {
            closing_float: 99.0,
            ..input
        })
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

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn failed_currency_history_rolls_back_the_entire_close() {
    use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    ));
    sqlx::raw_sql(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','EUR');
         INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash,status)
           VALUES (10,7,1,7,4,12.34,'open'), (11,7,1,7,4,9,'closed');
         INSERT INTO pos_cash_movements
           (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id)
           VALUES (1,4,10,7,'cash_in',1.235,'KWD','outside','drawer',10);
         INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected,counted,difference)
           VALUES (1,11,'EUR',9,8,-1),(1,11,'KWD',1.235,NULL,NULL);
         INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,action,entity_type,history_key)
           VALUES (2,5,10,8,'session.close.counted','session','session.close.counted:10:EUR'),
                  (1,4,11,7,'session.close.counted','session','session.close.counted:11:EUR');
         ALTER TABLE pos_audit_log ADD CONSTRAINT reject_kwd CHECK (history_key <> 'session.close.counted:10:KWD');"
    ).execute(&pool).await.unwrap();

    let member = (false, false, true);
    let viewer = (false, false, false);
    let owner = (true, false, false);
    let admin = (false, true, false);
    let close = |id: i64, business_id, user_id, (owner, admin, granted): (bool, bool, bool)| {
        let permission = if granted {
            "pos:orders:create"
        } else {
            "pos:orders:view"
        };
        let auth = AuthUser {
            user_id,
            business_id,
            effective_access: Some(EffectiveAccess {
                is_owner: owner,
                is_admin: admin,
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
            Extension(auth),
            Path(id.to_string()),
            Request::new(axum::body::Body::from(r#"{"closing_float":12.34}"#)),
        )
    };
    let state = || async {
        sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT (SELECT COUNT(*) FROM pos_sessions WHERE business_id=1 AND id=10 AND status='closed'),
                    (SELECT COUNT(*) FROM pos_session_close_counts WHERE business_id=1 AND session_id=10),
                    (SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=10)"
        ).fetch_one(&pool).await.unwrap()
    };
    assert_eq!(
        close(10, 1, 7, member).await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(state().await, (0, 0, 0));
    assert!(service.get(1, 10).await.unwrap().closed_at.is_none());
    sqlx::query("ALTER TABLE pos_audit_log DROP CHECK reject_kwd")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(close(10, 1, 7, member).await.status(), StatusCode::OK);
    assert_eq!(state().await, (1, 2, 2));
    assert_eq!(close(10, 1, 7, owner).await.status(), StatusCode::OK);
    assert_eq!(state().await, (1, 2, 2));

    let repaired = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT CAST(JSON_UNQUOTE(JSON_EXTRACT(after_state,'$.expected')) AS CHAR) FROM pos_audit_log
             WHERE business_id=1 AND session_id=11 AND history_key='session.close.counted:11:KWD'",
        )
        .fetch_optional(&pool)
        .await
        .unwrap()
    };
    assert_eq!(
        close(11, 1, 7, viewer).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(close(11, 2, 7, owner).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(close(11, 1, 8, admin).await.status(), StatusCode::NOT_FOUND);
    assert!(repaired().await.is_none());
    assert_eq!(close(11, 1, 7, admin).await.status(), StatusCode::OK);
    assert_eq!(repaired().await.as_deref(), Some("1.235"));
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
async fn locationless_close_replays_business_currency_counts_without_branch_history() {
    struct BaseCurrency;

    #[async_trait::async_trait]
    impl crate::application::SessionBaseCurrencyReader for BaseCurrency {
        async fn base_currency(&self, _: i64) -> Result<String, String> {
            Ok("USD".into())
        }
    }

    let pool = session_pool().await;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new_with_base_currency(
            pool.clone(),
            Arc::new(BaseCurrency),
        )),
        Arc::new(Tenant),
    );
    sqlx::query(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash,status)
         VALUES (10,7,1,7,NULL,12.34,'open')",
    )
    .execute(&pool)
    .await
    .unwrap();

    for closing_float in [12.0, 99.0] {
        let counts = service
            .close(CloseSessionInput {
                id: 10,
                owner_id: 7,
                business_id: 1,
                staff_id: 7,
                closing_float,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(counts.len(), 1);
        assert_eq!(counts[0].currency, "USD");
        assert_eq!(counts[0].expected, CurrencyAmount(12340));
        assert_eq!(counts[0].counted, Some(CurrencyAmount(12000)));
        assert_eq!(counts[0].difference, Some(CurrencyAmount(-340)));
    }
    assert!(service.get(1, 10).await.unwrap().is_closed());
    let history: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=10",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(history, 0);
}
