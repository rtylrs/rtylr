use super::*;
use crate::tests::{billing_viewer, checkout_service, owner};
use axum::{
    body::{to_bytes, Body},
    http::Uri,
    Json,
};
use std::sync::Mutex;
use tower::ServiceExt;

async fn call(app: &Router, user: AuthUser, path: &str, data: Value) -> (Code, Value) {
    let request = Request::post(format!("/hub/subscription/v1/{path}"))
        .header("content-type", "application/json")
        .extension(user)
        .body(Body::from(data.to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    (
        response.status(),
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap())
            .unwrap_or_default(),
    )
}

async fn deliver(app: &Router, m: &Value, secret: &[u8]) -> Code {
    let body = json!({"account_id":"biz_demo","type":"membership.updated","data":m}).to_string();
    let time = Utc::now().timestamp();
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).unwrap();
    mac.update(format!("msg_test.{time}.{body}").as_bytes());
    let signature = STANDARD.encode(mac.finalize().into_bytes());
    let req = Request::post("/hub/subscription/v1/whop/webhook")
        .header("webhook-id", "msg_test")
        .header("webhook-timestamp", time)
        .header("webhook-signature", format!("v1,{signature}"))
        .body(Body::from(body))
        .unwrap();
    app.clone().oneshot(req).await.unwrap().status()
}

#[tokio::test]
#[ignore = "isolated MySQL schema and loopback provider"]
async fn checkout_to_repayment_and_resubscription() -> Result<(), Error> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL")?)
        .await?;
    for table in [
        "subscriptions",
        "whop_checkouts",
        "whop_pending_checkouts",
        "whop_annual_access",
        "whop_seat_orders",
        "whop_seat_sync",
    ] {
        for statement in [
            format!("CREATE TEMPORARY TABLE fixture_{table} LIKE {table}"),
            format!("ALTER TABLE fixture_{table} RENAME TO {table}"),
        ] {
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .execute(&pool)
                .await?;
        }
    }
    let remote = Arc::new(Mutex::new(json!({})));
    let latest = remote.clone();
    let writes = Arc::new(Mutex::new(Vec::new()));
    let log = writes.clone();
    let provider=Router::new().fallback(move |method:Method,uri:Uri,headers:HeaderMap,body:Bytes|{
        let latest=latest.clone();
        let log=log.clone();
        async move{
            assert_eq!(headers["authorization"],"Bearer fixture");
            let payload:Value=serde_json::from_slice(&body).unwrap_or_default();
            if method!=Method::GET{
                log.lock().unwrap().push((uri.path().to_string(),payload.clone()));
            }
            let mut m=latest.lock().unwrap();
            Json(match uri.path(){
                "/checkout_configurations"=>{
                    let mut variant=payload["variant"].clone();
                    variant["id"]=json!(format!("plan_{}",log.lock().unwrap().len()));
                    json!({"variant":variant,"purchase_url":"https://sandbox.whop.com/checkout/test"})
                },
                "/memberships/mem_demo"=>{
                    if method==Method::PATCH{
                        m["cancel_at_period_end"]=payload["cancel_at_period_end"].clone();
                        m["updated_at"]=json!(if m["cancel_at_period_end"]==true{"2026-12-02T00:00:00Z"}else{"2026-12-03T00:00:00Z"});
                    }
                    m.clone()
                }
                "/payments"=>json!({"data":[{"id":"pay_demo","account_id":"biz_demo","membership_id":"mem_demo","retryable":true,"status":"open","billing_reason":"subscription_cycle","total":{"amount":"13.98","currency":"usd"}}]}),
                "/payments/pay_demo/retry"=>{assert_eq!(headers["idempotency-key"],"rtylr-retry-pay_demo");json!({"status":"pending"})},
                _=>panic!("unexpected provider call")
            })
        }
    });
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", socket.local_addr()?);
    let server = tokio::spawn(async move { axum::serve(socket, provider).await.unwrap() });
    sqlx::query("CREATE TEMPORARY TABLE users(id bigint,is_banned boolean)")
        .execute(&pool)
        .await?;
    sqlx::query("CREATE TEMPORARY TABLE authorization_business_members(id bigint,business_id bigint,user_id bigint,status varchar(20))").execute(&pool).await?;
    sqlx::query("CREATE TEMPORARY TABLE businesses(id bigint, owner_id bigint, is_active boolean)")
        .execute(&pool)
        .await?;
    sqlx::query("INSERT INTO businesses VALUES (42,1,true)")
        .execute(&pool)
        .await?;
    sqlx::query("CREATE TEMPORARY TABLE manual_access_grants(business_id bigint, plan_id bigint, revoked_at timestamp NULL, expires_at timestamp NULL)").execute(&pool).await?;
    let access = Arc::new(SubscriptionEnforcementState::new(pool.clone()));
    let app = routes(Billing {
        service: checkout_service(),
        pool: pool.clone(),
        access: access.clone(),
        provider: Some(Arc::new(Whop {
            client: Client::builder().no_proxy().build()?,
            key: "fixture".into(),
            account: "biz_demo".into(),
            url,
        })),
        secret: Some("ws_fixture".into()),
    })
    .route("/protected", post(|| async { Code::OK }))
    .layer(axum::middleware::from_fn_with_state(
        access,
        onion_platform::subscription::subscription_enforcement_middleware,
    ));
    let protected = || async {
        app.clone()
            .oneshot(
                Request::post("/protected")
                    .extension(owner(42))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    let input = json!({"plan_slug":"pro","yearly":false});
    assert_eq!(
        call(&app, billing_viewer(42), "checkout", input.clone())
            .await
            .0,
        Code::FORBIDDEN
    );
    let (first, second) = tokio::join!(
        call(&app, owner(42), "checkout", input.clone()),
        call(&app, owner(42), "checkout", input.clone())
    );
    assert_eq!(first.0, Code::OK, "{first:?}");
    assert_eq!(first, second);
    let token = {
        let calls = writes.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1["variant"]["initial_price"], 0);
        assert_eq!(calls[0].1["variant"]["renewal_price"], 13.98);
        calls[0].1["metadata"]["checkout_token"].clone()
    };
    let mut m = json!({"id":"mem_demo","account":{"id":"biz_demo"},"variant_id":"plan_1","metadata":{"checkout_token":token},
        "updated_at":"2026-12-01T00:00:00Z","status":"active","current_period_end":"2027-01-01T00:00:00Z","cancel_at_period_end":false});
    let status = || {
        sqlx::query_scalar::<_, String>(
            "SELECT CAST(status AS CHAR) FROM subscriptions WHERE business_id=42",
        )
        .fetch_optional(&pool)
    };
    assert_eq!(deliver(&app, &m, b"wrong").await, Code::UNAUTHORIZED);
    assert_eq!(status().await?, None);
    assert_eq!(deliver(&app, &m, b"ws_fixture").await, Code::NO_CONTENT);
    assert_eq!(status().await?.as_deref(), Some("active"));
    assert_eq!(protected().await, Code::OK);
    *remote.lock().unwrap() = m.clone();
    let action = |name: &str| json!({"action":name,"membership_id":"mem_demo"});
    assert_eq!(
        call(&app, owner(41), "membership", action("cancel"))
            .await
            .0,
        Code::FORBIDDEN
    );
    assert_eq!(
        call(&app, billing_viewer(42), "membership", action("cancel"))
            .await
            .0,
        Code::FORBIDDEN
    );
    assert_eq!(
        call(&app, owner(42), "membership", action("cancel"))
            .await
            .1["cancel_at_period_end"],
        true
    );
    assert_eq!(status().await?.as_deref(), Some("active"));
    assert_eq!(protected().await, Code::OK);
    assert_eq!(
        call(&app, owner(42), "membership", action("undo")).await.0,
        Code::OK
    );
    m["status"] = json!("past_due");
    m["updated_at"] = json!("2027-01-01T00:00:00Z");
    *remote.lock().unwrap() = m.clone();
    assert_eq!(deliver(&app, &m, b"ws_fixture").await, Code::NO_CONTENT);
    assert_eq!(
        call(&app, owner(42), "checkout", input.clone()).await.0,
        Code::CONFLICT
    );
    let (_, details) = call(&app, owner(42), "membership", action("details")).await;
    assert_eq!(details["retry_amount"], "USD 13.98");
    let mut retry = action("retry");
    retry["payment_id"] = json!("pay_other");
    retry["retry_amount"] = details["retry_amount"].clone();
    assert_eq!(
        call(&app, owner(42), "membership", retry.clone()).await.0,
        Code::CONFLICT
    );
    retry["payment_id"] = json!("pay_demo");
    assert_eq!(call(&app, owner(42), "membership", retry).await.0, Code::OK);
    assert_eq!(status().await?.as_deref(), Some("past_due"));
    assert_eq!(protected().await, Code::PAYMENT_REQUIRED);
    m["status"] = json!("active");
    m["updated_at"] = json!("2027-01-02T00:00:00Z");
    m["current_period_end"] = json!("2027-02-01T00:00:00Z");
    assert_eq!(deliver(&app, &m, b"ws_fixture").await, Code::NO_CONTENT);
    assert_eq!(status().await?.as_deref(), Some("active"));
    assert_eq!(protected().await, Code::OK);
    m["status"] = json!("canceled");
    m["updated_at"] = json!("2027-02-01T00:00:00Z");
    assert_eq!(deliver(&app, &m, b"ws_fixture").await, Code::NO_CONTENT);
    assert_eq!(status().await?.as_deref(), Some("cancelled"));
    assert_eq!(protected().await, Code::PAYMENT_REQUIRED);
    assert_eq!(
        call(
            &app,
            owner(42),
            "checkout",
            json!({"plan_slug":"pro","yearly":true})
        )
        .await
        .0,
        Code::OK
    );
    {
        let calls = writes.lock().unwrap();
        assert_eq!(calls.len(), 5);
        assert_eq!(calls[4].1["variant"]["initial_price"], 0);
        assert_eq!(calls[4].1["variant"]["renewal_price"], 119.76);
        m["metadata"] = calls[4].1["metadata"].clone();
    }
    m["variant_id"] = json!("plan_5");
    m["id"] = json!("mem_new");
    m["status"] = json!("active");
    assert_eq!(deliver(&app, &m, b"ws_fixture").await, Code::NO_CONTENT);
    assert_eq!(status().await?.as_deref(), Some("active"));
    assert_eq!(protected().await, Code::OK);
    for expected in [Code::PAYMENT_REQUIRED, Code::OK] {
        let mut member = owner(42);
        member.user_id = 13;
        member.effective_access = None;
        let res = app
            .clone()
            .oneshot(
                Request::post("/protected")
                    .extension(member)
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(res.status(), expected);
        sqlx::query("UPDATE whop_annual_access SET covered='[13]'")
            .execute(&pool)
            .await?;
    }
    server.abort();
    Ok(())
}
