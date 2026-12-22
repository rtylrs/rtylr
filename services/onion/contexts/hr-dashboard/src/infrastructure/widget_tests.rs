use super::*;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn saving_widgets_replaces_them_all_or_keeps_the_old_ones() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_widgets LIKE hr_dashboard_widgets; \
         ALTER TABLE test_widgets RENAME TO hr_dashboard_widgets;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxHrDashboardRepository::new(pool);
    let widget = |position_y, config: &str| DashboardWidgetInput {
        owner_id: 71,
        role_id: 1,
        widget_type: "staff".to_string(),
        position_y,
        width: 1,
        height: 1,
        config: config.as_bytes().to_vec(),
        ..Default::default()
    };
    let saved = || async {
        repository
            .get_widgets(71)
            .await
            .unwrap()
            .into_iter()
            .map(|widget| (widget.position_y, String::from_utf8(widget.config).unwrap()))
            .collect::<Vec<_>>()
    };
    let first = [widget(1, "{\"a\": 1}"), widget(2, "")];
    repository.upsert_widgets(71, &first).await.unwrap();
    let expected = [(1, "{\"a\": 1}".to_string()), (2, "null".to_string())];
    assert_eq!(saved().await, expected);
    let invalid = [widget(3, "{}"), widget(4, "not json")];
    assert!(repository.upsert_widgets(71, &invalid).await.is_err());
    assert_eq!(saved().await, expected);
    repository.upsert_widgets(71, &[]).await.unwrap();
    assert!(saved().await.is_empty());
}
