use super::*;
use axum::body::{to_bytes, Body};
use tower::ServiceExt;

struct NoTickets;
#[async_trait::async_trait]
impl OrderObserver for NoTickets {
    async fn changed(&self, _: i64, _: i64) {
        panic!("unexpected order change")
    }
    async fn menu_ticket(&self, _: i64, _: i64, _: &str) -> Option<String> {
        panic!("unexpected ticket")
    }
}

async fn offline_orders() -> Orders {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .connect_lazy("mysql://localhost:1/unused")
        .unwrap();
    pool.close().await;
    Orders {
        repository: Arc::new(crate::infrastructure::SqlOrders(pool)),
        backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
    }
}

struct NoAccess;
#[async_trait::async_trait]
impl TenantResolver for NoAccess {
    async fn resolve_business_id(&self, _: i64, _: i64) -> Result<i64, String> {
        panic!("unauthorized tenant lookup")
    }
}
#[async_trait::async_trait]
impl crate::application::resume::EmployeeAccess for NoAccess {
    async fn load_employee(&self, _: i64, _: i64) -> Option<AuthUser> {
        panic!("unauthorized employee lookup")
    }
}
#[tokio::test]
async fn adjustments_validate_before_permission_checks_and_refuse_unscoped_users() {
    let gate = crate::application::resume::Gate::new("test", Arc::new(NoAccess));
    let app = router(
        offline_orders().await,
        Arc::new(NoAccess),
        Arc::new(NoTickets),
        Arc::new(gate),
    )
    .layer(Extension(AuthUser::default()));
    for (path, body, violations) in [
        ("/pos/orders/payments/v1/orders/0/payment",r#"{"cash_amount":-1,"cash_tendered":[{"currency":"ABCDEFGHIJK","amount":0}]}"#,vec![
            "order_id must be greater than 0","payment_method is required","amount_paid is required",
            "cash_amount must be greater than or equal to 0","cash_tendered: currency must be between 0 and 10 characters; amount must be greater than 0"
        ]),
        ("/pos/orders/payments/v1/orders/1/payment",r#"{"payment_method":"cash","amount_paid":20}"#,vec![]),
        ("/pos/orders/payments/v1/orders/1/payment",r#"{"payment_method":"cash","amount_paid":0}"#,vec![]),
        ("/pos/orders/payments/v1/orders/1/payment",r#"{"payment_method":"cash","amount_paid":-0.01}"#,vec!["amount_paid must be greater than or equal to 0"]),
        ("/pos/orders/payments/v1/orders/1/payment",r#"{"payment_method":"on_account","amount_paid":0}"#,vec!["amount_paid must be greater than 0"]),
        (
            "/pos/orders/discounts/v1/orders/0/discount",
            r#"{"discount_value":-1}"#,
            vec![
                "order_id must be greater than 0",
                "discount_type is required",
                "discount_value must be greater than or equal to 0",
                "reason is required",
            ],
        ),
        (
            "/pos/orders/splits/v1/orders/0/split",
            "{}",
            vec![
                "order_id must be greater than 0",
                "splits must have at least 1 items",
            ],
        ),
        (
            "/pos/orders/discounts/v1/orders/4/discount",
            r#"{"discount_type":"fixed","discount_value":1,"reason":"sale"}"#,
            vec![],
        ),
        (
            "/pos/orders/splits/v1/orders/4/split",
            r#"{"splits":[{"item_ids":["1"]},{"item_ids":["2"]}]}"#,
            vec![],
        ),
    ] {
        let response = app
            .clone()
            .oneshot(Request::post(path).body(Body::from(body)).unwrap())
            .await
            .unwrap();
        if violations.is_empty() {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            continue;
        }
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["violations"], serde_json::json!(violations));
    }
}

#[tokio::test]
async fn public_checkout_rejects_invalid_items_before_catalog_access() {
    let router = public_router(offline_orders().await, Arc::new(NoTickets));
    let response = router
        .oneshot(
            Request::post("/pos/orders/v1/orders/public")
                .body(Body::from(
                    r#"{"items":[{},{"menu_item_id":"3","quantity":-1}]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(response.headers()["content-type"], "application/json");
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        json["violations"],
        serde_json::json!([
            "owner_id must be greater than 0",
            "items: menu_item_id must be greater than 0; quantity must be greater than 0",
            "items: quantity must be greater than 0"
        ])
    );
}

mod cancel;
mod cash_settlement;
mod driver;
