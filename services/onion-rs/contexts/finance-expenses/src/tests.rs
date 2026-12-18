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
    let row = store.list(1, 50, 0).await?.remove(0);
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
    Ok(())
}
