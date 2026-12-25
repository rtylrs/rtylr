use crate::application::BusinessRepository;
use crate::infrastructure::SqlxBusinessRepository;
use sqlx::MySqlPool;

const CAFE: i64 = 94281;
const OTHER: i64 = 94282;

async fn reset(db: &MySqlPool) {
    for table in ["pos_terminals", "stock_locations", "hub_menu_profiles"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id IN (?, ?)"
        )))
        .bind(CAFE)
        .bind(OTHER)
        .execute(db)
        .await
        .unwrap();
    }
    for table in ["pos_locations", "hr_locations", "businesses"] {
        let column = if table == "businesses" {
            "id"
        } else {
            "business_id"
        };
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE {column} IN (?, ?)"
        )))
        .bind(CAFE)
        .bind(OTHER)
        .execute(db)
        .await
        .unwrap();
    }
}

async fn business(db: &MySqlPool, id: i64, slug: &str) {
    sqlx::query(
        "INSERT INTO businesses (id, name, owner_id, slug, is_active) VALUES (?, ?, ?, ?, TRUE)",
    )
    .bind(id)
    .bind(format!("Lookup fixture {id}"))
    .bind(id)
    .bind(slug)
    .execute(db)
    .await
    .unwrap();
}

async fn hr_location(
    db: &MySqlPool,
    business_id: i64,
    name: &str,
    slug: Option<&str>,
    active: bool,
) {
    sqlx::query(
        "INSERT INTO hr_locations (owner_id, business_id, name, slug, is_active) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(name)
    .bind(slug)
    .bind(active)
    .execute(db)
    .await
    .unwrap();
}

/// A POS branch as the Portal creates it: a till, a stock location and a
/// branch menu profile hang off it.
async fn pos_location(db: &MySqlPool, business_id: i64, name: &str, active: bool) -> i64 {
    let id = sqlx::query(
        "INSERT INTO pos_locations (owner_id, business_id, name, address, is_active) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(name)
    .bind(format!("{name} street"))
    .bind(active)
    .execute(db)
    .await
    .unwrap()
    .last_insert_id() as i64;
    sqlx::query("INSERT INTO pos_terminals (business_id, branch_id, name) VALUES (?, ?, ?)")
        .bind(business_id)
        .bind(id)
        .bind(format!("{name} till"))
        .execute(db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO stock_locations (owner_id, business_id, kind, source_table, source_id, name) \
         VALUES (?, ?, 'pos_branch', 'pos_locations', ?, ?)",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(id)
    .bind(name)
    .execute(db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO hub_menu_profiles (business_id, location_id, draft_config, enabled_locales, is_published) \
         VALUES (?, ?, JSON_OBJECT(), JSON_ARRAY('en'), TRUE)",
    )
    .bind(business_id)
    .bind(id)
    .execute(db)
    .await
    .unwrap();
    id
}

/// One test, because the cases share fixture businesses.
#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn public_lookup_lists_each_active_branch_once_with_a_routable_slug() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    reset(&db).await;
    business(&db, CAFE, "lookup-fixture-cafe").await;
    business(&db, OTHER, "lookup-fixture-other").await;

    // The same three places exist as HR workplaces (no slug, as the HR
    // screens save them) and as POS branches.
    let mut expected = Vec::new();
    for name in ["Hamra", "Achrafieh", "Jbeil"] {
        hr_location(&db, CAFE, name, None, true).await;
        expected.push((pos_location(&db, CAFE, name, true).await, name));
    }
    // A legacy HR row with its own slug for a place POS already lists.
    hr_location(&db, CAFE, "Jbeil", Some("jbeil-branch"), true).await;
    hr_location(&db, CAFE, "Old office", None, false).await;
    hr_location(&db, CAFE, "Closed kiosk", Some("closed-kiosk"), false).await;
    pos_location(&db, CAFE, "Closed branch", false).await;
    pos_location(&db, OTHER, "Downtown", true).await;
    hr_location(&db, OTHER, "Popup", Some("popup"), true).await;

    let repository = SqlxBusinessRepository::new(db.clone());
    let cafe = repository
        .lookup_by_slug("lookup-fixture-cafe")
        .await
        .unwrap()
        .expect("cafe");
    let mut listed: Vec<(i64, String, String)> = cafe
        .locations
        .iter()
        .map(|location| (location.id, location.name.clone(), location.slug.clone()))
        .collect();
    listed.sort();
    let mut wanted: Vec<(i64, String, String)> = expected
        .iter()
        .map(|(id, name)| (*id, name.to_string(), name.to_lowercase()))
        .collect();
    wanted.sort();
    assert_eq!(listed, wanted);
    assert!(cafe.locations.iter().all(|location| location.is_active));

    // Another business only ever sees its own branches, and a legacy HR
    // place with its own public slug and no POS branch stays reachable.
    let other = repository
        .lookup_by_slug("lookup-fixture-other")
        .await
        .unwrap()
        .expect("other");
    let mut other_slugs: Vec<String> = other.locations.iter().map(|l| l.slug.clone()).collect();
    other_slugs.sort();
    assert_eq!(
        other_slugs,
        vec!["downtown".to_string(), "popup".to_string()]
    );
    assert!(other
        .locations
        .iter()
        .all(|location| !expected.iter().any(|(_, name)| *name == location.name)));

    reset(&db).await;
}

fn location(id: i64, name: &str, slug: &str) -> crate::domain::PublicLocation {
    crate::domain::PublicLocation {
        id,
        name: name.to_string(),
        slug: slug.to_string(),
        address: String::new(),
        timezone: "UTC".to_string(),
        is_active: true,
    }
}

#[test]
fn hr_slugs_are_trimmed_before_they_are_compared() {
    let merged = crate::infrastructure::merge_public_locations(
        vec![location(11, "Jbeil", "jbeil")],
        vec![
            location(1, "Jbeil old sign", " Jbeil "),
            location(2, "Back office", "   "),
            location(3, "Popup", " popup "),
        ],
    );
    let slugs: Vec<&str> = merged.iter().map(|l| l.slug.as_str()).collect();
    assert_eq!(slugs, ["jbeil", "popup"]);
    assert_eq!(merged[0].id, 11);
    assert_eq!(merged[1].id, 3);
}
