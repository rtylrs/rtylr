use super::*;
use crate::infrastructure::SqlxVariantRepository;
use axum::body::{to_bytes, Body};
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess},
    tenant::TenantResolver,
};
use serde_json::{json, Value};
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};

const A: i64 = 9103;
const TEA: i64 = 910321;
const MILK: i64 = 910322;
const B_TEA: i64 = 910421;
const LARGE: i64 = 910331;
const B_LARGE: i64 = 910431;
/// The tests reset the same two businesses.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Tenant;
#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Owner,
    Admin,
    Editor,
    Viewer,
}

fn user(business_id: i64, role: Role) -> AuthUser {
    let permissions = match role {
        Role::Editor => vec!["erp:products:edit".to_string()],
        _ => vec!["erp:products:view".to_string()],
    };
    AuthUser {
        user_id: 1,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner: role == Role::Owner,
            is_admin: role == Role::Admin,
            apps: vec![EffectiveAppAccess {
                app_id: APP_ERP.into(),
                licensed: true,
                has_access: true,
                permissions,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

struct Shop {
    pool: MySqlPool,
    service: Arc<VariantService>,
}

impl Shop {
    async fn open() -> Self {
        let pool = MySqlPoolOptions::new()
            .max_connections(2)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let service = Arc::new(VariantService::new(
            Arc::new(SqlxVariantRepository::new(pool.clone())),
            Arc::new(Tenant),
        ));
        let shop = Self { pool, service };
        shop.clean().await;
        sqlx::raw_sql(
            "INSERT INTO erp_products(id,owner_id,business_id,name) VALUES
                (910321,9103,9103,'Tea'),(910322,9103,9103,'Milk'),(910421,9104,9104,'Tea');
             INSERT INTO erp_product_variants
                (id,owner_id,business_id,product_id,name,sku,barcode,cost_price,sale_price,
                 stock_quantity,attributes,is_active) VALUES
                (910331,9103,9103,910321,'Large','T-L','111',1.10,4.25,7.125,'{\"Size\": \"L\"}',TRUE),
                (910431,9104,9104,910421,'Large','B-L','222',1.00,9.00,3,'{}',TRUE);",
        )
        .execute(&shop.pool)
        .await
        .unwrap();
        shop
    }

    async fn clean(&self) {
        sqlx::raw_sql(
            "DELETE FROM erp_product_variants WHERE business_id IN (9103,9104);
             DELETE FROM erp_products WHERE business_id IN (9103,9104);",
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn edit(&self, user: AuthUser, id: i64, body: Value) -> (StatusCode, String) {
        let response = update_variant(
            State(self.service.clone()),
            Extension(user),
            Path(id.to_string()),
            Request::new(Body::from(json!({ "body": body }).to_string())),
        )
        .await;
        let status = response.status();
        let text = to_bytes(response.into_body(), 4096).await.unwrap();
        (status, String::from_utf8(text.to_vec()).unwrap())
    }

    /// Money and stock are read as text, so a rounding error would show.
    async fn row(&self, id: i64) -> Value {
        let row: (
            i64,
            String,
            Option<String>,
            Option<String>,
            String,
            String,
            String,
        ) = sqlx::query_as(
            "SELECT CAST(product_id AS SIGNED), name, sku, barcode, CAST(cost_price AS CHAR),
                    CAST(sale_price AS CHAR), CAST(stock_quantity AS CHAR)
                 FROM erp_product_variants WHERE id=?",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let (attributes, active): (Option<String>, bool) = sqlx::query_as(
            "SELECT CAST(attributes AS CHAR), is_active FROM erp_product_variants WHERE id=?",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        json!({
            "product": row.0, "name": row.1, "sku": row.2, "barcode": row.3, "cost": row.4,
            "price": row.5, "stock": row.6, "attributes": attributes, "active": active
        })
    }
}

fn large() -> Value {
    json!({
        "product": TEA, "name": "Large", "sku": "T-L", "barcode": "111", "cost": "1.10",
        "price": "4.25", "stock": "7.125", "attributes": "{\"Size\": \"L\"}", "active": true
    })
}

/// Each edit writes its own field and nothing else, so an old copy of the
/// stock cannot undo a newer count.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_edit_writes_only_the_fields_it_carries() {
    let _serial = SERIAL.lock().await;
    let shop = Shop::open().await;
    let mut expected = large();
    for (sent, column, value) in [
        (json!({}), "price", json!("4.25")),
        (json!({"sale_price": 5.1}), "price", json!("5.10")),
        (json!({"stock_quantity": 2.375}), "stock", json!("2.375")),
        (json!({"stock_quantity": 0}), "stock", json!("0.000")),
        (json!({"sale_price": 0}), "price", json!("0.00")),
        (
            json!({"cost_price": 99999999.99}),
            "cost",
            json!("99999999.99"),
        ),
        (json!({"is_active": false}), "active", json!(false)),
        (json!({"name": " Grande "}), "name", json!("Grande")),
        (json!({"sku": ""}), "sku", Value::Null),
        (json!({"barcode": "333"}), "barcode", json!("333")),
        (
            json!({"attributes": "{\"Size\": \"XL\"}"}),
            "attributes",
            json!("{\"Size\": \"XL\"}"),
        ),
        (
            json!({"product_id": MILK.to_string()}),
            "product",
            json!(MILK),
        ),
    ] {
        let (status, text) = shop.edit(user(A, Role::Editor), LARGE, sent.clone()).await;
        assert_eq!(status, StatusCode::OK, "{sent}: {text}");
        expected[column] = value;
        assert_eq!(shop.row(LARGE).await, expected, "{sent}");
    }
    shop.clean().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn null_negative_and_an_empty_name_are_refused() {
    let _serial = SERIAL.lock().await;
    let shop = Shop::open().await;
    let numbers = ["cost_price", "sale_price", "stock_quantity"];
    let fields = [
        "product_id",
        "name",
        "sku",
        "barcode",
        "attributes",
        "is_active",
    ];
    for field in numbers.iter().chain(&fields) {
        let (status, _) = shop
            .edit(user(A, Role::Editor), LARGE, json!({ *field: null }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}");
    }
    for field in numbers {
        let (status, text) = shop
            .edit(user(A, Role::Editor), LARGE, json!({ field: -1 }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}");
        assert!(
            text.contains(&format!("{field} must be greater than or equal to 0")),
            "{text}"
        );
    }
    for name in ["", "  "] {
        let (status, _) = shop
            .edit(user(A, Role::Editor), LARGE, json!({ "name": name }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?}");
    }
    assert_eq!(shop.row(LARGE).await, large());
    shop.clean().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn only_product_editors_of_the_business_change_a_variant() {
    let _serial = SERIAL.lock().await;
    let shop = Shop::open().await;
    for (role, allowed) in [
        (Role::Owner, StatusCode::OK),
        (Role::Admin, StatusCode::OK),
        (Role::Editor, StatusCode::OK),
        (Role::Viewer, StatusCode::FORBIDDEN),
    ] {
        let (status, _) = shop
            .edit(user(A, role), LARGE, json!({"sale_price": 4.25}))
            .await;
        assert_eq!(status, allowed);
    }
    // Another business's variant, or its product, stays out of reach.
    let theirs = shop.row(B_LARGE).await;
    for body in [json!({}), json!({"stock_quantity": 1})] {
        let (status, _) = shop.edit(user(A, Role::Owner), B_LARGE, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = shop
        .edit(
            user(A, Role::Owner),
            LARGE,
            json!({"product_id": B_TEA.to_string()}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(shop.row(B_LARGE).await, theirs);
    assert_eq!(shop.row(LARGE).await, large());
    shop.clean().await;
}
