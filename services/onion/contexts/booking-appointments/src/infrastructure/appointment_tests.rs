use super::*;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn saved_appointments_can_be_read_back_and_block_their_time() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for table in [
        "booking_appointments",
        "booking_schedule_locks",
        "booking_outbox",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_copy LIKE {table}; ALTER TABLE test_copy RENAME TO {table};"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    let repository = SqlxAppointmentRepository::new(pool);
    let slot = |staff_id, start: &str, end: &str| AppointmentInput {
        staff_id,
        customer_name: "Ann".to_string(),
        start_time: format!("2001-05-10T{start}:00Z"),
        end_time: format!("2001-05-10T{end}:00Z"),
        ..Default::default()
    };
    let id = repository
        .create(71, &slot(5, "09:00", "12:00"))
        .await
        .unwrap();
    let found = repository.get_by_id(71, id).await.unwrap();
    assert_eq!(found.customer_name, "Ann");
    assert!(found.created_at.is_some() && found.updated_at.is_some());
    assert_eq!(repository.list(71).await.unwrap().len(), 1);

    // A long appointment still blocks a short one that starts well after it does.
    for (start, end) in [("11:30", "11:45"), ("08:00", "09:01"), ("08:00", "13:00")] {
        let taken = repository.create(71, &slot(5, start, end)).await;
        assert_eq!(taken, Err(AppointmentError::TimeSlotUnavailable));
    }
    for input in [
        slot(5, "12:00", "12:30"),
        slot(5, "08:30", "09:00"),
        slot(6, "10:00", "10:30"),
    ] {
        repository.create(71, &input).await.unwrap();
    }
    repository
        .create(72, &slot(5, "10:00", "10:30"))
        .await
        .unwrap();
    repository
        .update(71, id, &slot(5, "09:00", "11:00"))
        .await
        .unwrap();
    assert_eq!(repository.list(71).await.unwrap().len(), 4);
}
