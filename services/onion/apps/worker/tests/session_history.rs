use sqlx::{ConnectOptions, MySqlPool};
use std::time::Duration;
use tokio::{process::Command, time::timeout};

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL and CREATE DATABASE"]
async fn timed_out_repair_returns_while_the_count_is_locked() -> sqlx::Result<()> {
    let admin = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let id: u64 = sqlx::query_scalar("SELECT UUID_SHORT()")
        .fetch_one(&admin)
        .await?;
    let schema = format!("repair_test_{id}");
    sqlx::raw_sql(&format!("CREATE DATABASE {schema}"))
        .execute(&admin)
        .await?;
    let result = tokio::spawn(block_repair(admin.clone(), schema.clone())).await;
    sqlx::raw_sql(&format!("DROP DATABASE {schema}"))
        .execute(&admin)
        .await?;
    result.unwrap()
}

async fn block_repair(admin: MySqlPool, schema: String) -> sqlx::Result<()> {
    for table in ["pos_sessions", "pos_session_close_counts", "pos_audit_log"] {
        sqlx::raw_sql(&format!("CREATE TABLE {schema}.{table} LIKE {table}"))
            .execute(&admin)
            .await?;
    }
    let options = admin.connect_options().as_ref().clone().database(&schema);
    let pool = MySqlPool::connect_with(options.clone()).await?;
    sqlx::raw_sql(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
         VALUES (1,7,1,7,4,'closed');
         INSERT INTO pos_session_close_counts
          (business_id,session_id,currency,expected,history_actor_id,history_branch_id,history_due_at)
         VALUES (1,1,'EUR',5,7,4,NOW())"
    ).execute(&pool).await?;
    let mut gate = pool.begin().await?;
    sqlx::query(
        "SELECT id FROM pos_session_close_counts WHERE business_id=1 AND session_id=1 FOR UPDATE",
    )
    .fetch_one(&mut *gate)
    .await?;
    let mut worker = Command::new(env!("CARGO_BIN_EXE_onion-worker"));
    worker
        .env_clear()
        .current_dir(std::env::temp_dir())
        .env("DATABASE_URL", options.to_url_lossy().as_str())
        .env("JWT_SECRET", &schema)
        .env("RUN_JOB", "pos.sessions.repair_history")
        .env("JOB_TIMEOUT", "1")
        .kill_on_drop(true);
    let output = timeout(Duration::from_secs(5), worker.output())
        .await
        .expect("repair waited for the blocked query after timeout")
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("pos.sessions.repair_history timed out")
    );
    gate.rollback().await?;
    let mut observer = pool.acquire().await?;
    observer.close_on_drop();
    let free: i64 =
        sqlx::query_scalar("SELECT GET_LOCK('onion.job.pos.sessions.repair_history',5)")
            .fetch_one(&mut *observer)
            .await?;
    assert_eq!(free, 1);
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_session_close_counts
         WHERE business_id=1 AND session_id=1 AND history_due_at IS NOT NULL",
    )
    .fetch_one(&mut *observer)
    .await?;
    assert_eq!(pending, 1);
    Ok(())
}
