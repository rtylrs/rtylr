use super::*;
use axum::body::Body;
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess},
    backplane::Backplane,
    tenant::TenantResolver,
};
use serde_json::{json, Value};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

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

async fn grants(pool: &MySqlPool, role: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT p.permission_key FROM authorization_role_permissions p \
         JOIN authorization_roles r ON r.id = p.role_id \
         WHERE r.business_id = 0 AND r.is_system = TRUE AND r.role_key = ?",
    )
    .bind(role)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn body(method: &str, value: Value) -> Request {
    Request::builder()
        .method(method)
        .header("content-type", "application/json")
        .body(Body::from(value.to_string()))
        .unwrap()
}

async fn read(r: Result<Response, Response>) -> (u16, Value) {
    let r = r.unwrap_or_else(|e| e);
    let status = r.status().as_u16();
    let bytes = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn expense(description: &str, supplier: Option<&str>, method: &str) -> Value {
    let mut v = json!({
        "amount": 12.5,
        "currency": "USD",
        "description": description,
        "vendor": "",
        "receipt_url": "",
        "payment_method": method,
        "is_tax_deductible": false,
        "tax_amount": 0,
        "notes": "",
        "expense_date": "2026-12-01",
    });
    if let Some(id) = supplier {
        v["supplier_id"] = json!(id);
    }
    v
}

/// Expenses name an Operations supplier of their own business only, the list
/// narrows to one supplier page by page, and Whish and OMT are payment methods.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn expenses_name_a_supplier_of_their_own_business() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let manager = grants(&pool, "finance.manager").await;
    let viewer = grants(&pool, "finance.viewer").await;
    assert!(manager.iter().any(|p| p == "finance:expenses:create"));
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_businesses LIKE businesses;
         ALTER TABLE test_businesses RENAME TO businesses;
         CREATE TEMPORARY TABLE test_expenses AS SELECT * FROM finance_expenses LIMIT 0;
         ALTER TABLE test_expenses RENAME TO finance_expenses;
         ALTER TABLE finance_expenses MODIFY id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY;
         CREATE TEMPORARY TABLE test_suppliers LIKE erp_suppliers;
         ALTER TABLE test_suppliers RENAME TO erp_suppliers;
         INSERT INTO businesses (id, owner_id, name, currency) VALUES (1,7,'Shop','USD'), (2,8,'Cafe','USD');
         INSERT INTO erp_suppliers (id, owner_id, business_id, name) VALUES
             (501,7,1,'Fresh Farms'), (502,8,2,'Milk Co'), (503,7,1,'Paper Ltd');
         INSERT INTO finance_expenses (business_id, owner_id, description, expense_date, amount, currency, status)
         VALUES (1,7,'No supplier','2026-11-30',3,'USD','pending')",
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
    let owner = member(1, true, false, &[]);
    let admin = member(1, false, true, &[]);
    let finance = member(1, false, false, &manager);
    let reader = member(1, false, false, &viewer);
    let nobody = member(1, false, false, &[]);
    let other = member(2, true, false, &[]);
    let create = |user: AuthUser, v: Value| {
        let service = service.clone();
        async move { read(create(State(service), Extension(user), body("POST", v)).await).await }
    };
    let list = |user: AuthUser, q: &str| {
        let service = service.clone();
        let q = (!q.is_empty()).then(|| q.to_owned());
        async move { read(list(State(service), Extension(user), RawQuery(q)).await).await }
    };
    let supplier_of = |id: &str| {
        let pool = pool.clone();
        let id: i64 = id.parse().unwrap();
        async move {
            sqlx::query_scalar::<_, Option<i64>>(
                "SELECT supplier_id FROM finance_expenses WHERE id = ?",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };

    let mut paid = Vec::new();
    for (who, user, method) in [
        ("owner", &owner, "cash"),
        ("admin", &admin, "whish"),
        ("finance manager", &finance, "omt"),
    ] {
        let (code, v) = create(user.clone(), expense(who, Some("501"), method)).await;
        assert_eq!(code, 200, "{who}: {v}");
        let id = v["expense_id"].as_str().unwrap().to_owned();
        assert_eq!(supplier_of(&id).await, Some(501), "{who}");
        paid.push(id);
    }
    for (who, user) in [("viewer", &reader), ("no role", &nobody)] {
        let (code, _) = create(user.clone(), expense(who, Some("501"), "cash")).await;
        assert_eq!(code, 403, "{who}");
    }
    let (code, v) = create(owner.clone(), expense("Foreign", Some("502"), "cash")).await;
    assert_eq!(code, 400, "{v}");
    assert_eq!(v["code"], "expense_supplier_not_found");
    let (code, _) = create(other.clone(), expense("Theirs", Some("501"), "cash")).await;
    assert_eq!(code, 400);
    let written: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM finance_expenses WHERE description IN ('Foreign','Theirs')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(written, 0, "a refused supplier writes nothing");
    let (code, v) = create(owner.clone(), expense("Wire", None, "venmo")).await;
    assert_eq!(code, 400, "{v}");

    let (code, v) = list(finance.clone(), "supplier_id=501&page_size=2").await;
    assert_eq!(code, 200, "{v}");
    let rows = v["expenses"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(v["has_more"], true);
    assert!(rows.iter().all(|e| e["supplier_id"] == "501"));
    assert!(rows.iter().all(|e| e["supplier_name"] == "Fresh Farms"));
    let (_, v) = list(finance.clone(), "supplier_id=501&page_size=2&page=2").await;
    let rows = v["expenses"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_ne!(v["has_more"], true, "{v}");
    let (code, v) = list(reader.clone(), "").await;
    assert_eq!(code, 200);
    let rows = v["expenses"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    let bare = rows
        .iter()
        .find(|e| e["description"] == "No supplier")
        .unwrap();
    assert!(bare.get("supplier_id").is_none_or(Value::is_null), "{bare}");
    assert!(
        bare.get("supplier_name").is_none_or(Value::is_null),
        "{bare}"
    );
    let methods: Vec<&str> = rows
        .iter()
        .filter_map(|e| e["payment_method"].as_str())
        .collect();
    assert!(
        methods.contains(&"whish") && methods.contains(&"omt"),
        "{methods:?}"
    );
    let (code, _) = list(nobody.clone(), "supplier_id=501").await;
    assert_eq!(code, 403);
    let (code, v) = list(other.clone(), "supplier_id=501").await;
    assert_eq!(code, 200);
    assert!(v["expenses"].as_array().is_none_or(Vec::is_empty), "{v}");
    let (_, v) = list(other.clone(), "").await;
    assert!(v["expenses"].as_array().is_none_or(Vec::is_empty), "{v}");

    let update = |user: AuthUser, id: String, v: Value| {
        let service = service.clone();
        async move {
            read(update(State(service), Extension(user), Path(id), body("PUT", v)).await).await
        }
    };
    let first = paid[0].clone();
    let (code, v) = update(
        finance.clone(),
        first.clone(),
        expense("Kept", None, "card"),
    )
    .await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(
        supplier_of(&first).await,
        Some(501),
        "omitted keeps the supplier"
    );
    let (code, _) = update(
        finance.clone(),
        first.clone(),
        expense("Moved", Some("503"), "card"),
    )
    .await;
    assert_eq!(code, 200);
    assert_eq!(supplier_of(&first).await, Some(503));
    let (code, v) = update(
        finance.clone(),
        first.clone(),
        expense("Away", Some("502"), "card"),
    )
    .await;
    assert_eq!(code, 400);
    assert_eq!(v["code"], "expense_supplier_not_found");
    assert_eq!(supplier_of(&first).await, Some(503));
    let (code, _) = update(
        other.clone(),
        first.clone(),
        expense("Steal", Some("502"), "card"),
    )
    .await;
    assert_eq!(code, 404);
    let (code, _) = update(
        finance.clone(),
        first.clone(),
        expense("Cleared", Some("0"), "card"),
    )
    .await;
    assert_eq!(code, 200);
    assert_eq!(supplier_of(&first).await, None);

    let (code, _) = update(
        finance.clone(),
        first.clone(),
        expense("Paper", Some("503"), "card"),
    )
    .await;
    assert_eq!(code, 200);
    sqlx::query("DELETE FROM erp_suppliers WHERE id = 503")
        .execute(&pool)
        .await
        .unwrap();
    let (_, v) = list(owner.clone(), "supplier_id=503").await;
    let rows = v["expenses"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{v}");
    assert_eq!(rows[0]["supplier_id"], "503");
    assert!(rows[0].get("supplier_name").is_none_or(Value::is_null));
}
