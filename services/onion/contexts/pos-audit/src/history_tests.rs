use crate::{application::scope, domain::Filter, infrastructure::Logs};
use onion_platform::{
    auth::AuthUser,
    authorization::{EffectiveAccess, EffectiveAppAccess, Scope, APP_POS},
};
use sqlx::mysql::MySqlPoolOptions;
use voxie_contracts::contracts::pos::audit::v1::types::{AuditLog, ListAuditRequest};

pub(crate) fn reader(business: i64, permissions: &[&str]) -> AuthUser {
    let mut app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        ..Default::default()
    };
    for &permission in permissions {
        app.permissions.push(permission.into());
        app.permission_scopes.insert(
            permission.into(),
            vec![Scope {
                scope_type: "pos_location".into(),
                id: "2".into(),
            }],
        );
    }
    AuthUser {
        business_id: business,
        user_id: 17,
        effective_access: Some(EffectiveAccess {
            apps: vec![app],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn filter(group: &str, cursor: String) -> Filter {
    let now = chrono::Utc::now();
    Filter::parse(ListAuditRequest {
        from: (now - chrono::Duration::days(2)).to_rfc3339(),
        to: (now + chrono::Duration::hours(1)).to_rfc3339(),
        location_id: 2,
        group: group.into(),
        limit: 1,
        cursor,
        ..Default::default()
    })
    .unwrap()
}

async fn pages(
    logs: &Logs,
    user: &AuthUser,
    visibility: &str,
    group: &str,
) -> sqlx::Result<Vec<AuditLog>> {
    let mut cursor = String::new();
    let mut events = Vec::new();
    loop {
        let mut f = filter(group, cursor);
        let access = scope(user, &mut f).unwrap();
        assert_eq!(access.name(), visibility);
        let page = logs.page(user.business_id, f, &access).await?;
        assert_eq!(page.logs.len(), 1);
        events.extend(page.logs);
        if page.next_cursor.is_empty() {
            return Ok(events);
        }
        assert!(events.len() < 6, "cursor did not advance");
        cursor = page.next_cursor;
    }
}

fn check_link(log: &AuditLog) {
    assert_eq!(log.entity_type, "register_entry");
    assert_eq!(log.entity_id, None);
    assert_eq!(log.details, None);
    assert_eq!(log.reason, None);
    assert_eq!(log.note, None);
    assert_eq!(log.before_state, None);
    assert_eq!(log.after_state, None);
}

#[test]
fn only_legacy_links_lose_their_movement_reference_and_private_fields() {
    let event = AuditLog {
        id: 7,
        business_id: 1,
        employee_id: 17,
        action: "cash.deposit".into(),
        entity_type: "register_entry".into(),
        entity_id: Some(42),
        details: Some(r#"{"queue_id":"cm_a","evidence":"slip"}"#.into()),
        reason: Some("drawer count".into()),
        note: Some("shift slip".into()),
        before_state: Some("{}".into()),
        after_state: Some("{}".into()),
        ..Default::default()
    };
    assert_eq!(crate::domain::history_event(event.clone()), event);
    for action in ["device.legacy.linked", "cash.legacy.linked"] {
        let link = crate::domain::history_event(AuditLog {
            action: action.into(),
            ..event.clone()
        });
        assert_eq!(link.action, action);
        assert_eq!((link.id, link.business_id, link.employee_id), (7, 1, 17));
        check_link(&link);
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn history_keeps_link_claims_private_across_scopes_and_pages() -> sqlx::Result<()> {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE fixture LIKE pos_users;
         ALTER TABLE fixture RENAME TO pos_users;
         CREATE TEMPORARY TABLE fixture LIKE pos_audit_log;
         ALTER TABLE fixture RENAME TO pos_audit_log;
         INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,entity_id,history_key,details,created_at) VALUES
           (10,1,2,17,'cash.legacy.linked','register_entry',42,'cash.legacy.movement:42',JSON_OBJECT('evidence','slip','queue_id','cm_a','amount','1.250','reason','drop'),UTC_TIMESTAMP()),
           (11,1,2,17,'device.legacy.linked','register_entry',42,'cash.legacy.queue:cm_a',JSON_OBJECT('evidence','slip','queue_id','cm_a','amount','1.250','reason','drop'),UTC_TIMESTAMP()),
           (12,1,2,17,'register.open','session',7,NULL,JSON_OBJECT('state','open'),UTC_TIMESTAMP()),
           (13,1,2,18,'order.created','order',55,NULL,NULL,UTC_TIMESTAMP()),
           (14,2,2,17,'order.created','order',56,NULL,NULL,UTC_TIMESTAMP());"
    ).execute(&pool).await?;
    let logs = Logs(pool);
    let claims = || {
        sqlx::query_as::<_, (i64, String, String)>(
            "SELECT entity_id,history_key,CAST(details AS CHAR) FROM pos_audit_log
         WHERE business_id=1 AND history_key IS NOT NULL ORDER BY id LIMIT 2",
        )
        .fetch_all(&logs.0)
    };
    let original = claims().await?;
    assert_eq!(original.len(), 2);
    for (owner, admin) in [(true, false), (false, true), (false, false)] {
        let mut user = reader(1, &["pos:history:view"]);
        let access = user.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        let events = pages(&logs, &user, "location", "").await?;
        assert_eq!(
            events.iter().map(|log| log.id).collect::<Vec<_>>(),
            [13, 12, 11, 10]
        );
        assert_eq!(events[1].entity_id, Some(7));
        assert!(events[1].details.as_ref().unwrap().contains("open"));
        check_link(&events[2]);
        check_link(&events[3]);
    }
    let mut user = reader(
        1,
        &["pos:register:use", "pos:cash:approve", "pos:cash:view"],
    );
    for group in ["cash", "device"] {
        let events = pages(&logs, &user, "own", group).await?;
        assert_eq!(events[0].action, format!("{group}.legacy.linked"));
        check_link(&events[0]);
    }
    let app = &mut user.effective_access.as_mut().unwrap().apps[0];
    app.permissions
        .retain(|permission| permission != "pos:cash:approve");
    app.permission_scopes.remove("pos:cash:approve");
    let events = pages(&logs, &user, "own", "").await?;
    assert_eq!(
        events.iter().map(|log| log.id).collect::<Vec<_>>(),
        [12, 11, 10]
    );
    check_link(&events[1]);
    check_link(&events[2]);
    let south = pages(&logs, &reader(2, &["pos:history:view"]), "location", "").await?;
    assert_eq!(south.len(), 1);
    assert_eq!(south[0].id, 14);
    assert_eq!(scope(&reader(1, &[]), &mut filter("", String::new())), None);
    assert_eq!(claims().await?, original);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn history_keeps_what_stock_cost_from_cashiers() -> sqlx::Result<()> {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE fixture LIKE pos_users;
         ALTER TABLE fixture RENAME TO pos_users;
         CREATE TEMPORARY TABLE fixture LIKE pos_audit_log;
         ALTER TABLE fixture RENAME TO pos_audit_log;
         INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,entity_id,details,after_state,created_at) VALUES
           (20,1,2,17,'stock.wasted','stock_use',5,'{}',JSON_OBJECT('name','Milk','cost','13.000','cost_currency','KWD','cost_state','full'),UTC_TIMESTAMP()),
           (19,1,2,17,'stock.entry_discarded','stock_use',NULL,'{}',JSON_OBJECT('name','Salt','entry_state','recorded','stock_use_id',4471),UTC_TIMESTAMP());",
    )
    .execute(&pool)
    .await?;
    let logs = Logs(pool);
    let mut owner = reader(1, &[]);
    owner.effective_access.as_mut().unwrap().is_owner = true;
    let manager = reader(1, &["pos:history:view"]);
    let cashier = reader(1, &["pos:register:use"]);
    for (user, visibility, sees) in [
        (owner, "location", true),
        (manager, "location", true),
        (cashier, "own", false),
    ] {
        let events = pages(&logs, &user, visibility, "stock").await?;
        let state = events[0].after_state.as_deref().unwrap();
        assert_eq!(state.contains("13.000"), sees, "{visibility}: {state}");
        assert_eq!(state.contains("KWD"), sees, "{visibility}: {state}");
        // The line itself stays, and says whether the cost is known.
        assert!(state.contains("Milk") && state.contains("cost_state"));
        // Nor does a cashier learn from their own line that the server held what they discarded.
        let state = events[1].after_state.as_deref().unwrap();
        assert!(state.contains("Salt"));
        for hidden in ["entry_state", "4471"] {
            assert_eq!(state.contains(hidden), sees, "{visibility}: {state}");
        }
    }
    Ok(())
}
