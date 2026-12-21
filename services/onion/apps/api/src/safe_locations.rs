use onion_pos_access::application::MemberLocationsService;
use onion_pos_cash_movements::register::SafeLocations;
use std::sync::Arc;

pub(super) struct Locations(pub Arc<MemberLocationsService>);

#[async_trait::async_trait]
impl SafeLocations for Locations {
    async fn location_belongs_to_business(
        &self,
        business: i64,
        location: i64,
    ) -> Result<bool, String> {
        self.0
            .location_belongs_to_business(business, location)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use onion_platform::tenant::TenantResolver;
    use onion_pos_access::infrastructure::SqlxMemberLocationRepository;
    use sqlx::mysql::MySqlPoolOptions;

    struct Tenant;
    #[async_trait::async_trait]
    impl TenantResolver for Tenant {
        async fn resolve_business_id(&self, _: i64, _: i64) -> Result<i64, String> {
            panic!("business already resolved")
        }
    }

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
    async fn safe_locations_include_archived_branches_in_the_business() -> sqlx::Result<()> {
        let pool = MySqlPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    sqlx::Executor::execute(
                        conn,
                        "CREATE TEMPORARY TABLE fixture LIKE pos_locations;
                         ALTER TABLE fixture RENAME TO pos_locations;
                         INSERT INTO pos_locations(id,business_id,owner_id,name,is_active)
                             VALUES (2,1,7,'Active',TRUE),(3,1,7,'Archived',FALSE),(4,2,7,'Other',TRUE);",
                    )
                    .await?;
                    Ok(())
                })
            })
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await?;
        let locations = Locations(Arc::new(MemberLocationsService::new(
            Arc::new(SqlxMemberLocationRepository::new(pool)),
            Arc::new(Tenant),
        )));
        for (business, location, expected) in [
            (1, 2, true),
            (1, 3, true),
            (2, 3, false),
            (2, 4, true),
            (1, 4, false),
            (1, 999, false),
        ] {
            assert_eq!(
                locations
                    .location_belongs_to_business(business, location)
                    .await
                    .unwrap(),
                expected
            );
        }
        Ok(())
    }
}
