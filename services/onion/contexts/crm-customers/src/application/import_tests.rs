use super::*;
use crate::infrastructure::SqlCustomers;
use sqlx::MySqlPool;

struct Tenant;
#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}

fn row(name: &str, email: &str) -> (CreateCustomerRequest, bool) {
    let customer = CreateCustomerRequest {
        first_name: name.into(),
        email: email.into(),
        tags: vec!["vip".into()],
        ..Default::default()
    };
    (customer, !name.ends_with("untagged"))
}

fn file() -> Vec<(CreateCustomerRequest, bool)> {
    let mut rows = vec![
        row("known", "Known@Example.invalid"),
        row("first", "same@example.invalid"),
        row("case repeat", "SAME@example.invalid"),
        row("accent", "zo\u{e9}@example.invalid"),
        row("accent repeat", "ZOE@example.invalid"),
        row("no email", ""),
        row("no email untagged", ""),
        row(&"n".repeat(300), "retry@example.invalid"),
        row("retried", "retry@example.invalid"),
        row("detailed", "detailed@example.invalid"),
    ];
    let detailed = &mut rows[9].0;
    detailed.last_name = "Doe".into();
    detailed.phone = "+961 1 234 567".into();
    detailed.date_of_birth = "2000-02-29".into();
    detailed.city = "Beirut".into();
    detailed.notes = "Prefers mornings".into();
    rows.extend((0..IMPORT_BATCH + 5).map(|n| row("many", &format!("many{n}@example.invalid"))));
    rows.push(row("late repeat", "many3@example.invalid"));
    rows
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_batched_import_stores_what_a_row_by_row_import_stores() -> sqlx::Result<()> {
    const BATCHED: i64 = 8_301;
    const SINGLE: i64 = 8_302;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clear = || {
        sqlx::query("DELETE FROM crm_customers WHERE business_id IN (?,?)")
            .bind(BATCHED)
            .bind(SINGLE)
            .execute(&pool)
    };
    let app = Customers {
        repo: Arc::new(SqlCustomers(pool.clone())),
        tenant: Arc::new(Tenant),
        backplane: Arc::new(Backplane::from_env().unwrap()),
    };
    let stored = |business: i64| {
        sqlx::query_as::<_, (String, String, String, String)>(
            "SELECT first_name,COALESCE(email,'-'),CONCAT_WS('|',last_name,phone,date_of_birth,city,notes),
             CONCAT_WS('|',owner_id,CAST(tags AS CHAR),COALESCE(CAST(consent AS CHAR),'-'),loyalty_tier,is_active)
             FROM crm_customers WHERE business_id=? ORDER BY id",
        )
        .bind(business)
        .fetch_all(&pool)
    };
    for dedupe in [true, false] {
        clear().await?;
        for business in [BATCHED, SINGLE] {
            let (known, tags) = row("existing", "known@example.invalid");
            app.repo.create(business, 7, known, tags, false).await?;
        }
        let batched = app.import(BATCHED, 7, file(), dedupe).await;
        let mut single = (0, 0);
        for item in file() {
            app.import_one(SINGLE, 7, item, dedupe, &mut single).await;
        }
        assert_eq!(batched, single);
        assert_eq!(batched.1, 1);
        let rows = stored(BATCHED).await?;
        assert_eq!(rows.len(), batched.0 + 1);
        assert_eq!(rows, stored(SINGLE).await?);
    }
    clear().await?;
    Ok(())
}
