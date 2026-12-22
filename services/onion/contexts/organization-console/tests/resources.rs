use onion_organization_console::{
    application::ConsoleRepository, infrastructure::SqlxConsoleRepository,
};
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn tables_and_their_rows_can_be_browsed() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let repository = SqlxConsoleRepository::new(pool);
    let tables = repository.list_resource_tables().await.unwrap();
    assert!(tables.iter().any(|table| table.name == "businesses"));

    let page = repository
        .list_resource_rows("businesses", 10, 0)
        .await
        .unwrap();
    assert_eq!(page.primary_key, "id");
    let id = page.columns.iter().find(|c| c.name == "id").unwrap();
    assert_eq!(id.data_type, "bigint");
    assert!(id.is_primary && !id.is_nullable);
    assert_eq!(id.extra, "auto_increment");
}
