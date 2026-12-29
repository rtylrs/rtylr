use super::{waste_tests::*, *};
use onion_pos_orders::application::resume::{EmployeeAccess, Gate};
use serde_json::json;

struct Manager;

#[async_trait::async_trait]
impl EmployeeAccess for Manager {
    async fn load_employee(&self, business: i64, user: i64) -> Option<AuthUser> {
        let mut manager = owner(business, true);
        manager.user_id = user;
        Some(manager)
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_writes_use_the_verified_actor_on_both_ledger_fields() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    let pool = fixtures().await?;
    let cashier_service = service(&pool, SECRET);
    let mut manager = service(&pool, SECRET);
    Arc::get_mut(&mut manager).unwrap().gate = Arc::new(Gate::new(SECRET, Arc::new(Manager)));
    let token = manager.gate.issue(A, TILL, CASHIER, 97371, DEVICE).unwrap().0;
    let send = |s: Arc<Register>, action: &str, pin: Option<&str>, user: AuthUser| {
        let mut body = json!({
            "product_id": FLOUR.to_string(), "quantity": 2, "note": "actor test",
            "employee_id": "777"
        });
        if action == "transfer" {
            body["from_branch_id"] = json!(TILL.to_string());
            body["to_branch_id"] = json!(OTHER_TILL.to_string());
        } else {
            body["branch_id"] = json!(TILL.to_string());
        }
        let mut request = Request::builder().method("POST");
        if let Some(pin) = pin {
            request = request.header("X-POS-Operator-Token", pin);
        }
        let req = request.body(axum::body::Body::from(body.to_string())).unwrap();
        let action = action.to_owned();
        async move {
            match action.as_str() {
                "receive" => stock::receive(State(s), Extension(user), req).await,
                "adjust" => stock::adjust(State(s), Extension(user), req).await,
                _ => stock::transfer(State(s), Extension(user), req).await,
            }
            .unwrap_or_else(|error| error)
            .status()
        }
    };
    for action in ["receive", "adjust", "transfer"] {
        assert_eq!(
            send(manager.clone(), action, Some("invalid"), owner(A, false)).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            send(cashier_service.clone(), action, Some(&token), owner(A, false)).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(manager.clone(), action, Some(&token), owner(A, false)).await,
            StatusCode::OK
        );
    }
    let limited = member(A, DEVICE, &["pos:employees:manage"], TILL);
    assert_eq!(
        send(manager.clone(), "transfer", None, limited).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(send(manager, "receive", None, owner(A, false)).await, StatusCode::OK);
    let rows = sqlx::query_as::<_, (String, i64, i64)>(
        "SELECT entry_type,employee_id,created_by FROM stock_ledger
         WHERE business_id=? AND note='actor test' ORDER BY id",
    )
    .bind(A)
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        rows,
        vec![
            ("purchase".into(), CASHIER, CASHIER),
            ("adjustment".into(), CASHIER, CASHIER),
            ("transfer_out".into(), CASHIER, CASHIER),
            ("transfer_in".into(), CASHIER, CASHIER),
            ("purchase".into(), DEVICE, DEVICE),
        ]
    );
    Ok(())
}
