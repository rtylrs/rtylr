//! The language a person reads RTYLR in, against migrated MySQL.
use super::*;
use crate::infrastructure::SqlxProfiles;
use axum::body::{to_bytes, Body};
use serde_json::{json, Value};
use sqlx::MySqlPool;
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};

const MIGRATION: &str = include_str!(
    "../../../../internal/modules/notifications/sql/migration_20261230_hub_notification_language_choice.sql"
);

fn url() -> String {
    std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL")
}

struct Person {
    service: Profiles,
    pool: MySqlPool,
    id: i64,
}

async fn person(pool: &MySqlPool) -> Person {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let email = format!(
        "language-{}-{}-{}@example.test",
        std::process::id(),
        chrono::Utc::now().timestamp_micros(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let id =
        sqlx::query("INSERT INTO users (email, password_hash, full_name) VALUES (?, '', 'Reader')")
            .bind(email)
            .execute(pool)
            .await
            .unwrap()
            .last_insert_id() as i64;
    Person {
        service: Profiles::new(Arc::new(SqlxProfiles(pool.clone())), String::new()),
        pool: pool.clone(),
        id,
    }
}

impl Person {
    fn user(&self) -> Extension<AuthUser> {
        Extension(AuthUser {
            user_id: self.id,
            ..Default::default()
        })
    }
    async fn read(&self) -> Value {
        let answer = profile(State(self.service.clone()), self.user()).await;
        assert_eq!(answer.status(), StatusCode::OK);
        serde_json::from_slice(&to_bytes(answer.into_body(), 1 << 20).await.unwrap()).unwrap()
    }
    async fn save(&self, body: Value) -> StatusCode {
        let request = Request::new(Body::from(body.to_string()));
        save_profile(State(self.service.clone()), self.user(), request)
            .await
            .status()
    }
    async fn rows(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM hub_notification_profiles WHERE user_id = ?")
            .bind(self.id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_picked_language_stays_until_another_is_picked() {
    let pool = MySqlPool::connect(&url()).await.unwrap();
    let (reader, other) = (person(&pool).await, person(&pool).await);
    assert_eq!(
        reader.read().await,
        json!({"language": "en", "chosen": false})
    );

    // The language on the screen is kept, but it is no pick.
    for language in ["fr", "ar"] {
        assert_eq!(
            reader.save(json!({ "language": language })).await,
            StatusCode::OK
        );
        assert_eq!(
            reader.read().await,
            json!({"language": language, "chosen": false})
        );
    }

    assert_eq!(other.save(json!({"language": "fr"})).await, StatusCode::OK);
    for language in ["ar", "fr", "ar"] {
        let pick = json!({"language": language, "chosen": true});
        assert_eq!(reader.save(pick.clone()).await, StatusCode::OK);
        assert_eq!(reader.read().await, pick);
        for screen in [
            json!({"language": "en"}),
            json!({"language": "en", "chosen": false}),
        ] {
            assert_eq!(reader.save(screen).await, StatusCode::OK);
            assert_eq!(reader.read().await, pick);
        }
    }
    assert_eq!(reader.rows().await, 1);

    // One person's pick leaves the other one free to follow their screen.
    assert_eq!(
        other.read().await,
        json!({"language": "fr", "chosen": false})
    );
    assert_eq!(other.save(json!({"language": "en"})).await, StatusCode::OK);
    assert_eq!(
        other.read().await,
        json!({"language": "en", "chosen": false})
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_first_save_can_be_a_pick_and_a_bad_one_changes_nothing() {
    let pool = MySqlPool::connect(&url()).await.unwrap();
    let reader = person(&pool).await;
    let pick = json!({"language": "ar", "chosen": true});
    assert_eq!(reader.save(pick.clone()).await, StatusCode::OK);
    for bad in [
        json!({"language": "de", "chosen": true}),
        json!({"language": "", "chosen": true}),
        json!({"language": "en", "chosen": "yes"}),
        json!({"chosen": true}),
    ] {
        assert_eq!(
            reader.save(bad.clone()).await,
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
    assert_eq!(reader.read().await, pick);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_migration_runs_twice_and_leaves_earlier_rows_unpicked() {
    let server = MySqlPool::connect(&url()).await.unwrap();
    let name = format!("language_upgrade_{}", std::process::id());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
        .execute(&server)
        .await
        .unwrap();
    let options: sqlx::mysql::MySqlConnectOptions = url().parse().unwrap();
    let pool = MySqlPool::connect_with(options.database(&name))
        .await
        .unwrap();
    // A task of its own, so the database is dropped also when a check fails.
    let checks = upgrade(pool.clone());
    let checked = tokio::task::LocalSet::new()
        .run_until(async { tokio::task::spawn_local(checks).await })
        .await;
    pool.close().await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE {name}")))
        .execute(&server)
        .await
        .unwrap();
    checked.unwrap();
}

/// A server from before the column goes on saving while the new one runs next to it.
async fn upgrade(pool: MySqlPool) {
    sqlx::raw_sql(
        "CREATE TABLE hub_notification_profiles (
            user_id bigint NOT NULL PRIMARY KEY,
            language varchar(8) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'en',
            updated_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP);
         INSERT INTO hub_notification_profiles (user_id, language) VALUES (1,'ar'),(2,'en');",
    )
    .execute(&pool)
    .await
    .unwrap();
    for _ in 0..2 {
        sqlx::raw_sql(MIGRATION).execute(&pool).await.unwrap();
    }
    let reader = |id| Person {
        service: Profiles::new(Arc::new(SqlxProfiles(pool.clone())), String::new()),
        pool: pool.clone(),
        id,
    };
    assert_eq!(
        reader(1).read().await,
        json!({"language": "ar", "chosen": false})
    );
    assert_eq!(
        reader(2).read().await,
        json!({"language": "en", "chosen": false})
    );
    let earlier_server = "INSERT INTO hub_notification_profiles (user_id, language) VALUES (?, ?) ON DUPLICATE KEY UPDATE language = VALUES(language)";
    for id in [2, 3] {
        sqlx::query(earlier_server)
            .bind(id)
            .bind("fr")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            reader(id).read().await,
            json!({"language": "fr", "chosen": false})
        );
    }
}
