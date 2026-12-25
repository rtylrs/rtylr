use super::*;
use crate::infrastructure::SqlxMemberLocationRepository;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, APP_POS};
use onion_platform::tenant::TenantResolver;

struct SameBusiness;

#[async_trait::async_trait]
impl TenantResolver for SameBusiness {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

const CASHIER: &[&str] = &["pos:orders:view", "pos:orders:create"];

fn person(user_id: i64, business_id: i64, owner: bool, admin: bool, grants: &[&str]) -> AuthUser {
    AuthUser {
        user_id,
        business_id,
        effective_access: Some(EffectiveAccess {
            is_owner: owner,
            is_admin: admin,
            apps: vec![EffectiveAppAccess {
                app_id: APP_POS.into(),
                licensed: true,
                has_access: true,
                permissions: grants.iter().map(|grant| grant.to_string()).collect(),
                permission_scopes: grants
                    .iter()
                    .map(|grant| (grant.to_string(), vec![]))
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_till_location_list_follows_the_members_assignment() -> sqlx::Result<()> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    for table in ["pos_locations", "pos_member_locations"] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE fixture LIKE {table}; ALTER TABLE fixture RENAME TO {table};"
        )))
        .execute(&pool)
        .await?;
    }
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name) VALUES
           (4,1,1,'Mar Mikhael'),(5,1,1,'Hamra'),(6,1,1,'Dekwaneh'),(9,30,2,'Elsewhere');
         INSERT INTO pos_member_locations(business_id,user_id,location_id) VALUES
           (1,7,4),(1,8,4),(1,8,5),(2,12,9),(1,12,5),(2,16,9)",
    )
    .execute(&pool)
    .await?;
    let service = Arc::new(MemberLocationsService::new(
        Arc::new(SqlxMemberLocationRepository::new(pool)),
        Arc::new(SameBusiness),
    ));
    let names = |user: AuthUser| {
        let service = service.clone();
        async move {
            let response = get_my_locations(State(service), Extension(user)).await;
            assert_eq!(response.status(), StatusCode::OK);
            let body = axum::body::to_bytes(response.into_body(), 1 << 20)
                .await
                .unwrap();
            let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
            payload["locations"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|location| location["name"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        }
    };
    let every = ["Dekwaneh", "Hamra", "Mar Mikhael"];
    assert_eq!(names(person(1, 1, true, false, &[])).await, every);
    assert_eq!(names(person(2, 1, false, true, &[])).await, every);
    let pos_admin = person(
        10,
        1,
        false,
        false,
        &[CASHIER, &["pos:employees:manage"]].concat(),
    );
    assert_eq!(names(pos_admin).await, every);
    assert_eq!(
        names(person(7, 1, false, false, CASHIER)).await,
        ["Mar Mikhael"]
    );
    assert_eq!(
        names(person(8, 1, false, false, CASHIER)).await,
        ["Hamra", "Mar Mikhael"]
    );
    assert!(names(person(9, 1, false, false, &["pos:products:view"]))
        .await
        .is_empty());
    let mut no_pos = person(9, 1, false, false, &[]);
    no_pos.effective_access.as_mut().unwrap().apps.clear();
    assert!(names(no_pos).await.is_empty());
    // No assignment in business 1 yet: every location there until assignments are backfilled.
    assert_eq!(names(person(16, 1, false, false, CASHIER)).await, every);
    assert_eq!(
        names(person(12, 2, false, false, CASHIER)).await,
        ["Elsewhere"]
    );
    Ok(())
}
