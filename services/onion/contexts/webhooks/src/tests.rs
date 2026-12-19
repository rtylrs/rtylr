use super::*;
use crate::{notifier, sender};
use chrono::Utc;
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires isolated MySQL fixture"]
async fn fanout_delivers_or_dead_letters_and_notifies_once_per_day() -> sqlx::Result<()> {
    let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/webhooks").await?;
    sqlx::raw_sql(
        "DROP TABLE IF EXISTS platform_events;
         DROP TABLE IF EXISTS hub_webhooks;
         DROP TABLE IF EXISTS webhook_deliveries;
         DROP TABLE IF EXISTS webhook_dead_delivery_notices;
         DROP TABLE IF EXISTS authorization_business_members;
         DROP TABLE IF EXISTS users;
         DROP TABLE IF EXISTS businesses;
         DROP TABLE IF EXISTS email_jobs;
         CREATE TABLE platform_events (
           id BIGINT UNSIGNED NOT NULL PRIMARY KEY,
           business_id BIGINT NOT NULL,
           event_type VARCHAR(64) NOT NULL,
           subject_type VARCHAR(64) NOT NULL,
           subject_id BIGINT NOT NULL,
           payload JSON NOT NULL,
           dedupe_key VARCHAR(191) NOT NULL,
           occurred_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
           dispatched_at TIMESTAMP NULL DEFAULT NULL
         );
         CREATE TABLE hub_webhooks (
           id BIGINT NOT NULL PRIMARY KEY,
           owner_id BIGINT NOT NULL,
           business_id BIGINT NOT NULL,
           url VARCHAR(2048) NOT NULL,
           events JSON NOT NULL,
           secret VARCHAR(255) NOT NULL,
           is_active BOOLEAN NOT NULL DEFAULT TRUE,
           last_triggered_at TIMESTAMP NULL DEFAULT NULL
         );
         CREATE TABLE webhook_deliveries (
           id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
           business_id BIGINT NOT NULL,
           webhook_id BIGINT NOT NULL,
           event_id BIGINT UNSIGNED NOT NULL,
           status VARCHAR(16) NOT NULL DEFAULT 'pending',
           attempts TINYINT UNSIGNED NOT NULL DEFAULT 0,
           max_attempts TINYINT UNSIGNED NOT NULL DEFAULT 5,
           next_attempt_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
           response_status SMALLINT NULL,
           last_error TEXT NULL,
           delivered_at TIMESTAMP NULL DEFAULT NULL,
           created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
           updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
           UNIQUE KEY uk_webhook_deliveries_target (webhook_id, event_id)
         );
         CREATE TABLE webhook_dead_delivery_notices (
           business_id BIGINT NOT NULL,
           webhook_id BIGINT NOT NULL,
           notice_date DATE NOT NULL,
           PRIMARY KEY (business_id, webhook_id, notice_date)
         );
         CREATE TABLE businesses (id BIGINT PRIMARY KEY, owner_id BIGINT, is_active BOOLEAN);
         CREATE TABLE users (id BIGINT PRIMARY KEY, email VARCHAR(255), full_name TEXT);
         CREATE TABLE authorization_business_members (
           business_id BIGINT, user_id BIGINT, status VARCHAR(16)
         );
         CREATE TABLE email_jobs (
           id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
           priority TINYINT NOT NULL DEFAULT 1,
           to_email TEXT NOT NULL,
           subject TEXT NOT NULL,
           html TEXT NOT NULL,
           text_body TEXT,
           from_email TEXT,
           reply_to TEXT,
           dedupe_key VARCHAR(191) UNIQUE
         );
         INSERT INTO businesses VALUES (10, 1, TRUE);
         INSERT INTO users VALUES (2, 'hook-owner@example.test', 'Hook Owner');
         INSERT INTO authorization_business_members VALUES (10, 2, 'active');
         INSERT INTO hub_webhooks \
           (id, owner_id, business_id, url, events, secret, is_active) \
           VALUES (1, 2, 10, 'http://127.0.0.1:9/hook', JSON_ARRAY('order_created'), 's', TRUE);
         INSERT INTO platform_events \
           (id, business_id, event_type, subject_type, subject_id, payload, dedupe_key) \
           VALUES (100, 10, 'order_created', 'order', 5, JSON_OBJECT('order_id', 5), 'order_created:order:5');",
    )
    .execute(&pool)
    .await?;
    let event = onion_platform::eventbus::Event {
        id: 100,
        business_id: 10,
        event_type: "order_created".into(),
        subject_type: "order".into(),
        subject_id: 5,
        occurred_at: Utc::now().naive_utc(),
        payload: r#"{"order_id":5}"#.into(),
        dedupe_key: "order_created:order:5".into(),
    };
    dispatch_event(&pool, &event)
        .await
        .map_err(sqlx::Error::Protocol)?;
    dispatch_event(&pool, &event)
        .await
        .map_err(sqlx::Error::Protocol)?;
    let queued: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM webhook_deliveries WHERE event_id = 100")
            .fetch_one(&pool)
            .await?;
    assert_eq!(queued, 1);

    sender::process_due(&pool)
        .await
        .map_err(sqlx::Error::Protocol)?;
    let (status, last_error): (String, Option<String>) =
        sqlx::query_as("SELECT status, last_error FROM webhook_deliveries WHERE event_id = 100")
            .fetch_one(&pool)
            .await?;
    assert_eq!(status, "dead");
    assert!(last_error
        .unwrap_or_default()
        .contains("not reachable from this platform"));

    notifier::notify_failing(&pool)
        .await
        .map_err(sqlx::Error::Protocol)?;
    notifier::notify_failing(&pool)
        .await
        .map_err(sqlx::Error::Protocol)?;
    let messages =
        sqlx::query_as::<_, (String, String)>("SELECT to_email, text_body FROM email_jobs")
            .fetch_all(&pool)
            .await?;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].0, "hook-owner@example.test");
    assert!(messages[0].1.contains("http://127.0.0.1:9/hook"));
    Ok(())
}
