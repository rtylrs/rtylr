//! Website form to provider, on real MySQL with a stand-in for Resend.
//! Needs MySQL at ONION_TEST_DATABASE_SERVER; each test makes its own database.

use axum::{
    body::Body,
    extract::State,
    http::{HeaderMap, Request, StatusCode},
    routing::post,
    Json, Router,
};
use onion_platform::email::{queue, Mailer};
use onion_platform::idempotency::{idempotency_middleware, IdempotencyState};
use onion_websitelead::{
    alerts, application::WebsiteLeadService, infrastructure::SqlxLeadRepository,
};
use serde_json::{json, Value};
use sqlx::MySqlPool;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::watch, task::JoinHandle};
use tower::ServiceExt;

const VISITOR: &str = "visitor@example.invalid";

#[derive(Clone, Copy, PartialEq)]
enum Provider {
    Works,
    Rejects,
    /// Accepts the email, then answers with an error.
    LosesAnswer,
    /// Accepts the email, then never answers.
    Hangs,
}

#[derive(Default)]
struct Outbox {
    mode: Option<Provider>,
    calls: usize,
    by_key: HashMap<String, (Value, String)>,
}
type Shared = Arc<Mutex<Outbox>>;

async fn accept(
    State(outbox): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let key = headers["idempotency-key"].to_str().unwrap().to_string();
    let (mode, id) = {
        let mut outbox = outbox.lock().unwrap();
        outbox.calls += 1;
        let mode = outbox.mode.unwrap_or(Provider::Works);
        if mode == Provider::Rejects {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({})));
        }
        let next = format!("msg-{}", outbox.by_key.len() + 1);
        let (first, id) = outbox.by_key.entry(key).or_insert((body.clone(), next));
        if *first != body {
            return (StatusCode::CONFLICT, Json(json!({})));
        }
        (mode, id.clone())
    };
    match mode {
        Provider::LosesAnswer => (StatusCode::BAD_GATEWAY, Json(json!({}))),
        Provider::Hangs => std::future::pending().await,
        _ => (StatusCode::OK, Json(json!({ "id": id }))),
    }
}

struct Site {
    pool: MySqlPool,
    app: Router,
    outbox: Shared,
    mailer: Arc<Mailer>,
    team: Vec<String>,
}

impl Site {
    async fn new(name: &str) -> Self {
        let server = std::env::var("ONION_TEST_DATABASE_SERVER")
            .unwrap_or_else(|_| "mysql://root:fixture@127.0.0.1:33306".into());
        let admin = MySqlPool::connect(&format!("{server}/mysql"))
            .await
            .unwrap();
        for sql in ["DROP DATABASE IF EXISTS", "CREATE DATABASE"] {
            sqlx::raw_sql(sqlx::AssertSqlSafe(format!("{sql} lead_{name}")))
                .execute(&admin)
                .await
                .unwrap();
        }
        let pool = MySqlPool::connect(&format!("{server}/lead_{name}"))
            .await
            .unwrap();
        for schema in [
            include_str!("../../../internal/platform/emailqueue/sql/schema/shared/email_jobs.sql"),
            include_str!("../../../internal/modules/websitelead/sql/schema/voxire/website_leads.sql"),
            include_str!("../../../internal/modules/websitelead/sql/migration_20261224_lead_notifications.sql"),
            "CREATE TABLE schema_migrations(filename VARCHAR(255) PRIMARY KEY, applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP);
             INSERT INTO schema_migrations VALUES('internal/modules/websitelead/sql/migration_20261224_lead_notifications.sql', NOW() - INTERVAL 1 HOUR)",
        ] {
            sqlx::raw_sql(schema).execute(&pool).await.unwrap();
        }
        let outbox = Shared::default();
        let provider = Router::new()
            .route("/emails", post(accept))
            .with_state(outbox.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
        Self {
            // As in the API: the shared layer must leave form retries to the lead.
            app: onion_websitelead::api::router(Arc::new(WebsiteLeadService::new(Arc::new(
                SqlxLeadRepository::new(pool.clone()),
            ))))
            .layer(axum::middleware::from_fn_with_state(
                Arc::new(IdempotencyState::new(None)),
                idempotency_middleware,
            )),
            mailer: Arc::new(Mailer::with_base_url("test".into(), url)),
            team: alerts::recipients("info@voxire.com,sales@voxire.com"),
            pool,
            outbox,
        }
    }

    async fn submit(&self, path: &str, key: Option<&str>, body: Value) -> StatusCode {
        let mut request = Request::post(path);
        if let Some(key) = key {
            request = request.header("Idempotency-Key", key);
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        assert!(!response.headers().contains_key("idempotent-replayed"));
        response.status()
    }

    async fn quote(&self) {
        let body = json!({"name":"Test","email":VISITOR,"service":"web"});
        assert_eq!(self.submit("/quote", None, body).await, 200);
    }

    async fn job(&self) {
        alerts::run(&self.pool, &self.team).await.unwrap();
    }

    fn provider(&self, mode: Provider) {
        self.outbox.lock().unwrap().mode = Some(mode);
    }

    fn sent(&self) -> Vec<Value> {
        let outbox = self.outbox.lock().unwrap();
        outbox
            .by_key
            .values()
            .map(|(body, _)| body.clone())
            .collect()
    }

    fn calls(&self) -> usize {
        self.outbox.lock().unwrap().calls
    }

    fn worker(&self) -> (watch::Sender<bool>, JoinHandle<Result<(), String>>) {
        let (stop, rx) = watch::channel(false);
        let task = tokio::spawn(queue::run(self.pool.clone(), self.mailer.clone(), rx));
        (stop, task)
    }

    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn run_sql(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn wait(&self, what: &str, sql: &str, expected: i64, seconds: u64) {
        for _ in 0..seconds * 5 {
            if self.count(sql).await == expected {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("{what}: {} instead of {expected}", self.count(sql).await);
    }

    async fn assert_notified_once(&self, leads: i64) {
        self.job().await;
        assert_eq!(
            self.count("SELECT COUNT(*) FROM voxire_website_leads")
                .await,
            leads
        );
        assert_eq!(self.count(ACCEPTED).await, leads * 2);
        assert_eq!(
            self.count("SELECT COUNT(DISTINCT provider_message_id) FROM voxire_lead_notifications")
                .await,
            leads * 2
        );
        let sent = self.sent();
        assert_eq!(sent.len() as i64, leads * 2);
        for email in &sent {
            let to = email["to"].as_array().unwrap();
            assert_eq!(to.len(), 1);
            assert!(self.team.contains(&to[0].as_str().unwrap().to_string()));
            assert_eq!(email["from"], "Voxire Leads <noreply@voxire.com>");
            assert!(email["subject"].as_str().unwrap().starts_with("[Lead #"));
        }
    }
}

const SENT: &str = "SELECT COUNT(*) FROM email_jobs WHERE status='sent'";
const ACCEPTED: &str = "SELECT COUNT(*) FROM voxire_lead_notifications WHERE status='accepted'";
const JOBS: &str = "SELECT COUNT(*) FROM email_jobs";

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn quote_phone_only_and_contact_each_alert_the_team_once() {
    let site = Site::new("forms").await;
    for (path, body) in [
        (
            "/quote",
            json!({"name":"A","email":VISITOR,"service":"web","budget":"$5k-$15k"}),
        ),
        (
            "/quote",
            json!({"name":"B","phone_number":"+961 3 000 000","service":"seo"}),
        ),
        (
            "/contact",
            json!({"name":"C","email":VISITOR,"message":"hello"}),
        ),
        ("/contact", json!({"name":"D","email":"not an address"})),
        // The form takes this one, the provider may refuse it as reply_to.
        (
            "/quote",
            json!({"name":"E","email":"a\"b@x.com","service":"web"}),
        ),
    ] {
        assert_eq!(site.submit(path, None, body).await, 200);
    }
    site.job().await;
    site.job().await;
    assert_eq!(site.count(JOBS).await, 10);
    let (stop, task) = site.worker();
    site.wait("sent", SENT, 10, 20).await;
    stop.send_replace(true);
    task.await.unwrap().unwrap();
    site.assert_notified_once(5).await;
    let mut subjects: Vec<_> = site
        .sent()
        .iter()
        .map(|m| {
            (
                m["subject"].as_str().unwrap().to_string(),
                m["reply_to"].clone(),
            )
        })
        .collect();
    subjects.sort_by(|a, b| a.0.cmp(&b.0));
    subjects.dedup();
    assert_eq!(
        subjects,
        [
            ("[Lead #1] web from A - $5k-$15k".into(), json!(VISITOR)),
            ("[Lead #2] seo from B".into(), Value::Null),
            ("[Lead #3] Contact message from C".into(), json!(VISITOR)),
            ("[Lead #4] Contact message from D".into(), Value::Null),
            ("[Lead #5] web from E".into(), Value::Null),
        ]
    );
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn a_repeated_submission_is_one_lead() {
    let site = Site::new("duplicate").await;
    let body = || json!({"name":"A","email":VISITOR,"service":"web"});
    let key = Some("0b8c1f0e-6f0a-4f5e-9d3c-1a2b3c4d5e6f");
    let (a, b) = tokio::join!(
        site.submit("/quote", key, body()),
        site.submit("/quote", key, body())
    );
    assert_eq!((a, b), (StatusCode::OK, StatusCode::OK));
    site.job().await;
    assert_eq!(site.submit("/quote", key, body()).await, 200);
    site.job().await;
    assert_eq!(
        site.count("SELECT COUNT(*) FROM voxire_website_leads")
            .await,
        1
    );
    assert_eq!(site.count(JOBS).await, 2);
    // A person who really asks twice is two leads, with or without a key.
    site.submit(
        "/quote",
        Some("1b8c1f0e-6f0a-4f5e-9d3c-1a2b3c4d5e6f"),
        body(),
    )
    .await;
    site.submit("/quote", None, body()).await;
    assert_eq!(
        site.count("SELECT COUNT(*) FROM voxire_website_leads")
            .await,
        3
    );
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn a_queue_failure_keeps_the_lead_and_recovers() {
    let site = Site::new("enqueue").await;
    site.run_sql("RENAME TABLE email_jobs TO away").await;
    site.quote().await;
    assert!(alerts::run(&site.pool, &site.team).await.is_err());
    assert_eq!(
        site.count("SELECT COUNT(*) FROM voxire_lead_notifications")
            .await,
        0
    );
    assert_eq!(
        site.count(
            "SELECT COUNT(*) FROM voxire_website_leads WHERE notify_requested_at IS NOT NULL"
        )
        .await,
        1
    );
    site.run_sql("RENAME TABLE away TO email_jobs").await;
    site.job().await;
    assert_eq!(site.count(JOBS).await, 2);
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn worker_restart_during_a_send_does_not_send_twice() {
    let site = Site::new("restart").await;
    site.quote().await;
    site.job().await;
    site.provider(Provider::Hangs);
    let (stop, task) = site.worker();
    for _ in 0..100 {
        if site.calls() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!((site.calls(), site.count(SENT).await), (2, 0));
    stop.send_replace(true);
    task.await.unwrap().unwrap();
    site.provider(Provider::Works);
    let (stop, task) = site.worker();
    site.wait("sent", SENT, 2, 20).await;
    stop.send_replace(true);
    task.await.unwrap().unwrap();
    assert_eq!(site.calls(), 4);
    site.assert_notified_once(1).await;
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn worker_crash_during_a_send_does_not_send_twice() {
    let site = Site::new("crash").await;
    site.quote().await;
    site.job().await;
    site.provider(Provider::Hangs);
    let (_stop, task) = site.worker();
    for _ in 0..100 {
        if site.calls() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    task.abort();
    let _ = task.await;
    assert_eq!(
        site.count("SELECT COUNT(*) FROM email_jobs WHERE status='processing'")
            .await,
        2
    );
    site.run_sql("UPDATE email_jobs SET updated_at=NOW()-INTERVAL 6 MINUTE")
        .await;
    site.provider(Provider::Works);
    let (stop, task) = site.worker();
    site.wait("recovered", SENT, 2, 90).await;
    stop.send_replace(true);
    task.await.unwrap().unwrap();
    site.assert_notified_once(1).await;
}

#[tokio::test]
#[ignore = "requires isolated MySQL and takes over two minutes"]
async fn a_provider_timeout_is_retried_without_a_second_email() {
    let site = Site::new("timeout").await;
    site.quote().await;
    site.job().await;
    site.provider(Provider::Hangs);
    let (stop, task) = site.worker();
    site.wait(
        "timed out",
        "SELECT COUNT(*) FROM email_jobs WHERE status='pending' AND last_error='email delivery timed out'",
        2,
        140,
    )
    .await;
    site.provider(Provider::Works);
    site.wait("sent", SENT, 2, 60).await;
    stop.send_replace(true);
    task.await.unwrap().unwrap();
    site.assert_notified_once(1).await;
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn an_outage_shows_as_failed_and_is_retried_only_while_safe() {
    let site = Site::new("outage").await;
    site.quote().await;
    site.job().await;
    site.provider(Provider::LosesAnswer);
    let (stop, task) = site.worker();
    for attempt in 1..=3 {
        site.wait(
            "attempts",
            &format!("SELECT COUNT(*) FROM email_jobs WHERE attempts={attempt}"),
            2,
            20,
        )
        .await;
        site.run_sql("UPDATE email_jobs SET scheduled_at=NOW() WHERE status='pending'")
            .await;
    }
    site.job().await;
    let failed = "SELECT COUNT(*) FROM voxire_lead_notifications WHERE status='failed' AND last_error IS NOT NULL";
    assert_eq!(site.count(failed).await, 2);
    // Too old for the provider to recognise a repeat: left for a person.
    site.run_sql("UPDATE email_jobs SET created_at=created_at-INTERVAL 24 HOUR, updated_at=NOW()-INTERVAL 1 HOUR").await;
    site.job().await;
    assert_eq!(site.count(failed).await, 2);
    // Inside the window it goes out again under the same key.
    site.provider(Provider::Works);
    site.run_sql("UPDATE email_jobs SET created_at=created_at+INTERVAL 24 HOUR, updated_at=NOW()-INTERVAL 1 HOUR").await;
    site.job().await;
    site.wait("sent", SENT, 2, 20).await;
    stop.send_replace(true);
    task.await.unwrap().unwrap();
    site.assert_notified_once(1).await;
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn a_rejected_send_is_retried_until_it_is_accepted() {
    let site = Site::new("retry").await;
    // An older database can hold the queue in another collation.
    site.run_sql(
        "ALTER TABLE email_jobs CONVERT TO CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci",
    )
    .await;
    site.quote().await;
    site.job().await;
    site.provider(Provider::Rejects);
    let (stop, task) = site.worker();
    site.wait(
        "first attempt",
        "SELECT COUNT(*) FROM email_jobs WHERE attempts=1 AND status='pending'",
        2,
        20,
    )
    .await;
    assert!(site.sent().is_empty());
    site.provider(Provider::Works);
    site.wait("sent", SENT, 2, 50).await;
    stop.send_replace(true);
    task.await.unwrap().unwrap();
    site.assert_notified_once(1).await;
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn leads_saved_before_alerts_are_left_alone() {
    let site = Site::new("history").await;
    site.run_sql(
        "INSERT INTO voxire_website_leads(name,email) VALUES('Old','old@example.invalid')",
    )
    .await;
    site.quote().await;
    site.job().await;
    assert_eq!(
        site.count("SELECT COUNT(*) FROM voxire_lead_notifications WHERE lead_id=1")
            .await,
        0
    );
    assert_eq!(
        site.count("SELECT COUNT(*) FROM voxire_lead_notifications WHERE lead_id=2")
            .await,
        2
    );
    // The ledger still answers after the queue has deleted its row.
    site.run_sql("DELETE FROM email_jobs").await;
    site.job().await;
    assert_eq!(site.count(JOBS).await, 0);
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn an_older_api_alone_shows_in_the_heartbeat() {
    let site = Site::new("old_api").await;
    // No lead has ever asked for an alert. Alerts went live an hour ago.
    site.run_sql("INSERT INTO voxire_website_leads(name,email,created_at) VALUES('Old','old@example.invalid',NOW()-INTERVAL 2 HOUR),('New','new@example.invalid',NOW())").await;
    assert_eq!(alerts::unrequested(&site.pool).await.unwrap(), 1);
    site.quote().await;
    assert_eq!(alerts::unrequested(&site.pool).await.unwrap(), 1);
    site.run_sql("DELETE FROM schema_migrations").await;
    assert_eq!(alerts::unrequested(&site.pool).await.unwrap(), 2);
    // A gap that is over stops counting after a day.
    site.run_sql("UPDATE voxire_website_leads SET created_at=NOW()-INTERVAL 25 HOUR WHERE notify_requested_at IS NULL").await;
    assert_eq!(alerts::unrequested(&site.pool).await.unwrap(), 0);
}
