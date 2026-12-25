use sqlx::{ConnectOptions, Executor, MySqlPool};
use std::time::Duration;
use tokio::{process::Command, time::timeout};

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL and CREATE DATABASE, LOCK TABLES"]
async fn repair_skips_busy_drawers_and_times_out_on_a_blocked_scan() -> sqlx::Result<()> {
    let admin = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let id: u64 = sqlx::query_scalar("SELECT UUID_SHORT()")
        .fetch_one(&admin)
        .await?;
    let schema = format!("repair_test_{id}");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {schema}")))
        .execute(&admin)
        .await?;
    let result = tokio::spawn(block_repair(admin.clone(), schema.clone())).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE {schema}")))
        .execute(&admin)
        .await?;
    result.unwrap()
}

async fn block_repair(admin: MySqlPool, schema: String) -> sqlx::Result<()> {
    for table in ["pos_sessions", "pos_session_close_counts", "pos_audit_log"] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TABLE {schema}.{table} LIKE {table}"
        )))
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
    // A table lock stalls the initial scan independently of per-count locking.
    let mut gate = pool.acquire().await?;
    gate.close_on_drop();
    gate.execute("LOCK TABLES pos_session_close_counts WRITE")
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
    gate.execute("UNLOCK TABLES").await?;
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
    observer.close().await?;
    skip_locked_drawers(&pool).await
}

async fn skip_locked_drawers(pool: &MySqlPool) -> sqlx::Result<()> {
    use onion_pos_sessions::infrastructure::repair_due_history;
    sqlx::raw_sql(
        "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status)
         VALUES (2,7,1,7,4,'closed'),(3,8,2,8,5,'closed');
         INSERT INTO pos_session_close_counts
          (business_id,session_id,currency,expected,history_actor_id,history_branch_id,history_due_at)
         VALUES (1,2,'EUR',6,7,4,NOW()),(2,3,'EUR',7,8,5,NOW())"
    ).execute(pool).await?;
    let mut gate = pool.begin().await?;
    sqlx::query(
        "SELECT id FROM pos_session_close_counts WHERE business_id=1 AND session_id=1 FOR UPDATE",
    )
    .fetch_one(&mut *gate)
    .await?;
    sqlx::query("SELECT id FROM pos_sessions WHERE business_id=1 AND id=2 FOR UPDATE")
        .fetch_one(&mut *gate)
        .await?;
    let mut conn = pool.acquire().await?;
    timeout(Duration::from_secs(3), repair_due_history(&mut conn))
        .await
        .expect("busy drawers blocked the next business")
        .unwrap();
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_session_close_counts
         WHERE business_id=1 AND session_id IN (1,2) AND history_due_at <= NOW()",
    )
    .fetch_one(&mut *conn)
    .await?;
    assert_eq!(pending, 2);
    let events: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT business_id,session_id FROM pos_audit_log WHERE business_id IN (1,2) LIMIT 4",
    )
    .fetch_all(&mut *conn)
    .await?;
    assert_eq!(events, [(2, 3)]);
    gate.rollback().await?;
    for _ in 0..2 {
        repair_due_history(&mut conn).await.unwrap();
    }
    let delivered: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT h.business_id,h.session_id FROM pos_audit_log h
         JOIN pos_session_close_counts c ON c.business_id=h.business_id AND c.session_id=h.session_id
         WHERE h.business_id IN (1,2) AND c.history_due_at IS NULL ORDER BY h.session_id LIMIT 4",
    ).fetch_all(&mut *conn).await?;
    assert_eq!(delivered, [(1, 1), (1, 2), (2, 3)]);
    Ok(())
}
