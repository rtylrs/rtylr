use super::*;
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess},
    backplane::Backplane,
    tenant::TenantResolver,
};
use serde_json::{json, Value};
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

/// Whoever enters an expense or a bill picks from the active suppliers of the
/// own business, by name and page by page, and is told nothing else about them.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn suppliers_are_offered_by_name_within_the_business() {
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
    let manager = grants("finance.manager").await;
    let viewer = grants("finance.viewer").await;
    assert!(viewer.iter().any(|p| p == VIEW));
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_suppliers LIKE erp_suppliers;
         ALTER TABLE test_suppliers RENAME TO erp_suppliers;
         INSERT INTO erp_suppliers (id, owner_id, business_id, name, email, phone, notes, is_active) VALUES
             (501,7,1,'Paper Ltd','p@example.com','70','terms',TRUE), (502,8,2,'Milk Co','m@example.com','71','x',TRUE),
             (503,7,1,'Fresh Farms','f@example.com','72','y',TRUE), (504,7,1,'Closed Shop','c@example.com','73','z',FALSE),
             (505,7,1,'Fresh Farms','g@example.com','74','w',TRUE)",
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
    let read = |user: AuthUser, q: &'static str| {
        let service = service.clone();
        async move {
            let r = list(State(service), Extension(user), RawQuery(Some(q.into())))
                .await
                .unwrap_or_else(|e| e);
            let status = r.status().as_u16();
            let bytes = axum::body::to_bytes(r.into_body(), usize::MAX)
                .await
                .unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (status, body)
        }
    };
    let shop = json!([
        {"id": "503", "name": "Fresh Farms"},
        {"id": "505", "name": "Fresh Farms"},
        {"id": "501", "name": "Paper Ltd"},
    ]);
    for (who, user) in [
        ("owner", member(1, true, false, &[])),
        ("admin", member(1, false, true, &[])),
        ("finance manager", member(1, false, false, &manager)),
        ("expenses only", member(1, false, false, &[CREATE.into()])),
        (
            "bills only",
            member(1, false, false, &[MANAGE_BILLS.into()]),
        ),
    ] {
        let (code, v) = read(user, "").await;
        assert_eq!(code, 200, "{who}: {v}");
        assert_eq!(v["suppliers"], shop, "{who}");
        assert_ne!(v["has_more"], true, "{who}");
    }
    for (who, user) in [
        ("finance viewer", member(1, false, false, &viewer)),
        ("no role", member(1, false, false, &[])),
        ("no business access", AuthUser::default()),
    ] {
        let (code, v) = read(user, "").await;
        assert_eq!(code, 403, "{who}");
        assert!(v.get("suppliers").is_none(), "{who}: {v}");
    }
    let (_, v) = read(member(2, true, false, &[]), "").await;
    assert_eq!(v["suppliers"], json!([{"id": "502", "name": "Milk Co"}]));

    let entry = member(1, false, false, &[CREATE.into()]);
    let (_, v) = read(entry.clone(), "page_size=2").await;
    assert_eq!(v["suppliers"], json!([shop[0], shop[1]]));
    assert_eq!(v["has_more"], true);
    let (_, v) = read(entry.clone(), "page_size=2&page=2").await;
    assert_eq!(v["suppliers"], json!([shop[2]]));
    assert_ne!(v["has_more"], true);
    let (_, v) = read(entry, "page_size=3").await;
    assert_ne!(v["has_more"], true, "a full last page has no next one: {v}");
}
