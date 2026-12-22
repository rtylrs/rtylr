use super::*;
use crate::infrastructure::SqlxTimeRepository;
use sqlx::mysql::MySqlPoolOptions;

struct TestTenant;

#[async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

fn timesheet(id: i64, employee_id: i64, period_start: &str, period_end: &str) -> TimesheetRecord {
    TimesheetRecord {
        id,
        employee_id,
        period_start: period_start.to_string(),
        period_end: period_end.to_string(),
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn entries_and_invoicing_are_batched_without_crossing_timesheets_or_businesses() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_entries LIKE hr_time_entries;
         INSERT INTO test_entries (id,owner_id,business_id,employee_id,timesheet_id,date,duration_minutes,
                                   is_billable,status,billable_invoice_id,created_at)
         VALUES (1,7,71,1,NULL,'2001-01-01',10,1,'approved',NULL,'2001-01-01'),
                (2,7,71,1,11,'2001-01-07',10,1,'approved',NULL,'2001-01-01'),
                (3,7,71,1,12,'2001-01-07',10,1,'approved',5,'2001-01-02'),
                (4,7,71,1,NULL,'2001-01-08',10,0,'approved',NULL,'2001-01-01'),
                (5,7,71,1,0,'2001-01-07',10,1,'draft',NULL,'2001-01-03'),
                (6,7,71,2,NULL,'2001-01-03',10,1,'approved',NULL,'2001-01-01'),
                (7,7,72,1,NULL,'2001-01-03',10,1,'approved',NULL,'2001-01-01'),
                (8,7,71,1,NULL,'2001-01-15',10,1,'approved',NULL,'2001-01-01');
         ALTER TABLE test_entries RENAME TO hr_time_entries;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxTimeRepository::new(pool.clone());
    let service = TimeService::new(Arc::new(repository.clone()), Arc::new(TestTenant));
    let timesheets = [
        timesheet(11, 1, "2001-01-01", "2001-01-07"),
        // Overlaps the first timesheet, so unassigned entries appear under both.
        timesheet(12, 1, "2001-01-05", "2001-01-08"),
        timesheet(13, 2, "2001-01-01", "2001-01-07"),
        timesheet(14, 3, "2001-01-01", "2001-01-07"),
    ];
    let entries = service
        .list_timesheet_entries(71, &timesheets)
        .await
        .unwrap();
    let ids: Vec<Vec<i64>> = entries
        .iter()
        .map(|entries| entries.iter().map(|entry| entry.id).collect())
        .collect();
    assert_eq!(ids, [vec![5, 2, 1], vec![4, 5, 3], vec![6], vec![]]);
    assert!(service
        .list_timesheet_entries(71, &[])
        .await
        .unwrap()
        .is_empty());

    for (limit, offset, page, total) in [(4, 0, 4, 7), (4, 4, 3, 7), (7, 0, 7, 7), (4, 8, 0, 7)] {
        let (items, counted) = repository
            .list_time_entries(
                71,
                &ListTimeEntriesParams {
                    limit,
                    offset,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!((items.len(), counted), (page, total), "{limit}/{offset}");
    }

    let requested = [1, 2, 3, 4, 5, 7, 1];
    assert_eq!(
        repository
            .mark_entries_invoiced(71, 9, &requested)
            .await
            .unwrap(),
        2
    );
    let invoiced: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT id, billable_invoice_id FROM hr_time_entries \
         WHERE billable_invoice_id IS NOT NULL ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(invoiced, [(1, 9), (2, 9), (3, 5)]);
}
