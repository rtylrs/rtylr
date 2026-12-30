//! The names a till gives a payment, and the ones an order stores.
use super::cents::{key, Branch};
use super::refund_entry::{member, refunds};
use super::*;
use onion_pos_sessions::{application::SessionsService, infrastructure::SqlxSessionRepository};
use serde_json::{json, Value};

const UNSUPPORTED: &str = "Unsupported payment method";
/// The two routes a till creates an order through.
const ROUTES: [&str; 2] = ["/pos/orders/v1/orders", "/pos/orders/compat"];

/// Sends an order of one product at 20.00, naming how it will be paid.
async fn create(shop: &Branch, route: &str, method: &str) -> sqlx::Result<(StatusCode, Value)> {
    let product = shop.product("20.00", 0).await?;
    let body = if route == ROUTES[0] {
        json!({
            "session_id": shop.till.to_string(), "location_id": shop.location.to_string(),
            "type": "takeaway", "payment_method": method,
            "items": [{"menu_item_id": product.to_string(), "quantity": 1}]
        })
    } else {
        json!({
            "session_id": shop.till, "location_id": shop.location,
            "type": "takeaway", "payment_method": method,
            "items": [{"menu_item_id": product, "quantity": 1}]
        })
    };
    Ok(shop.send(route.into(), &key(), body).await)
}

async fn order(shop: &Branch, route: &str, method: &str) -> sqlx::Result<i64> {
    let (status, made) = create(shop, route, method).await?;
    assert_eq!(status, StatusCode::OK, "{route} {method}: {made}");
    let id = &made["order_id"];
    Ok(id
        .as_i64()
        .unwrap_or_else(|| id.as_str().unwrap().parse().unwrap()))
}

async fn method(shop: &Branch, order: i64) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT payment_method FROM pos_orders WHERE business_id=? AND id=?")
        .bind(shop.business)
        .bind(order)
        .fetch_one(&shop.pool)
        .await
}

/// The drawer's sales: all, cash, card, online, and how many orders.
async fn sales(shop: &Branch) -> sqlx::Result<([String; 4], i64)> {
    let row: (String, String, String, String, i64) = sqlx::query_as(
        "SELECT CAST(total_sales AS CHAR),CAST(total_cash_sales AS CHAR),CAST(total_card_sales AS CHAR),
         CAST(total_online_sales AS CHAR),CAST(total_orders AS SIGNED) FROM pos_sessions WHERE business_id=? AND id=?",
    )
    .bind(shop.business)
    .bind(shop.till)
    .fetch_one(&shop.pool)
    .await?;
    Ok(([row.0, row.1, row.2, row.3], row.4))
}

/// The cash the close expects in the drawer, in cents.
async fn expected(shop: &Branch) -> i128 {
    SessionsService::new(
        Arc::new(SqlxSessionRepository::new(shop.pool.clone())),
        Arc::new(Tenant),
    )
    .cash(shop.business, &member(shop.business, "owner"), shop.till)
    .await
    .unwrap()
    .expected_cents()
}

fn paid(cash: &str) -> [String; 5] {
    ["paid", "20.00", "20.00", "0.00", cash].map(String::from)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_sale_paid_with_qr_is_stored_as_online() -> sqlx::Result<()> {
    let shop = Branch::open("USD").await?;
    for (route, sent) in ROUTES.into_iter().zip(["qr", "QR"]) {
        let id = order(&shop, route, sent).await?;
        assert_eq!(method(&shop, id).await?, "online", "{route}");
        let body = json!({"payment_method": sent, "amount_paid": 20});
        let (status, answer) = shop.pay(id, &key(), &body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(method(&shop, id).await?, "online", "{route}");
        assert_eq!(shop.stored(id).await?, paid("0.00"));
    }
    let booked = ["40.00", "0.00", "0.00", "40.00"].map(String::from);
    assert_eq!(sales(&shop).await?, (booked, 2));
    assert_eq!(expected(&shop).await, 0);
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_sale_paid_another_way_is_stored_as_split_with_its_cash() -> sqlx::Result<()> {
    let shop = Branch::open("USD").await?;
    for (route, cash, stored) in [
        (ROUTES[0], None, "0.00"),
        (ROUTES[0], Some(0), "0.00"),
        (ROUTES[1], Some(5), "5.00"),
    ] {
        let id = order(&shop, route, "other").await?;
        assert_eq!(method(&shop, id).await?, "split", "{route}");
        let mut body = json!({"payment_method": "other", "amount_paid": 20});
        if let Some(cash) = cash {
            body["cash_amount"] = json!(cash);
        }
        let (status, answer) = shop.pay(id, &key(), &body).await;
        assert_eq!(status, StatusCode::OK, "{body}: {answer}");
        assert_eq!(method(&shop, id).await?, "split", "{body}");
        assert_eq!(shop.stored(id).await?, paid(stored), "{body}");
    }
    let booked = ["60.00", "5.00", "0.00", "0.00"].map(String::from);
    assert_eq!(sales(&shop).await?, (booked, 3));
    assert_eq!(expected(&shop).await, 500);
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_names_an_order_stores_are_kept() -> sqlx::Result<()> {
    let shop = Branch::open("USD").await?;
    for route in ROUTES {
        for (sent, stored) in [
            ("", "cash"),
            ("cash", "cash"),
            ("card", "card"),
            ("online", "online"),
            ("split", "split"),
            ("on_account", "on_account"),
        ] {
            let id = order(&shop, route, sent).await?;
            assert_eq!(method(&shop, id).await?, stored, "{route} {sent}");
        }
    }
    // Cash is cash in capitals too, so the drawer gets it.
    let id = order(&shop, ROUTES[0], "").await?;
    let body = json!({"payment_method": "CASH", "amount_paid": 20});
    assert_eq!(shop.pay(id, &key(), &body).await.0, StatusCode::OK);
    assert_eq!(shop.stored(id).await?, paid("20.00"));
    assert_eq!(expected(&shop).await, 2000);
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_unknown_payment_method_is_refused_and_writes_nothing() -> sqlx::Result<()> {
    let shop = Branch::open("USD").await?;
    for route in ROUTES {
        for sent in ["cheque", "gift_card", "1"] {
            let (status, answer) = create(&shop, route, sent).await?;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{route} {sent}: {answer}");
            assert_eq!(answer["message"], UNSUPPORTED, "{route} {sent}");
        }
    }
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pos_orders WHERE business_id=?")
        .bind(shop.business)
        .fetch_one(&shop.pool)
        .await?;
    assert_eq!(left, 0);

    let id = order(&shop, ROUTES[0], "").await?;
    let unpaid = ["unpaid", "20.00", "0.00", "0.00", "0.00"].map(String::from);
    let body = json!({"payment_method": "cheque", "amount_paid": 20});
    let (status, answer) = shop.pay(id, &key(), &body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert_eq!(answer["message"], UNSUPPORTED);
    assert_eq!(shop.stored(id).await?, unpaid);

    // Another business finds no order, and a member without the role may not pay.
    let path = format!("/pos/orders/payments/v1/orders/{id}/payment");
    let body = json!({"payment_method": "qr", "amount_paid": 20});
    let (status, _) = shop
        .send_as(shop.business + 1, path.clone(), &key(), body)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let status = post(
        super::refund_entry::refund_app(&shop.pool),
        member(shop.business, "member"),
        path,
        r#"{"payment_method":"qr","amount_paid":20}"#,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(shop.stored(id).await?, unpaid);
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_qr_payment_is_taken_once_and_goes_back_without_cash() -> sqlx::Result<()> {
    let shop = Branch::open("USD").await?;
    let id = order(&shop, ROUTES[0], "qr").await?;
    let sale = key();
    let body = json!({"payment_method": "qr", "amount_paid": 20});
    for _ in 0..2 {
        assert_eq!(shop.pay(id, &sale, &body).await.0, StatusCode::OK);
    }
    let (status, answer) = shop.pay(id, &key(), &body).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(answer["message"], "Order is already paid");
    let booked = ["20.00", "0.00", "0.00", "20.00"].map(String::from);
    assert_eq!(sales(&shop).await?, (booked, 1));

    let path = format!("/pos/orders/refunds/v1/orders/{id}/refund");
    let refund = |cash| json!({"amount": 20, "cash_amount": cash, "reason": "returned"});
    let (status, answer) = shop.send(path.clone(), &key(), refund(5)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(
        answer["message"],
        "The cash part is more than the cash left to refund on this order"
    );
    assert_eq!(refunds(&shop.pool, shop.business, id).await?.0, 0);
    let (status, answer) = shop.send(path, &key(), refund(0)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        refunds(&shop.pool, shop.business, id).await?,
        (1, "20.00".into())
    );
    assert_eq!(shop.stored(id).await?[0], "refunded");
    assert_eq!(expected(&shop).await, 0);
    shop.close().await
}
