use super::*;
use onion_platform::auth::PosLocationScope;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope, APP_POS};
use sqlx::mysql::MySqlPoolOptions;

fn member(locations: &[&str]) -> AuthUser {
    let mut app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        ..Default::default()
    };
    for (permission, ids) in [
        ("pos:cash:view", locations),
        ("pos:orders:view", &["9"][..]),
    ] {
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
    AuthUser {
        business_id: 1,
        effective_access: Some(EffectiveAccess {
            apps: vec![app],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn movement_reads_scope_before_limiting_the_session() -> sqlx::Result<()> {
    let pool = MySqlPoolOptions::new().max_connections(1)
        .after_connect(|conn, _| Box::pin(async move {
            sqlx::Executor::execute(&mut *conn,"
                CREATE TEMPORARY TABLE fixture LIKE pos_cash_movements;
                ALTER TABLE fixture MODIFY branch_id BIGINT NULL, RENAME TO pos_cash_movements;
                INSERT INTO pos_cash_movements (business_id,branch_id,session_id,employee_id,type,amount,created_at) VALUES
                    (1,4,10,7,'drop',1,'2024-01-01'), (2,4,10,7,'drop',2,'2024-01-01'),
                    (1,9,11,7,'drop',3,'2024-01-01'), (1,NULL,11,7,'drop',4,'2024-01-01');
                INSERT INTO pos_cash_movements (business_id,branch_id,session_id,employee_id,type,amount,created_at)
                WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<201)
                SELECT 1,9,10,7,'drop',5,'2024-02-01' FROM seq;
            ").await?;
            Ok(())
        }))
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let list = |user: AuthUser, session| {
        let pool = &pool;
        async move {
            let scope = application::movement_scope(&user).unwrap();
            infrastructure::list(pool, user.business_id, session, scope)
                .await
                .unwrap()
        }
    };
    let rows = list(member(&["4", "6"]), 10).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].branch_id, 4);
    assert_eq!(rows[0].business_id, 1);
    let mut other = member(&["4"]);
    other.business_id = 2;
    let rows = list(other, 10).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].business_id, 2);

    assert!(list(member(&["4"]), 11).await.is_empty());
    assert!(list(member(&["6"]), 10).await.is_empty());
    assert!(list(member(&[]), 12).await.is_empty());
    assert_eq!(list(member(&["9"]), 10).await.len(), 200);
    for (owner, admin) in [(true, false), (false, true), (false, false)] {
        let mut user = member(&[]);
        let access = user.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        if owner || admin {
            access.apps[0].permissions.clear();
            access.apps[0].permission_scopes.clear();
        }
        let rows = list(user, 11).await;
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().any(|m| m.branch_id == 0));
    }
    Ok(())
}

#[test]
fn unrelated_or_revoked_grants_do_not_allow_movement_reads() {
    let mut user = member(&["4"]);
    let app = &mut user.effective_access.as_mut().unwrap().apps[0];
    app.permissions
        .retain(|permission| permission != "pos:cash:view");
    assert!(application::movement_scope(&user).is_none());

    let mut user = member(&["4"]);
    let app = &mut user.effective_access.as_mut().unwrap().apps[0];
    app.permission_scopes.get_mut("pos:cash:view").unwrap()[0].scope_type = "department".into();
    assert!(application::movement_scope(&user).is_none());

    let mut user = member(&["0", "-1", "04"]);
    assert!(application::movement_scope(&user).is_none());
    user.effective_access.as_mut().unwrap().apps[0]
        .permission_scopes
        .remove("pos:cash:view");
    assert!(application::movement_scope(&user).is_none());
}

#[tokio::test]
async fn movement_read_preserves_pool_failure() {
    let pool = MySqlPoolOptions::new().connect_lazy_with(Default::default());
    pool.close().await;
    let error = infrastructure::list(&pool, 1, 10, PosLocationScope::BusinessWide)
        .await
        .unwrap_err();
    assert!(matches!(error, sqlx::Error::PoolClosed));
    assert!(api::movement_error_detail(&error).contains("closed pool"));
}

#[test]
fn movement_decode_log_identifies_column_without_private_value() {
    let error = sqlx::Error::ColumnDecode {
        index: "attachment_url".into(),
        source: "private-receipt-value".into(),
    };
    let detail = api::movement_error_detail(&error);
    assert!(detail.contains("attachment_url"));
    assert!(!detail.contains("private-receipt-value"));
}
