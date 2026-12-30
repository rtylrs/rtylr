use crate::{
    domain::{CategoryError, Change, Error},
    infrastructure::Store,
    wire::CreateExpenseRequest,
};

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn expense_approval_and_till_protection() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/expenses").await?;
    let store = Store(pool.clone());
    let cat = store.insert(1, 7, "Travel", "").await.unwrap();
    assert_eq!(store.find(1, "travel").await?.unwrap().id, cat);
    assert!(store.find(2, "Travel").await?.is_none());
    let f = CreateExpenseRequest {
        description: "Taxi".into(),
        amount: 4.125,
        currency: "KWD".into(),
        expense_date: "2026-01-01".into(),
        category_id: Some(cat),
        ..Default::default()
    };
    let id = store.create(1, 7, &f).await.unwrap();
    assert!(matches!(
        store.remove_category(1, cat).await,
        Err(CategoryError::InUse)
    ));
    assert!(matches!(
        store.change(2, id, Change::Delete).await,
        Err(Error::Missing)
    ));
    let row = store.list(1, None, 50, 0).await?.remove(0);
    assert_eq!(row.amount, 4.125);
    assert_eq!(row.payment_method, "cash");
    assert_eq!(row.review_version, Some(0));
    assert!(row.original_amount.is_none());
    store
        .change(1, id, Change::Status("approved"))
        .await
        .unwrap();
    assert!(matches!(
        store.change(1, id, Change::Status("rejected")).await,
        Err(Error::Transition)
    ));
    assert!(matches!(
        store.change(1, id, Change::Update(&f)).await,
        Err(Error::Immutable)
    ));
    assert!(matches!(
        store.change(1, id, Change::Delete).await,
        Err(Error::Immutable)
    ));
    sqlx::query(
        "UPDATE finance_expenses SET source_type='pos_register_entry',source_id=4 WHERE id=?",
    )
    .bind(id)
    .execute(&pool)
    .await?;
    assert!(matches!(
        store.change(1, id, Change::Delete).await,
        Err(Error::Kept)
    ));
    assert!(matches!(
        store.change(1, id, Change::Status("rejected")).await,
        Err(Error::Reject)
    ));
    assert!(matches!(
        store.change(1, id, Change::Update(&f)).await,
        Err(Error::NeedsReview)
    ));
    use crate::{
        domain::review::{normalize, Failure},
        infrastructure::records::expense,
        wire::ReviewRegisterExpenseBody,
    };
    sqlx::raw_sql("CREATE TABLE businesses(id BIGINT PRIMARY KEY,currency VARCHAR(3));
        INSERT INTO businesses VALUES(1,'USD');
        CREATE TABLE pos_cash_movements(id BIGINT PRIMARY KEY,business_id BIGINT,branch_id BIGINT,terminal_id BIGINT,pos_user_id BIGINT,type TEXT,amount DECIMAL(19,3),currency VARCHAR(3),review_version INT,base_amount DECIMAL(19,3),base_currency VARCHAR(3),exchange_rate DECIMAL(24,10),category_id BIGINT,review_status TEXT,reviewed_by BIGINT,reviewed_at TIMESTAMP NULL);
        CREATE TABLE pos_audit_log(id BIGINT AUTO_INCREMENT PRIMARY KEY,business_id BIGINT,branch_id BIGINT,terminal_id BIGINT,employee_id BIGINT,recorded_by_user_id BIGINT,action TEXT,entity_type TEXT,entity_id BIGINT,details JSON,reason TEXT NOT NULL,before_state JSON,after_state JSON,history_key VARCHAR(191),corrects_id BIGINT,UNIQUE(business_id,history_key));
        UPDATE finance_expenses SET review_status='pending',original_currency='KWD',original_amount=amount WHERE source_id=4").execute(&pool).await?;
    let confirm = ReviewRegisterExpenseBody {
        review_version: Some(0),
        action: "confirm".into(),
        ..Default::default()
    };
    assert!(matches!(
        store.review(1, id, 7, "Sam", confirm.clone()).await,
        Err(Failure::Unvalued)
    ));
    let correction = normalize(ReviewRegisterExpenseBody {
        action: "correct".into(),
        review_version: Some(0),
        description: Some(" Fare ".into()),
        reason: Some("Receipt".into()),
        exchange_rate: Some("0.375".into()),
        ..Default::default()
    })
    .unwrap();
    let (a, b) = tokio::join!(
        store.review(1, id, 7, "Sam", correction.clone()),
        store.review(1, id, 7, "Sam", correction)
    );
    a.unwrap();
    b.unwrap();
    assert!(matches!(
        store.review(1, id, 7, "Sam", confirm).await,
        Err(Failure::Stale)
    ));
    let e = expense(&store.detail(1, id).await.unwrap())?;
    assert_eq!(e.review_version, Some(1));
    assert_eq!(e.amount, 11.);
    assert_eq!(e.original_amount, Some(4.125));
    store.sync(1, &e).await?;
    sqlx::query("INSERT INTO pos_cash_movements(id,business_id,branch_id,type,amount,currency,review_version) VALUES(4,1,8,'expense',4.125,'KWD',0)").execute(&pool).await?;
    store.sync(1, &e).await?;
    store.sync(1, &e).await?;
    assert_eq!(sqlx::query_as::<_,(i32,String,String)>("SELECT review_version,CAST(base_amount AS CHAR),CAST(amount AS CHAR) FROM pos_cash_movements WHERE id=4").fetch_one(&pool).await?,(1,"11.000".into(),"4.125".into()));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM pos_audit_log")
            .fetch_one(&pool)
            .await?,
        1
    );
    // A review that reaches the till after the cashier undid the entry leaves it undone.
    sqlx::query("UPDATE pos_cash_movements SET review_version=0,review_status='voided' WHERE id=4")
        .execute(&pool)
        .await?;
    store.sync(1, &e).await?;
    assert_eq!(
        sqlx::query_as::<_, (i32, String)>(
            "SELECT review_version,review_status FROM pos_cash_movements WHERE id=4"
        )
        .fetch_one(&pool)
        .await?,
        (1, "voided".into())
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn rate_bounds_prevent_oversized_expense_approvals() -> sqlx::Result<()> {
    use crate::{
        domain::review::{normalize, Failure},
        infrastructure::records::expense,
        wire::ReviewRegisterExpenseBody,
    };
    use sqlx::Row;
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_businesses LIKE businesses;
         ALTER TABLE test_businesses RENAME TO businesses;
         CREATE TEMPORARY TABLE test_expenses AS SELECT * FROM finance_expenses LIMIT 0;
         ALTER TABLE test_expenses RENAME TO finance_expenses;
         CREATE TEMPORARY TABLE test_outbox LIKE finance_outbox;
         ALTER TABLE test_outbox RENAME TO finance_outbox;
         CREATE TEMPORARY TABLE test_events LIKE finance_expense_review_events;
         ALTER TABLE test_events RENAME TO finance_expense_review_events;
         INSERT INTO businesses (id, owner_id, name, currency) VALUES (1,7,'Shop','USD'), (2,8,'Cafe','KWD');
         INSERT INTO finance_expenses
             (id, business_id, owner_id, description, expense_date, source_type, source_id, review_status,
              amount, currency, original_amount, original_currency)
         VALUES (10,1,7,'Taxi',CURRENT_DATE,'pos_register_entry',4,'pending',1000000,'LBP',1000000,'LBP')",
    )
    .execute(&pool)
    .await?;
    let store = Store(pool.clone());
    let correction = |rate: &str| {
        normalize(ReviewRegisterExpenseBody {
            action: "correct".into(),
            review_version: Some(0),
            description: Some("Taxi".into()),
            reason: Some("Receipt".into()),
            exchange_rate: Some(rate.into()),
            ..Default::default()
        })
        .unwrap()
    };
    assert!(matches!(
        store.review(2, 10, 8, "Sam", correction("89500")).await,
        Err(Failure::Missing)
    ));
    let result = store
        .review(1, 10, 7, "Kim", correction("0.00000001"))
        .await;
    let row = store.detail(1, 10).await.unwrap();
    let saved = expense(&row)?;
    assert_eq!(saved.status, "pending");
    assert_eq!(saved.review_status.as_deref(), Some("pending"));
    assert_eq!(saved.review_version, Some(0));
    assert_eq!(saved.currency, "LBP");
    assert_eq!(saved.exchange_rate, None);
    assert_eq!(row.try_get::<String, _>("exact_amount")?, "1000000.000");
    let events: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM finance_outbox WHERE business_id=1 AND subject_id=10",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(events, 0);
    assert!(matches!(result, Err(Failure::Rate)));
    store
        .review(1, 10, 7, "Kim", correction("89500"))
        .await
        .unwrap();
    let row = store.detail(1, 10).await.unwrap();
    assert_eq!(expense(&row)?.status, "approved");
    assert_eq!(row.try_get::<String, _>("exact_amount")?, "11.170");
    Ok(())
}
