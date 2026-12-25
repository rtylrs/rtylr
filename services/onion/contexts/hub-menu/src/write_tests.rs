use crate::application::MenuRepository;
use crate::domain::{MenuProfile, MenuTranslation};
use crate::infrastructure::SqlMenuRepository;
use sqlx::MySqlPool;

const BUSINESS: i64 = 8821;
const SOURCE: i64 = 88211;
const TARGET: i64 = 88212;

async fn setup() -> (MySqlPool, SqlMenuRepository) {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    for table in [
        "hub_menu_profiles",
        "hub_menu_branch_items",
        "hub_menu_currencies",
        "hub_menu_translations",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id=?"
        )))
        .bind(BUSINESS)
        .execute(&db)
        .await
        .unwrap();
    }
    (db.clone(), SqlMenuRepository::new(db))
}

fn translation(entity: i64, value: &str, source: &str) -> MenuTranslation {
    MenuTranslation {
        business_id: BUSINESS,
        location_id: SOURCE,
        entity_type: "item".into(),
        entity_id: entity.to_string(),
        locale: "ar".into(),
        field: "name".into(),
        value: value.into(),
        source: source.into(),
        ..Default::default()
    }
}

async fn translations(db: &MySqlPool, location: i64) -> Vec<(String, String, String)> {
    sqlx::query_as("SELECT entity_id,value,CAST(source AS CHAR) FROM hub_menu_translations WHERE business_id=? AND location_id=? ORDER BY id")
        .bind(BUSINESS).bind(location).fetch_all(db).await.unwrap()
}

/// One test, because the cases share a business.
#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn rows_written_together_match_rows_written_one_by_one() {
    let (db, repo) = setup().await;

    // More than one batch, with a repeated row: the last value wins.
    let mut rows: Vec<_> = (1..=1_100)
        .map(|n| {
            translation(
                n,
                &format!("Item {n}"),
                if n % 2 == 0 { "ai" } else { "manual" },
            )
        })
        .collect();
    rows.push(translation(1, "Renamed", "ai"));
    repo.upsert_menu_translations(&rows).await.unwrap();
    let source = translations(&db, SOURCE).await;
    assert_eq!(source.len(), 1_100);
    assert_eq!(source[0], ("1".into(), "Renamed".into(), "ai".into()));
    assert_eq!(source[2], ("3".into(), "Item 3".into(), "manual".into()));

    // A refused row keeps those before it.
    let mut bad = translation(2_002, "Bad", "ai");
    bad.locale = "x".repeat(200);
    let rows = [
        translation(2_001, "Before", "ai"),
        bad,
        translation(2_003, "After", "ai"),
    ];
    assert!(repo.upsert_menu_translations(&rows).await.is_err());
    let source = translations(&db, SOURCE).await;
    assert_eq!(source.len(), 1_101);
    assert_eq!(source[1_100].1, "Before");

    // A clone copies every column and replaces what the branch had.
    for n in 1..=600 {
        sqlx::query("INSERT INTO hub_menu_branch_items(business_id,location_id,menu_item_id,is_visible,price_override,display_order,featured_badge,dietary_tags,allergens,calories,media_urls,upsell_item_ids,prep_minutes) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(BUSINESS).bind(SOURCE).bind(n).bind(n % 3 != 0)
            .bind((n % 2 == 0).then_some("12.50")).bind(n)
            .bind((n % 5 == 0).then_some("new")).bind(if n % 4 == 0 { "[\"vegan\"]" } else { "[]" })
            .bind(if n % 6 == 0 { "[\"nuts\"]" } else { "[]" }).bind((n % 7 == 0).then_some(250))
            .bind(if n % 8 == 0 { "[\"a.png\"]" } else { "[]" }).bind(if n % 9 == 0 { "[1, 2]" } else { "[]" })
            .bind((n % 10 == 0).then_some(15)).execute(&db).await.unwrap();
    }
    sqlx::query("INSERT INTO hub_menu_branch_items(business_id,location_id,menu_item_id,is_visible,display_order,dietary_tags,allergens,media_urls,upsell_item_ids) VALUES(?,?,1,1,9,'[]','[]','[]','[]'),(?,?,9999,1,1,'[]','[]','[]','[]')")
        .bind(BUSINESS).bind(TARGET).bind(BUSINESS).bind(TARGET).execute(&db).await.unwrap();
    let profile = MenuProfile {
        draft_config_json: "{}".into(),
        default_locale: "en".into(),
        default_currency: "USD".into(),
        ..Default::default()
    };
    repo.clone_menu_profile(BUSINESS, SOURCE, TARGET, &profile)
        .await
        .unwrap();
    let items = "SELECT CONCAT_WS('|',menu_item_id,is_visible,COALESCE(price_override,'-'),display_order,COALESCE(featured_badge,'-'),COALESCE(CAST(dietary_tags AS CHAR),'-'),COALESCE(CAST(allergens AS CHAR),'-'),COALESCE(calories,'-'),COALESCE(CAST(media_urls AS CHAR),'-'),COALESCE(CAST(upsell_item_ids AS CHAR),'-'),COALESCE(prep_minutes,'-')) FROM hub_menu_branch_items WHERE business_id=? AND location_id=? ORDER BY display_order,id";
    let mut copies: Vec<Vec<String>> = Vec::new();
    for location in [SOURCE, TARGET] {
        copies.push(
            sqlx::query_scalar(items)
                .bind(BUSINESS)
                .bind(location)
                .fetch_all(&db)
                .await
                .unwrap(),
        );
    }
    assert_eq!(copies[0].len(), 600);
    assert_eq!(copies[0], copies[1]);
    let mut source = translations(&db, SOURCE).await;
    let mut target = translations(&db, TARGET).await;
    source.sort();
    target.sort();
    assert_eq!(source, target);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn only_the_marketing_box_opts_a_guest_in() {
    use crate::application::GuestCapturer;
    let db = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let clear = "DELETE FROM crm_customers WHERE business_id=8822;
        DELETE FROM businesses WHERE id=8822; DELETE FROM users WHERE id=8822";
    sqlx::raw_sql(clear).execute(&db).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO users(id,email,password_hash) VALUES(8822,'guests@example.test','');
        INSERT INTO businesses(id,owner_id,name,slug) VALUES(8822,8822,'Guests','menu-guests')",
    )
    .execute(&db)
    .await
    .unwrap();
    let guests = crate::infrastructure::SqlGuestCapturer::new(
        db.clone(),
        std::sync::Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
    );
    for (email, ticked) in [
        ("old-page@example.test", false),
        ("ticked@example.test", true),
    ] {
        guests
            .capture(8822, 0, "Sam", "", email, "", ticked)
            .await
            .unwrap();
    }
    let agreed: Vec<(String, bool)> = sqlx::query_as(
        "SELECT email,COALESCE(consent->'$.marketing'=TRUE,FALSE) FROM crm_customers WHERE business_id=8822 ORDER BY id",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        agreed,
        [
            ("old-page@example.test".to_string(), false),
            ("ticked@example.test".into(), true)
        ]
    );
    sqlx::raw_sql(clear).execute(&db).await.unwrap();
}
