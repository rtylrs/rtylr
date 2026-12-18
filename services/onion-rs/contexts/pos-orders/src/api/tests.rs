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

#[tokio::test]
async fn public_checkout_rejects_invalid_items_before_catalog_access() {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .connect_lazy("mysql://localhost:1/unused")
        .unwrap();
    pool.close().await;
    let router = public_router(
        Orders {
            repository: Arc::new(crate::infrastructure::SqlOrders(pool)),
            backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
        },
        Arc::new(NoTickets),
    );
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
