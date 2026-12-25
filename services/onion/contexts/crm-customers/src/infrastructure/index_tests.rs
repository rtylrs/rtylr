//! The CRM dashboard and lead filters must not read every row to show a few.
use super::SqlCustomers;
use crate::application::Repository;
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

async fn rows_read(db: &MySqlPool) -> u64 {
    sqlx::query_as::<_, (String, String)>("SHOW SESSION STATUS LIKE 'Handler_read%'")
        .fetch_all(db)
        .await
        .unwrap()
        .iter()
        .map(|(_, count)| count.parse::<u64>().unwrap())
        .sum()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn dashboard_and_lead_filters_are_answered_from_indexes() {
    // One connection, because MySQL counts the rows read by each connection.
    let db = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let clean = "DELETE FROM crm_customers WHERE business_id=8821; DELETE FROM crm_leads WHERE business_id=8821;";
    sqlx::raw_sql(clean).execute(&db).await.unwrap();
    // 4,000 customers, a tenth of them inactive, a quarter of them with points and five new.
    sqlx::raw_sql(
        "SET SESSION cte_max_recursion_depth=10000;
         INSERT INTO crm_customers(owner_id,business_id,first_name,is_active,total_spent,loyalty_points,created_at)
            WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<3999)
            SELECT 1,8821,CONCAT('C',i),i%10<>0,i,IF(i%4=1,5,0),IF(i<5,UTC_TIMESTAMP(),'2020-01-01') FROM n;
         INSERT INTO crm_leads(owner_id,business_id,company_name,source,country)
            WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<3999)
            SELECT 1,8821,CONCAT('L',i),ELT(1+i%3,'','web','event'),IF(i%2,'LB',NULL) FROM n;
         ANALYZE TABLE crm_customers,crm_leads;",
    )
    .execute(&db)
    .await
    .unwrap();

    let repository = SqlCustomers(db.clone());
    let start = rows_read(&db).await;
    let dashboard = repository.dashboard(8821).await.unwrap();
    let read = rows_read(&db).await - start;
    assert_eq!(
        (
            dashboard.total_customers,
            dashboard.new_this_month,
            dashboard.active_loyalty_members
        ),
        (3_600, 5, 1_000)
    );
    let top: Vec<_> = dashboard
        .top_customers
        .iter()
        .map(|customer| customer.total_spent)
        .collect();
    assert_eq!(
        top,
        [3999, 3998, 3997, 3996, 3995, 3994, 3993, 3992, 3991, 3989].map(f64::from)
    );
    // The two counts read 4,600 index entries. Reading every customer twice would be 8,000.
    assert!(read < 5_000, "the dashboard read {read} rows");

    for (column, expected) in [("source", vec!["event", "web"]), ("country", vec!["LB"])] {
        let plan: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "EXPLAIN FORMAT=JSON SELECT DISTINCT {column} FROM crm_leads WHERE business_id=8821 AND {column}<>'' ORDER BY {column} LIMIT 500"
        )))
        .fetch_one(&db)
        .await
        .unwrap();
        assert!(
            plan.contains(&format!("idx_crm_leads_biz_{column}")),
            "{plan}"
        );
        let values: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT DISTINCT {column} FROM crm_leads WHERE business_id=8821 AND {column}<>'' ORDER BY {column} LIMIT 500"
        )))
        .fetch_all(&db)
        .await
        .unwrap();
        assert_eq!(values, expected);
    }
    sqlx::raw_sql(clean).execute(&db).await.unwrap();
}
