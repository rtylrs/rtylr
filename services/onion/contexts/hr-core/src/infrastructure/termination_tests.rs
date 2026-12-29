use std::sync::Arc;

use onion_platform::auth::AuthUser;
use onion_platform::authorization::EffectiveAccess;
use onion_platform::tenant::TenantResolver;
use sqlx::MySqlPool;

use super::SqlxCoreRepository;
use crate::application::CoreService;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn ending_employment_cancels_access_not_accepted_yet() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let insert = |sql: String| {
        let pool = pool.clone();
        async move {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap()
                .last_insert_id() as i64
        }
    };
    let mut users = Vec::new();
    for _ in 0..2 {
        let email = uuid::Uuid::new_v4();
        let user = insert(format!(
            "INSERT INTO users (email, password_hash) VALUES ('{email}@example.invalid', '')"
        ));
        users.push(user.await);
    }
    let (user, owner) = (users[0], users[1]);
    let mut businesses = Vec::new();
    for name in ["Leaving", "Staying"] {
        let business = insert(format!(
            "INSERT INTO businesses (name, owner_id) VALUES ('{name} {user}', {owner})"
        ))
        .await;
        for sql in [
            "INSERT INTO authorization_business_members (business_id, user_id, status) \
             VALUES ({business}, {user}, 'pending')",
            "INSERT INTO authorization_license_assignments (business_id, user_id, app_id, status) \
             VALUES ({business}, {user}, 'crm', 'active'), ({business}, {user}, 'finance', 'pending')",
            "INSERT INTO authorization_role_assignments (business_id, user_id, app_id, role_id, status) \
             SELECT {business}, {user}, app_id, id, IF(app_id = 'crm', 'active', 'pending') \
             FROM authorization_roles \
             WHERE business_id = 0 AND role_key IN ('crm.manager', 'finance.manager')",
        ] {
            insert(
                sql.replace("{business}", &business.to_string())
                    .replace("{user}", &user.to_string()),
            )
            .await;
        }
        businesses.push(business);
    }
    let business = businesses[0];
    let employee = insert(format!(
        "INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status) \
         VALUES ({business}, {business}, {user}, 'Leaving', '', '', 'active')"
    ))
    .await;
    let owner = AuthUser {
        user_id: owner,
        business_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    CoreService::new(
        Arc::new(SqlxCoreRepository::new(pool.clone())),
        Arc::new(TestTenant),
    )
    .deactivate_employee_for_writer(&owner, business, employee)
    .await
    .unwrap();

    for (business, expected) in [(businesses[0], 0), (businesses[1], 4)] {
        let held: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM authorization_license_assignments \
                     WHERE business_id = ? AND user_id = ? AND status <> 'revoked') \
                  + (SELECT COUNT(*) FROM authorization_role_assignments \
                     WHERE business_id = ? AND user_id = ? AND status <> 'revoked')",
        )
        .bind(business)
        .bind(user)
        .bind(business)
        .bind(user)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(held, expected);
    }
}
