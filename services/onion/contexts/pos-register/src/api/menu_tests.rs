use super::menu::{edit, write_failed};
use super::*;
use crate::infrastructure::MenuWriteError;
use axum::body::{to_bytes, Body};
use serde_json::{json, Value};
use voxie_contracts::contracts::pos::menu_item::v1::types::UpdateMenuItemBody;

async fn read(body: &Value) -> Result<UpdateMenuItemBody, (StatusCode, String)> {
    let request = Request::new(Body::from(body.to_string()));
    match edit("17", request).await {
        Ok((id, body)) => {
            assert_eq!(id, 17);
            Ok(body.expect("a body was sent"))
        }
        Err(refused) => {
            let status = refused.status();
            let text = to_bytes(refused.into_body(), 4096).await.unwrap();
            Err((status, String::from_utf8(text.to_vec()).unwrap()))
        }
    }
}

#[tokio::test]
async fn a_field_left_out_is_not_read_as_zero_or_off() {
    let body = read(&json!({})).await.unwrap();
    assert_eq!(body.name, None);
    assert_eq!(body.sale_price, None);
    assert_eq!(body.stock, None);
    assert_eq!(body.is_active, None);
}

#[tokio::test]
async fn zero_and_off_are_values() {
    for on in [true, false] {
        let body = read(&json!({"sale_price": 0, "stock": 0, "is_active": on}))
            .await
            .unwrap();
        assert_eq!(body.sale_price, Some(0.0));
        assert_eq!(body.stock, Some(0.0));
        assert_eq!(body.is_active, Some(on));
    }
    // What today's screens send still reads the same, a text category id included.
    let body = read(&json!({
        "name": "Latte", "sale_price": 4.25, "stock": 7.5, "is_active": true, "category_id": "12"
    }))
    .await
    .unwrap();
    assert_eq!(body.name.as_deref(), Some("Latte"));
    assert_eq!((body.sale_price, body.stock), (Some(4.25), Some(7.5)));
    assert_eq!(body.category_id, Some(12));
}

#[tokio::test]
async fn null_and_negative_are_refused() {
    for field in ["name", "sale_price", "stock", "is_active"] {
        let (status, _) = read(&json!({ field: null })).await.unwrap_err();
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}");
    }
    for field in ["sale_price", "stock"] {
        let (status, text) = read(&json!({ field: -1 })).await.unwrap_err();
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}");
        assert!(
            text.contains(&format!("{field} must be greater than or equal to 0")),
            "{text}"
        );
    }
}

#[test]
fn an_item_that_is_not_there_is_not_found() {
    let status = |error| write_failed(MenuWriteError::Storage(error), "failed").status();
    assert_eq!(status(sqlx::Error::RowNotFound), StatusCode::NOT_FOUND);
    assert_eq!(
        status(sqlx::Error::PoolTimedOut),
        StatusCode::INTERNAL_SERVER_ERROR
    );
}
