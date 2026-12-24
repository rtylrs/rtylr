use super::*;
use axum::body::Body;
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess},
    backplane::Backplane,
    tenant::TenantResolver,
};
use sqlx::mysql::MySqlPoolOptions;

struct Tenant;
#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}
struct Names;
#[async_trait::async_trait]
impl onion_activity::infrastructure::ActorNameReader for Names {
    async fn business_user_name(&self, _: i64, _: i64) -> Result<String, String> {
        Ok(String::new())
    }
}

fn member(business_id: i64, is_owner: bool, is_admin: bool, permissions: &[String]) -> AuthUser {
    AuthUser {
        user_id: 9,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner,
            is_admin,
            apps: vec![EffectiveAppAccess {
                app_id: APP_FINANCE.into(),
                licensed: true,
                has_access: true,
                permissions: permissions.to_vec(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn patch(body: &str) -> Request {
    Request::builder()
        .method("PATCH")
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

/// The built-in Finance roles as migrated, so a grant missing from the
/// migrations fails here and not on a tester's screen.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn built_in_finance_manager_approves_and_rejects_only_in_its_business() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let grants = |role: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT p.permission_key FROM authorization_role_permissions p \
                 JOIN authorization_roles r ON r.id = p.role_id \
                 WHERE r.business_id = 0 AND r.is_system = TRUE AND r.role_key = ?",
            )
            .bind(role)
            .fetch_all(&pool)
            .await
            .unwrap()
        }
    };
    let owner = member(1, true, false, &[]);
    let admin = member(1, false, true, &[]);
    let manager = member(1, false, false, &grants("finance.manager").await);
    let viewer = member(1, false, false, &grants("finance.viewer").await);
    let nobody = member(1, false, false, &[]);
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_businesses LIKE businesses;
         ALTER TABLE test_businesses RENAME TO businesses;
         CREATE TEMPORARY TABLE test_expenses AS SELECT * FROM finance_expenses LIMIT 0;
         ALTER TABLE test_expenses RENAME TO finance_expenses;
         INSERT INTO businesses (id, owner_id, name, currency) VALUES (1,7,'Shop','USD'), (2,8,'Cafe','USD');
         INSERT INTO finance_expenses (id, business_id, owner_id, description, expense_date, amount, currency, status)
         VALUES (30,1,7,'Paper',CURRENT_DATE,10,'USD','pending'),
                (31,1,7,'Ink',CURRENT_DATE,10,'USD','pending'),
                (32,1,7,'Tape',CURRENT_DATE,10,'USD','pending'),
                (33,1,7,'Pens',CURRENT_DATE,10,'USD','pending'),
                (40,2,8,'Milk',CURRENT_DATE,10,'USD','pending');
         INSERT INTO finance_expenses (id, business_id, owner_id, description, expense_date, amount, currency, status, source_type, source_id, review_status)
         VALUES (34,1,7,'Taxi',CURRENT_DATE,5,'USD','pending','pos_register_entry',4,'pending')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = Arc::new(Expenses {
        names: Arc::new(Names),
        files: onion_cdn::file_links::FileLinks {
            base: String::new(),
            secret: String::new(),
        },
        store: crate::infrastructure::Store(pool.clone()),
        tenant: Arc::new(Tenant),
        backplane: Arc::new(Backplane::from_env().unwrap()),
    });
    let status = |user: AuthUser, id: i64, next: &'static str| {
        let service = service.clone();
        async move {
            match records::status(
                State(service),
                Extension(user),
                Path(id.to_string()),
                patch(&format!(r#"{{"status":"{next}"}}"#)),
            )
            .await
            {
                Ok(r) | Err(r) => r.status(),
            }
        }
    };
    let stored = |id: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT status FROM finance_expenses WHERE id = ?")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };

    for (who, user, id, next, code, after) in [
        ("owner", &owner, 30, "approved", 200, "approved"),
        ("admin", &admin, 31, "rejected", 200, "rejected"),
        ("viewer", &viewer, 33, "approved", 403, "pending"),
        ("no role", &nobody, 33, "rejected", 403, "pending"),
        ("other business", &manager, 40, "approved", 404, "pending"),
        ("manager", &manager, 32, "approved", 200, "approved"),
        ("manager", &manager, 33, "rejected", 200, "rejected"),
    ] {
        let response = status(user.clone(), id, next).await;
        assert_eq!(response.as_u16(), code, "{who} on {id}");
        assert_eq!(stored(id).await, after, "{who} on {id}");
    }

    // A till expense is confirmed or corrected in its review, which the same
    // permission opens. An unknown action passes the gate and fails validation.
    for (user, code) in [(manager, 400), (viewer, 403), (nobody, 403)] {
        let response = review::submit(
            State(service.clone()),
            Extension(user),
            Path("34".into()),
            patch(r#"{"action":"inspect","review_version":0}"#),
        )
        .await;
        let (Ok(r) | Err(r)) = response;
        assert_eq!(r.status().as_u16(), code);
    }
    assert_eq!(stored(34).await, "pending");
}
