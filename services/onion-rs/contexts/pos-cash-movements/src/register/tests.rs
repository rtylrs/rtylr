use super::*;
use onion_pos_orders::application::resume::Actor;

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn replay_keeps_one_drawer_entry_history_and_finance_fact() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/tills").await?;
    sqlx::raw_sql(include_str!("fixtures.sql"))
        .execute(&pool)
        .await?;
    let record = |location, device| {
        let draft = domain::draft(
            Input {
                branch_id: Some(location),
                session_id: Some(5),
                r#type: Some("drop".into()),
                client_entry_id: Some("test-001".into()),
                ..Default::default()
            },
            1,
            device,
            Actor {
                employee: 7,
                roster: Some(10),
            },
            CurrencyAmount(1230),
            None,
        )
        .unwrap();
        infrastructure::record(&pool, draft, CurrencyAmount(1230), None)
    };
    assert!(matches!(
        record(2, 7).await,
        Err(Failure::Missing("Session not found"))
    ));
    let (a, b) = tokio::join!(record(2, 3), record(2, 3));
    let (one, first) = a.unwrap();
    let (two, second) = b.unwrap();
    assert_eq!(one.id, two.id);
    assert_ne!(first, second);
    assert_eq!(one.exchange_rate.as_deref(), Some("1"));
    assert_eq!(one.base_amount, Some(1.23));
    history::record(&pool, &one).await?;
    history::record(&pool, &two).await?;
    assert!(matches!(
        record(4, 3).await,
        Err(Failure::Missing("Register entry not found"))
    ));
    sqlx::query("UPDATE pos_sessions SET status='closed'")
        .execute(&pool)
        .await?;
    assert!(record(2, 3).await.unwrap().1);
    let counts:(i64,i64,i64)=sqlx::query_as("SELECT (SELECT COUNT(*) FROM pos_cash_movements),(SELECT COUNT(*) FROM pos_outbox),(SELECT COUNT(*) FROM pos_audit_log WHERE employee_id=7 AND recorded_by_user_id=3)").fetch_one(&pool).await?;
    assert_eq!(counts, (1, 1, 1));
    Ok(())
}
