use super::*;
use sqlx::mysql::MySqlPoolOptions;

async fn repository(tables: &[&str]) -> SqlxPayrollRepository {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for table in tables {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_copy LIKE {table}; ALTER TABLE test_copy RENAME TO {table};"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    SqlxPayrollRepository::new(pool)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn run_entries_are_saved_together_and_can_be_read_back() {
    let repository = repository(&["hr_payroll_runs", "hr_payroll_entries"]).await;
    let run = PayrollRunRecord {
        period_start: "2001-01-01".to_string(),
        period_end: "2001-01-31".to_string(),
        status: "approved".to_string(),
        created_by: 9,
        total_gross_cents: 1_050,
        total_net_cents: 1_050,
        ..Default::default()
    };
    let entries: Vec<_> = (1..=INSERT_CHUNK_ROWS as i64 + 1)
        .map(|employee_id| PayrollEntryRecord {
            employee_id,
            hours_worked: 1.5,
            base_pay_cents: employee_id,
            net_pay_cents: employee_id,
            ..Default::default()
        })
        .collect();
    let (run, saved) = repository
        .create_payroll_run_with_entries(71, run, entries.clone())
        .await
        .unwrap();
    let stored = repository.list_payroll_entries(71, run.id).await.unwrap();
    assert_eq!(stored.len(), entries.len());
    for (saved, stored) in saved.iter().zip(&stored) {
        assert_eq!(saved.id, stored.id);
        assert_eq!(saved.employee_id, stored.employee_id);
        assert_eq!(stored.base_pay_cents, stored.employee_id);
        assert_eq!(stored.hours_worked, 1.5);
        assert_eq!(saved.payroll_run_id, run.id);
    }
    assert!(matches!(
        repository
            .create_payroll_run_with_entries(71, run.clone(), entries)
            .await,
        Err(PayrollError::PayrollRunAlreadyExists)
    ));

    let (empty_run, empty) = repository
        .create_payroll_run_with_entries(
            71,
            PayrollRunRecord {
                period_start: "2001-02-01".to_string(),
                period_end: "2001-02-28".to_string(),
                ..run.clone()
            },
            Vec::new(),
        )
        .await
        .unwrap();
    assert!(empty.is_empty());
    let by_run = repository
        .list_payroll_entries_by_run(71, &[run.id, run.id + 1])
        .await
        .unwrap();
    assert_eq!(by_run.len(), 1);
    assert!(by_run[&run.id]
        .iter()
        .map(|entry| (entry.id, entry.employee_id))
        .eq(stored.iter().map(|entry| (entry.id, entry.employee_id))));
    assert!(repository
        .list_payroll_entries_by_run(72, &[run.id])
        .await
        .unwrap()
        .is_empty());
    let counts = |business, runs: Vec<i64>| {
        let repository = &repository;
        async move {
            repository
                .count_payroll_entries_by_run(business, &runs)
                .await
                .unwrap()
        }
    };
    let counted = counts(71, vec![run.id, empty_run.id]).await;
    assert_eq!(counted.len(), 2);
    assert_eq!(counted[&run.id], stored.len() as i64);
    assert_eq!(counted[&empty_run.id], 0);
    assert!(counts(72, vec![run.id]).await.is_empty());
    assert!(counts(71, vec![]).await.is_empty());

    let page = |limit, offset| repository.list_payroll_runs(71, limit, offset);
    assert_eq!(page(10, 0).await.unwrap().1, 2);
    assert_eq!(page(1, 0).await.unwrap().1, 2);
    assert_eq!(page(10, 5).await.unwrap().1, 2);
    assert_eq!(page(1, 1).await.unwrap().0[0].id, run.id);
    let (runs, total) = repository
        .list_payroll_runs_for_employee(71, 1, 10, 0)
        .await
        .unwrap();
    assert_eq!((runs[0].id, total), (run.id, 1));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn payroll_covers_everyone_in_a_large_business() {
    let repository = repository(&["hr_employees", "hr_shifts", "hr_payroll_records"]).await;
    let mut staff = QueryBuilder::<MySql>::new(
        "INSERT INTO hr_employees (owner_id, business_id, first_name, last_name, email, status) ",
    );
    staff.push_values(0..5_002, |mut row, n| {
        row.push("71, 71, 'A', 'B'")
            .push_bind(format!("{n}@example.test"))
            .push("'active'");
    });
    staff.build().execute(&repository.pool).await.unwrap();
    let mut shifts = QueryBuilder::<MySql>::new(
        "INSERT INTO hr_shifts (owner_id, business_id, staff_id, date, start_time, end_time, status, hours_worked) ",
    );
    shifts.push_values(1..=201, |mut row, staff_id| {
        row.push("71, 71")
            .push_bind(staff_id)
            .push("'2001-01-05', '09:00', '17:00', 'completed', 8");
    });
    shifts.build().execute(&repository.pool).await.unwrap();
    assert_eq!(
        repository.list_employee_pay_info(71).await.unwrap().len(),
        5_002
    );
    let day = |day| NaiveDate::from_ymd_opt(2001, 1, day).unwrap();
    let worked = repository
        .get_completed_shifts_for_period(71, day(1), day(31))
        .await
        .unwrap();
    assert_eq!(worked.len(), 201);
    let records: Vec<_> = worked
        .iter()
        .map(|summary| PayrollRecordInput {
            staff_id: summary.staff_id,
            period_start: day(1),
            period_end: day(31),
            period_label: "Jan 2001".to_string(),
            regular_hours: summary.total_hours,
            ..Default::default()
        })
        .collect();
    assert_eq!(
        repository.create_payroll_records(71, &records).await,
        Ok(201)
    );
    let listed = repository.list_payroll_records(71, "Jan 2001").await;
    assert_eq!(listed.unwrap().len(), 201);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn rerunning_payroll_replaces_the_period_or_changes_nothing() {
    let repository = repository(&["hr_payroll_records"]).await;
    let record = |staff_id, net_pay| PayrollRecordInput {
        staff_id,
        period_start: NaiveDate::from_ymd_opt(2001, 1, 1).unwrap(),
        period_end: NaiveDate::from_ymd_opt(2001, 1, 31).unwrap(),
        period_label: "Jan 2001".to_string(),
        regular_hours: 7.25,
        net_pay,
        ..Default::default()
    };
    let saved = || async {
        repository
            .list_payroll_records(71, "Jan 2001")
            .await
            .unwrap()
            .into_iter()
            .map(|record| (record.staff_id, record.regular_hours, record.net_pay))
            .collect::<Vec<_>>()
    };
    let first = [record(1, 10.0), record(2, 20.5)];
    assert_eq!(repository.create_payroll_records(71, &first).await, Ok(2));
    assert_eq!(saved().await, [(1, 7.25, 10.0), (2, 7.25, 20.5)]);
    let again = [record(2, 30.0), record(3, 40.0)];
    assert_eq!(repository.create_payroll_records(71, &again).await, Ok(2));
    assert_eq!(saved().await, [(2, 7.25, 30.0), (3, 7.25, 40.0)]);
    let duplicated = [record(4, 1.0), record(4, 1.0)];
    assert!(matches!(
        repository.create_payroll_records(71, &duplicated).await,
        Err(PayrollError::PeriodConflict)
    ));
    assert_eq!(saved().await, [(2, 7.25, 30.0), (3, 7.25, 40.0)]);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn exporting_payroll_sets_up_missing_accounts_once() {
    const BUSINESS: i64 = 8813;
    let pool = MySqlPoolOptions::new()
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id = l.entry_id \
         WHERE e.business_id = 8813; \
         DELETE FROM finance_journal_entries WHERE business_id = 8813; \
         DELETE FROM finance_payroll_account_mappings WHERE business_id = 8813; \
         DELETE FROM finance_accounts WHERE business_id = 8813; \
         INSERT INTO finance_accounts (owner_id, business_id, name, code, type) VALUES \
         (8813, 8813, 'Payroll Payable', '2500', 'liability'), (8813, 8813, 'Fuel', '6100', 'expense');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxPayrollRepository::new(pool.clone());
    let post = |run_id, total_net| {
        let repository = repository.clone();
        async move {
            let entry = PayrollJournalEntry {
                owner_id: BUSINESS,
                business_id: BUSINESS,
                run_id,
                period_start: "2001-01-01".to_string(),
                period_end: "2001-01-31".to_string(),
                total_gross: 100.0,
                total_net,
            };
            repository.post_payroll_journal(entry).await
        }
    };
    let mut exports = tokio::task::JoinSet::new();
    for run_id in 1..=8 {
        exports.spawn(post(run_id, 80.0));
    }
    while let Some(posted) = exports.join_next().await {
        posted.unwrap().unwrap();
    }
    // An account that already has the name is used, and a code in use is not given out twice.
    let accounts: Vec<(String, Option<String>, String, String)> = sqlx::query_as(
        "SELECT a.name, a.code, CAST(CAST(SUM(l.debit) AS SIGNED) AS CHAR), CAST(CAST(SUM(l.credit) AS SIGNED) AS CHAR) \
         FROM finance_accounts a JOIN finance_journal_lines l ON l.account_id = a.id \
         WHERE a.business_id = 8813 GROUP BY a.id, a.name, a.code ORDER BY a.name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let row = |name: &str, code: Option<&str>, debit: &str, credit: &str| {
        (
            name.into(),
            code.map(Into::into),
            debit.into(),
            credit.into(),
        )
    };
    assert_eq!(
        accounts,
        [
            row("Payroll Deductions Payable", Some("2110"), "0", "160"),
            row("Payroll Expense", None, "800", "0"),
            row("Payroll Payable", Some("2500"), "0", "640"),
        ]
    );
    // Posting a run again changes nothing.
    post(1, 80.0).await.unwrap();
    let entries: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM finance_journal_entries WHERE business_id = 8813")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(entries, 8);

    assert!(matches!(
        post(9, 0.0).await,
        Err(PayrollError::PayrollNothingToPost)
    ));
    // Someone turned the account off on purpose, so do not quietly pick another.
    sqlx::query("UPDATE finance_accounts SET is_active = FALSE WHERE business_id = 8813 AND name = 'Payroll Expense'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        post(10, 80.0).await,
        Err(PayrollError::PayrollAccountUnavailable)
    ));
}
