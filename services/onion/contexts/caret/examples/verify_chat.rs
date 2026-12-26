use std::sync::Arc;
use axum::{Extension, Json, routing::get};
use onion_caret::{api, application::CaretService, chat::{self, AiQuota, ChatService, Reservation}, chat_tools::ApiGateway, infrastructure::SqlxCaretRepository, provider::Provider};
use onion_platform::auth::AuthUser;
use serde_json::json;

struct FixtureQuota;
#[async_trait::async_trait]
impl AiQuota for FixtureQuota {
    async fn reserve(&self, _: i64, _: i64) -> Result<Reservation, String> {
        Ok(Reservation::Allowed { reserved: 1 })
    }
    async fn reconcile(&self, _: i64, _: i64, _: i64, _: i64) {}
}

#[tokio::main]
async fn main() {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/verify").await.unwrap();
    let repo = Arc::new(SqlxCaretRepository::new(pool));
    let gateway = Arc::new(ApiGateway::default());
    let app = api::router(Arc::new(CaretService::new(repo.clone())))
        .merge(chat::router(Arc::new(ChatService {
            repository: repo, quota: Arc::new(FixtureQuota), gateway: gateway.clone(),
            providers: vec![Provider { name: "openai", model: "fixture", base_url: "http://127.0.0.1:9951".into(), key: "fixture".into() }],
            http: reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).build().unwrap(),
        })))
        .route("/hub/currency/v1/currencies",get(|| async {Json(json!({"currencies":[]}))}))
        .route("/health",get(|| async {"ready"}))
        .layer(Extension(AuthUser{user_id:1,business_id:101,..Default::default()}));
    gateway.connect(app.clone());
    axum::serve(tokio::net::TcpListener::bind("127.0.0.1:9950").await.unwrap(),app).await.unwrap();
}
