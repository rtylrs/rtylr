use crate::{application::scope, domain::Filter, history_tests::reader, infrastructure::Logs};
use onion_platform::auth::AuthUser;
use voxie_contracts::contracts::pos::audit::v1::types::ListAuditRequest;

/// What each line reads as: its id and the person it names.
async fn read(logs: &Logs, user: &AuthUser, location: i64) -> Vec<(i64, Option<String>)> {
    let now = chrono::Utc::now();
    let mut filter = Filter::parse(ListAuditRequest {
        from: (now - chrono::Duration::hours(2)).to_rfc3339(),
        to: (now + chrono::Duration::hours(1)).to_rfc3339(),
        location_id: location,
        ..Default::default()
    })
    .unwrap();
    let access = scope(user, &mut filter).unwrap();
    let page = logs.page(user.business_id, filter, &access).await.unwrap();
    let mut lines: Vec<_> = page
        .logs
        .into_iter()
        .map(|log| (log.id, log.employee_name))
        .collect();
    lines.sort();
    lines
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn people_and_settings_lines_keep_to_who_may_read_them() -> sqlx::Result<()> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    for table in [
        "users",
        "businesses",
        "authorization_business_members",
        "pos_users",
        "pos_audit_log",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE fixture LIKE {table}; ALTER TABLE fixture RENAME TO {table};"
        )))
        .execute(&pool)
        .await?;
    }
    // Reader 17 is a cashier at location 2, 18 a colleague, 30 the owner, 31 a
    // Dash manager who is on no staff list, 90 works for the other business.
    sqlx::raw_sql(
        "INSERT INTO users(id,email,password_hash,full_name) VALUES
           (17,'a@example.invalid','','Cashier Account'),(30,'b@example.invalid','','Olga Owner'),
           (31,'c@example.invalid','','Dana Dash'),(90,'d@example.invalid','','Stranger'),(32,'e@example.invalid','',NULL);
         INSERT INTO businesses(id,owner_id,name) VALUES (1,30,'Two Shots'),(2,90,'Other');
         INSERT INTO authorization_business_members(business_id,user_id,status) VALUES (1,31,'active'),(1,32,'active'),(2,90,'active');
         INSERT INTO pos_users(owner_id,business_id,user_id,location_id,name) VALUES (30,1,17,2,'Maya'),(30,1,18,2,'Rami');
         INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,created_at) VALUES
           (1,1,2,17,'people.signed_in','pos_user',UTC_TIMESTAMP()),
           (2,1,2,17,'people.pin_wrong','pos_user',UTC_TIMESTAMP()),
           (3,1,2,18,'people.pin_wrong','pos_user',UTC_TIMESTAMP()),
           (4,1,2,18,'people.signed_in','pos_user',UTC_TIMESTAMP()),
           (5,1,0,31,'device.settings_changed','pos_settings',UTC_TIMESTAMP()),
           (6,1,0,17,'device.settings_changed','pos_settings',UTC_TIMESTAMP()),
           (7,1,0,30,'people.override_allowed','manager_pin',UTC_TIMESTAMP()),
           (8,1,3,30,'device.terminal_added','terminal',UTC_TIMESTAMP()),
           (9,1,2,90,'device.terminal_added','terminal',UTC_TIMESTAMP()),
           (10,1,2,32,'device.terminal_added','terminal',UTC_TIMESTAMP()),
           (11,2,0,90,'device.settings_changed','pos_settings',UTC_TIMESTAMP()),
           (12,2,2,90,'people.signed_in','pos_user',UTC_TIMESTAMP());",
    )
    .execute(&pool)
    .await?;
    let logs = Logs(pool);
    let line = |id: i64, name: &str| (id, Some(name.to_string()));

    // A cashier sees their own lines at the location, and nobody else's PINs.
    let cashier = reader(1, &["pos:register:use"]);
    assert_eq!(
        read(&logs, &cashier, 2).await,
        [line(1, "Maya"), line(2, "Maya")]
    );
    // A location's reader also sees what changed every till, and nothing else of
    // the business. A person from another business stays a number.
    let manager = reader(1, &["pos:history:view"]);
    assert_eq!(
        read(&logs, &manager, 2).await,
        [
            line(1, "Maya"),
            line(2, "Maya"),
            line(3, "Rami"),
            line(4, "Rami"),
            line(5, "Dana Dash"),
            (6, None),
            (9, None),
            (10, None),
        ]
    );
    let mut owner = reader(1, &["pos:history:view"]);
    owner.effective_access.as_mut().unwrap().is_owner = true;
    let all = read(&logs, &owner, 0).await;
    assert_eq!(all.len(), 10);
    assert_eq!(all[6..8], [line(7, "Olga Owner"), line(8, "Olga Owner")]);
    let theirs = reader(2, &["pos:history:view"]);
    assert_eq!(
        read(&logs, &theirs, 2).await,
        [line(11, "Stranger"), line(12, "Stranger")]
    );
    Ok(())
}
