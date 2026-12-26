use axum::{
    body::{to_bytes, Body},
    extract::Request,
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use onion_caret::{
    chat::{self, AiQuota, ChatService, Reservation},
    chat_tools::ApiGateway,
    infrastructure::SqlxCaretRepository,
    provider::Provider,
};
use onion_platform::{
    auth::AuthUser,
    authorization::{EffectiveAccess, EffectiveAppAccess},
    backplane::Backplane,
    tenant::TenantResolver,
};
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;

struct Fixture;
#[async_trait::async_trait]
impl AiQuota for Fixture {
    async fn reserve(&self, _: i64, _: i64) -> Result<Reservation, String> {
        Ok(Reservation::Allowed { reserved: 1 })
    }
    async fn reconcile(&self, _: i64, _: i64, _: i64, _: i64) {}
}
#[async_trait::async_trait]
impl TenantResolver for Fixture {
    async fn resolve_business_id(&self, b: i64, u: i64) -> Result<i64, String> {
        if u == 77 && matches!(b, 9841 | 9842) {
            Ok(b)
        } else {
            Err("denied".into())
        }
    }
}
async fn identity(mut req: Request, next: Next) -> Response {
    let (b, rev, prod) = match req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
    {
        Some("Bearer A") => (9841, true, true),
        Some("Bearer B") => (9842, true, true),
        Some("Bearer revenue") => (9841, true, false),
        Some("Bearer catalog") => (9842, false, true),
        Some("Bearer neither") => (9841, false, false),
        _ => return StatusCode::UNAUTHORIZED.into_response(),
    };
    let app = |name: &str, p: &str, allow: bool| EffectiveAppAccess {
        app_id: name.into(),
        licensed: true,
        has_access: true,
        permissions: if allow { vec![p.into()] } else { vec![] },
        ..Default::default()
    };
    req.extensions_mut().insert(AuthUser {
        user_id: 77,
        business_id: b,
        effective_access: Some(EffectiveAccess {
            business_id: b,
            apps: vec![
                app("erp", "erp:products:view", prod),
                app("insights", "insights:dashboard:view", rev),
            ],
            ..Default::default()
        }),
        ..Default::default()
    });
    next.run(req).await
}
#[tokio::test]
async fn execution() {
    let db = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/verify")
        .await
        .unwrap();
    sqlx::raw_sql("INSERT INTO businesses(id,owner_id,name,currency,timezone) VALUES(9841,9841,'A','USD','UTC'),(9842,9842,'B','USD','UTC');
 INSERT INTO pos_orders(owner_id,business_id,order_number,total,payment_status,payment_method,paid_at,created_at) VALUES(9841,9841,'A',123,'paid','cash','2026-03-10 10:00:00','2026-03-10 10:00:00'),(9842,9842,'B',456,'paid','cash','2026-03-10 10:00:00','2026-03-10 10:00:00');
 INSERT INTO erp_products(owner_id,business_id,name,is_active) VALUES(9841,9841,'FixtureRose',1),(9842,9842,'FixtureMint',1)").execute(&db).await.unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let stub=Router::new().route("/chat/completions",post(move|Json(v):Json<Value>|{
 let tx=tx.clone();async move{
 let m=v["messages"].as_array().unwrap();
 let call=|index:i32,name:&str,args:Value|json!({"index":index,"id":format!("tool{index}"),"type":"function","function":{"name":name,"arguments":args.to_string()}});
 let delta=if m.last().unwrap()["role"]=="user"{
 json!({"tool_calls":[call(0,"insights__get_revenue_series",json!({"period":"2026-03-10,2026-03-10"})),call(1,"erp__list_products",json!({"search":"Fixture"}))]})
 }else{
 let results:Vec<Value>=m.iter().filter(|x|x["role"]=="tool").map(|x|serde_json::from_str(x["content"].as_str().unwrap()).unwrap()).collect();
 let answer=format!("Revenue {} product {}",results[0]["overview"]["total"],results[1]["products"][0]["name"]);
 tx.send((results,m.iter().any(|x|x["role"]=="assistant" && x["content"].as_str().unwrap_or("").contains("FixtureRose")))).unwrap();
 json!({"content":answer})
 };
 format!("data: {}\n\ndata: [DONE]\n\n",json!({"choices":[{"delta":delta}]}))
 }}));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, stub).await.unwrap() });
    let gateway = Arc::new(ApiGateway::default());
    let app = chat::router(Arc::new(ChatService {
        repository: Arc::new(SqlxCaretRepository::new(db.clone())),
        quota: Arc::new(Fixture),
        gateway: gateway.clone(),
        providers: vec![Provider {
            name: "openai",
            model: "fixture",
            base_url,
            key: "fixture".into(),
        }],
        http: reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap(),
    }))
    .merge(onion_insights::api::router(Arc::new(
        onion_insights::application::Insights {
            tenant: Arc::new(Fixture),
            store: onion_insights::infrastructure::Store(db.clone()),
        },
    )))
    .merge(onion_erp_products::api::router(Arc::new(
        onion_erp_products::application::Catalog {
            tenant: Arc::new(Fixture),
            store: onion_erp_products::infrastructure::Store(db.clone()),
            backplane: Arc::new(Backplane::from_env().unwrap()),
        },
    )))
    .layer(middleware::from_fn(identity));
    gateway.connect(app.clone());
    let mut session = String::new();
    for (token, revenue, product, reuse) in [
        ("A", 123, "FixtureRose", false),
        ("B", 456, "FixtureMint", false),
        ("B", 0, "", true),
        ("revenue", 123, "", false),
        ("catalog", 0, "FixtureMint", false),
        ("neither", 0, "", false),
        ("neither", 0, "", true),
    ] {
        let body = json!({"prompt":"Revenue and products?","session_id":if reuse{session.as_str()}else{""}});
        let req = Request::post("/ai/generate-text-stream")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::from(body.to_string()))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        if reuse && token == "B" {
            assert_eq!(res.status(), StatusCode::NOT_FOUND);
            println!("B refused A chat");
            continue;
        }
        let status = res.status();
        let out =
            String::from_utf8(to_bytes(res.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
        assert_eq!(status, StatusCode::OK, "{out}");
        let (r, prior) = rx.try_recv().unwrap_or_else(|_| panic!("{out}"));
        println!("{token} reuse={reuse} prior_A_answer={prior} results={r:?}");
        if revenue == 0 {
            assert!(r[0]["error"].as_str().unwrap().contains("permission"))
        } else {
            assert_eq!(r[0]["overview"]["total"].as_f64(), Some(revenue as f64))
        }
        if product.is_empty() {
            assert!(r[1]["error"].as_str().unwrap().contains("permission"))
        } else {
            assert_eq!(r[1]["products"].as_array().unwrap().len(), 1);
            assert_eq!(r[1]["products"][0]["name"], product)
        }
        if token == "A" {
            session = sqlx::query_scalar("SELECT session_id FROM chat_sessions WHERE user_id=77")
                .fetch_one(&db)
                .await
                .unwrap();
            assert!(out.contains("FixtureRose"));
            assert!(!out.contains("\"output\":"));
            let stored: String = sqlx::query_scalar("SELECT CONCAT(content,CAST(metadata AS CHAR)) FROM conversation_messages WHERE session_id=? AND role='assistant'")
                .bind(&session).fetch_one(&db).await.unwrap();
            assert!(stored.starts_with("Ask again"));
            assert!(!stored.contains("FixtureRose") && !stored.contains("tool_call"));
            sqlx::query("INSERT INTO conversation_messages(session_id,user_id,role,content,metadata) VALUES(?,77,'assistant','FixtureRose legacy',JSON_OBJECT('blocks',JSON_ARRAY(JSON_OBJECT('type','tool_call','name','erp.list_products'))))")
                .bind(&session).execute(&db).await.unwrap();
            let messages = onion_hub_admin::memory::repo::MemoryRepository::new(db.clone()).context_messages(&session).await.unwrap();
            assert_eq!(messages.len(),2);
        }
        assert!(
            !prior,
            "Prior restricted product and revenue answer sent to provider after role downgrade"
        );
    }
    server.abort();
}
