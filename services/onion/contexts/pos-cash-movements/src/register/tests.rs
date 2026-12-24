use super::*;
use onion_platform::auth::PosLocationScope;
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
        infrastructure::record(&pool, draft, CurrencyAmount(1230), None, None)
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
    let balances = infrastructure::balances(&pool, 1, 2).await.unwrap();
    assert_eq!(balances.len(), 1);
    assert_eq!(balances[0].1 .0, 1230);
    assert!(infrastructure::balances(&pool, 2, 2)
        .await
        .unwrap()
        .is_empty());
    let movements = infrastructure::list(&pool, 1, 5, PosLocationScope::BusinessWide)
        .await
        .unwrap();
    assert_eq!(movements.len(), 1);
    assert_eq!(movements[0].pos_user_id, Some(10));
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
    sqlx::query("UPDATE pos_sessions SET status='open'")
        .execute(&pool)
        .await?;
    let swap = |session| {
        let leg = |kind: &str, code: &str| {
            let amount = CurrencyAmount(2000);
            let mut draft = domain::draft(
                Input {
                    branch_id: Some(2),
                    session_id: Some(session),
                    currency: Some(code.into()),
                    r#type: Some(kind.into()),
                    ..Default::default()
                },
                1,
                3,
                Actor {
                    employee: 7,
                    roster: Some(10),
                },
                amount,
                None,
            )
            .unwrap();
            draft.swap_key = Some("swap-001".into());
            (draft, amount)
        };
        infrastructure::swap(&pool, [leg("swap_out", "USD"), leg("swap_in", "EUR")], None)
    };
    assert!(matches!(swap(5).await, Err(Failure::Currency)));
    let persisted: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pos_cash_movements WHERE swap_key IS NOT NULL")
            .fetch_one(&pool)
            .await?;
    assert_eq!(persisted, 0);
    sqlx::query("INSERT INTO business_currencies VALUES(1,1,'EUR',NULL,1)")
        .execute(&pool)
        .await?;
    let ([out, incoming], duplicate) = swap(5).await.unwrap();
    assert!(!duplicate);
    assert_eq!(incoming.rate_flag.as_deref(), Some("no_server_rate"));
    history::swapped(&pool, &out, &incoming).await?;
    assert!(swap(5).await.unwrap().1);
    assert!(matches!(
        swap(6).await,
        Err(Failure::Missing("Register entry not found"))
    ));
    Ok(())
}
