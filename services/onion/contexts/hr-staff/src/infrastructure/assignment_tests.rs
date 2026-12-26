use super::read_assignments;
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn profile_uses_staff_for_training_and_linked_employee_for_active_benefits() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO hr_staff
            (id, owner_id, business_id, employee_id, first_name, last_name, email, role, start_date)
         VALUES (98101, 98100, 98100, 98102, 'Jo', 'Test', 'jo@example.test', 'staff', '2026-01-01');
         INSERT INTO hr_training_courses (id, owner_id, business_id, name)
         VALUES (98103, 98100, 98100, 'Safety'), (98104, 98110, 98110, 'Other');
         INSERT INTO hr_training_progress (course_id, staff_id)
         VALUES (98103, 98101), (98104, 98101);
         INSERT INTO hr_benefit_plans (id, owner_id, business_id, name)
         VALUES (98105, 98100, 98100, 'Dental'), (98106, 98100, 98100, 'Cancelled'),
                (98107, 98110, 98110, 'Other'), (98108, 98100, 98100, 'Different employee');
         INSERT INTO hr_benefit_enrollments (owner_id, business_id, employee_id, plan_id, status)
         VALUES (98100, 98100, 98102, 98105, 'active'), (98100, 98100, 98102, 98106, 'cancelled'),
                (98110, 98110, 98102, 98107, 'active'), (98100, 98100, 98101, 98108, 'active');",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let (courses, benefits) = read_assignments(&mut tx, 98100, 98101).await.unwrap();
    assert_eq!(courses, ["Safety"]);
    assert_eq!(benefits, ["Dental"]);
    let other = read_assignments(&mut tx, 98110, 98101).await.unwrap();
    assert_eq!(other, (vec![], vec![]));
}
