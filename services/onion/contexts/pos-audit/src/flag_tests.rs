use crate::{
    application::flags::FlagCheck,
    domain::{Filter, Visibility},
    infrastructure::{flags::FlagStore, people::Reviewers, Logs},
};
use onion_identity::{application::IdentityService, infrastructure::IdentityRepository};
use onion_notifications::{application::Inbox, infrastructure::SqlxInbox};
use onion_platform::backplane::Backplane;
use onion_pos_settings::{
    application::{PosSettingsService, ReviewerDirectory},
    infrastructure::SqlxSettingsRepository,
};
use serde_json::{json, Value};
use sqlx::MySqlPool;
use std::sync::Arc;
use tokio::sync::{Mutex, MutexGuard};
use voxie_contracts::contracts::pos::audit::v1::types::ListAuditRequest;

/// The check has one position in History, so its tests take turns. The slip
/// test takes a turn too: these tests add businesses and locations without an
/// id, and its fixed ids would race them for the next one MySQL gives.
pub(crate) static TURN: Mutex<()> = Mutex::const_new(());
const RULE: &str = "history flag tests";

struct Shop {
    pool: MySqlPool,
    check: FlagCheck,
    id: i64,
    owner: i64,
    here: i64,
    there: i64,
    shift: i64,
}

async fn insert(pool: &MySqlPool, sql: String) -> i64 {
    let result = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(pool)
        .await;
    result
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
        .last_insert_id() as i64
}

async fn turn() -> (MySqlPool, MutexGuard<'static, ()>) {
    let turn = TURN.lock().await;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for sql in [
        "DELETE FROM pos_history_flag_cursors",
        "DELETE c FROM feature_rule_conditions c JOIN feature_rules r ON r.id=c.rule_id WHERE r.description='history flag tests'",
        "DELETE FROM feature_rules WHERE description='history flag tests'",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    (pool, turn)
}

impl Shop {
    async fn open(pool: &MySqlPool, currency: &str) -> Self {
        let email = "CONCAT(UUID(),'@example.test')";
        let owner = insert(
            pool,
            format!(
                "INSERT INTO users (email,password_hash,full_name) VALUES ({email},'','Owner')"
            ),
        )
        .await;
        insert(pool, format!("INSERT INTO user_provisioning_states (user_id,business_id,mode,state) VALUES ({owner},0,'invitation','active')")).await;
        let id = insert(pool, format!("INSERT INTO businesses (name,owner_id,currency) VALUES ('Shop {owner}',{owner},'{currency}')")).await;
        insert(pool, format!("INSERT INTO subscriptions (business_id,plan_id) SELECT {id},id FROM plans WHERE slug='pro'")).await;
        let mut places = Vec::new();
        for name in ["Here", "There"] {
            places.push(insert(pool, format!("INSERT INTO pos_locations (business_id,owner_id,name) VALUES ({id},{owner},'{name}')")).await);
        }
        let rule = insert(pool, format!("INSERT INTO feature_rules (feature_key,priority,description,variant,rollout_percentage,enabled) VALUES ('app.pos.register',1,'{RULE}','true',100,TRUE)")).await;
        insert(pool, format!("INSERT INTO feature_rule_conditions (rule_id,attribute,operator,value) VALUES ({rule},'business_id','eq','{id}')")).await;
        let identity = Arc::new(IdentityService::new(
            IdentityRepository::new(pool.clone()),
            String::new(),
            std::time::Duration::ZERO,
        ));
        let check = FlagCheck {
            store: FlagStore(pool.clone()),
            settings: PosSettingsService::new(Arc::new(SqlxSettingsRepository::new(pool.clone()))),
            reviewers: Reviewers {
                pool: pool.clone(),
                identity: identity.clone(),
            },
            inbox: Inbox::new(
                Arc::new(SqlxInbox(pool.clone())),
                identity,
                Arc::new(Backplane::from_env().unwrap()),
            ),
        };
        let mut shop = Self {
            pool: pool.clone(),
            check,
            id,
            owner,
            here: places[0],
            there: places[1],
            shift: 0,
        };
        shop.shift = shop.shift(shop.here, "open").await;
        shop
    }

    async fn shift(&self, location: i64, status: &str) -> i64 {
        let (id, owner) = (self.id, self.owner);
        insert(&self.pool, format!("INSERT INTO pos_sessions (business_id,owner_id,staff_id,location_id,status,opened_at,closed_at) VALUES ({id},{owner},{owner},{location},'{status}',NOW()-INTERVAL 3 HOUR,IF('{status}'='closed',NOW()-INTERVAL 1 HOUR,NULL))")).await
    }

    /// An active member with one permission, for one location when given.
    async fn member(&self, name: &str, permission: &str, location: Option<i64>) -> i64 {
        let (pool, b) = (&self.pool, self.id);
        let user = insert(pool, format!("INSERT INTO users (email,password_hash,full_name) VALUES (CONCAT(UUID(),'@example.test'),'','{name}')")).await;
        insert(pool, format!("INSERT INTO user_provisioning_states (user_id,business_id,mode,state) VALUES ({user},0,'invitation','active')")).await;
        let kind = if name == "Admin" { "admin" } else { "member" };
        insert(pool, format!("INSERT INTO authorization_business_members (business_id,user_id,member_type,status) VALUES ({b},{user},'{kind}','active')")).await;
        if let Some((app, _)) = permission.split_once(':') {
            let role = insert(pool, format!("INSERT INTO authorization_roles (business_id,app_id,role_key,display_name) VALUES ({b},'{app}',UUID(),'{name}')")).await;
            insert(pool, format!("INSERT INTO authorization_role_permissions (role_id,permission_key) VALUES ({role},'{permission}')")).await;
            insert(pool, format!("INSERT INTO authorization_license_assignments (business_id,user_id,app_id,source,status) VALUES ({b},{user},'{app}','explicit','active')")).await;
            let assigned = insert(pool, format!("INSERT INTO authorization_role_assignments (business_id,user_id,app_id,role_id,source,is_primary) VALUES ({b},{user},'{app}',{role},'explicit',TRUE)")).await;
            if let Some(id) = location {
                insert(pool, format!("INSERT INTO authorization_role_assignment_scopes (assignment_id,scope_type,scope_id) VALUES ({assigned},'pos_location','{id}')")).await;
            }
        }
        user
    }

    async fn void(&self, employee: i64, times: usize) {
        let (id, here, shift) = (self.id, self.here, self.shift);
        for _ in 0..times {
            insert(&self.pool, format!("INSERT INTO pos_audit_log (business_id,branch_id,terminal_id,session_id,employee_id,action,entity_type,entity_id,history_key) VALUES ({id},{here},8,{shift},{employee},'order.voided','order',1,UUID())")).await;
        }
    }

    async fn close(&self, employee: i64, currency: &str, difference: &str) -> i64 {
        let shift = self.shift(self.here, "closed").await;
        let (id, here) = (self.id, self.here);
        let state = json!({"currency": currency, "expected": "100", "counted": "0", "difference": difference});
        insert(&self.pool, format!("INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,action,entity_type,entity_id,after_state,history_key) VALUES ({id},{here},{shift},{employee},'session.close.counted','session',{shift},'{state}','session.close.counted:{shift}:{currency}')")).await;
        shift
    }

    /// An approved entry of `shift` whose reference `employee` then changed.
    async fn edit(&self, employee: i64, shift: i64) -> i64 {
        let (id, here) = (self.id, self.here);
        let entry = insert(&self.pool, format!("INSERT INTO pos_cash_movements (business_id,branch_id,terminal_id,session_id,employee_id,type,amount,review_status) VALUES ({id},{here},8,{shift},{employee},'expense',5,'approved')")).await;
        insert(&self.pool, format!("INSERT INTO pos_audit_log (business_id,branch_id,employee_id,action,entity_type,entity_id,before_state,after_state,history_key) VALUES ({id},{here},{employee},'register.entry.reviewed','register_entry',{entry},'{{\"review_status\":\"approved\",\"reference_number\":\"1\"}}','{{\"review_status\":\"approved\",\"reference_number\":\"2\"}}','register.entry.reviewed:{entry}:v2')")).await
    }

    /// Finance's own record of when a version of `line`'s entry was reviewed.
    async fn reviewed(&self, line: i64, version: i32, hours_ago: i32) {
        let entry: i64 = sqlx::query_scalar("SELECT entity_id FROM pos_audit_log WHERE id=?")
            .bind(line)
            .fetch_one(&self.pool)
            .await
            .unwrap();
        let (id, owner) = (self.id, self.owner);
        insert(&self.pool, format!("INSERT INTO finance_expenses (business_id,owner_id,description,expense_date,amount,currency,status,source_type,source_id) VALUES ({id},{owner},'Milk',CURDATE(),5,'USD','approved','pos_register_entry',{entry})")).await;
        insert(&self.pool, format!("INSERT INTO finance_outbox (business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at) SELECT {id},'finance_register_expense_reviewed','finance_expense',id,'{{}}',CONCAT('register_expense_reviewed:',id,':v{version}'),NOW()-INTERVAL {hours_ago} HOUR FROM finance_expenses WHERE business_id={id} AND source_type='pos_register_entry' AND source_id={entry}")).await;
    }

    /// A line is read by the second run after it was written.
    async fn run(&self) {
        for _ in 0..2 {
            self.check.run().await.unwrap();
        }
    }

    async fn flags(&self) -> Vec<(i64, Option<i64>, String, Value)> {
        sqlx::query_as::<_, (i64, Option<i64>, String, String)>("SELECT employee_id,session_id,reason,CAST(after_state AS CHAR) FROM pos_audit_log WHERE business_id=? AND action='history.flagged' ORDER BY id")
            .bind(self.id)
            .fetch_all(&self.pool)
            .await
            .unwrap()
            .into_iter()
            .map(|(who, shift, reason, state)| {
                (who, shift, reason, serde_json::from_str(&state).unwrap())
            })
            .collect()
    }

    async fn told(&self) -> Vec<(i64, String, String, String)> {
        sqlx::query_as("SELECT user_id,CAST(event_type AS CHAR),COALESCE(body,''),COALESCE(subject_title,'') FROM hub_notifications WHERE business_id=? ORDER BY id")
            .bind(self.id)
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    async fn who_was_told(&self) -> Vec<i64> {
        let mut people: Vec<i64> = self.told().await.into_iter().map(|row| row.0).collect();
        people.sort_unstable();
        people
    }

    async fn set(&self, column: &str, value: &str) {
        insert(&self.pool, format!("INSERT INTO pos_business_settings (business_id,features,{column}) VALUES ({},'{{}}','{value}') ON DUPLICATE KEY UPDATE {column}=VALUES({column})", self.id)).await;
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn each_breach_is_flagged_once_and_told_to_the_location_manager() {
    let (pool, _turn) = turn().await;
    let shop = Shop::open(&pool, "USD").await;
    let other = Shop::open(&pool, "LBP").await;
    let manager = shop
        .member("Manager", "pos:cash:approve", Some(shop.here))
        .await;
    shop.member("Next door", "pos:cash:approve", Some(shop.there))
        .await;
    shop.member("Accountant", "finance:expenses:approve", None)
        .await;
    let cashier = shop.member("Cashier", "pos:register:use", None).await;
    let theirs = other
        .member("Their manager", "pos:cash:approve", Some(other.here))
        .await;
    let their_cashier = other
        .member("Their cashier", "pos:register:use", None)
        .await;

    shop.void(cashier, 9).await;
    shop.run().await;
    assert_eq!(shop.flags().await, [], "old lines are not news");
    let shop = Shop {
        shift: shop.shift(shop.here, "open").await,
        ..shop
    };

    shop.void(cashier, 3).await;
    shop.void(manager, 1).await;
    other.void(their_cashier, 3).await;
    shop.run().await;
    assert_eq!(shop.flags().await, [], "exactly at the limit");

    shop.void(cashier, 1).await;
    shop.run().await;
    let flags = shop.flags().await;
    assert_eq!(flags.len(), 1);
    assert_eq!(
        (flags[0].0, flags[0].1, flags[0].2.as_str()),
        (cashier, Some(shop.shift), "voids")
    );
    assert_eq!(flags[0].3["void_count"], 4);
    assert!(!flags[0].3.to_string().contains("limit"));
    let void = |count: &str| {
        (
            manager,
            "pos.history.voids_flagged".to_string(),
            count.to_string(),
            "Here".to_string(),
        )
    };
    assert_eq!(shop.told().await, [void("4")]);

    // One more void in the shift, and a run that repeats after a crash.
    let before = shop.check.store.newest().await.unwrap();
    shop.void(cashier, 1).await;
    shop.run().await;
    shop.check
        .store
        .save_cursor(before - 6, before)
        .await
        .unwrap();
    shop.check.run().await.unwrap();
    assert_eq!(shop.flags().await, flags);
    assert_eq!(shop.told().await, [void("4")]);

    shop.close(cashier, "USD", "-5.00").await;
    shop.close(cashier, "LBP", "-900000.00").await;
    let short = shop.close(cashier, "USD", "-5.01").await;
    other.close(their_cashier, "LBP", "-5000.00").await;
    shop.run().await;
    let flags = shop.flags().await;
    assert_eq!(flags.len(), 2);
    assert_eq!(
        (flags[1].1, flags[1].2.as_str()),
        (Some(short), "short_close")
    );
    assert_eq!(flags[1].3["amount"], "5.01");
    assert_eq!(flags[1].3["currency"], "USD");
    assert_eq!(shop.told().await[1].2, "5.01 USD");

    // The manager changed an entry of a closed shift, so somebody else hears of it.
    shop.edit(manager, shop.shift).await;
    let line = shop.edit(manager, short).await;
    shop.run().await;
    let flags = shop.flags().await;
    assert_eq!(flags.len(), 3);
    assert_eq!(
        (flags[2].0, flags[2].1, flags[2].2.as_str()),
        (manager, Some(short), "edit_after_close")
    );
    assert_eq!(flags[2].3["line_id"], line);
    let told = shop.told().await;
    assert!(told[2..]
        .iter()
        .all(|row| row.0 != manager && row.0 != cashier));
    assert_eq!(told[2..].len(), 2, "the owner and the accountant");

    other.set("register_flag_limits", r#"{"voids_per_shift":2,"short_close":"4000","currency":"LBP","edits_after_close":false}"#).await;
    shop.run().await;
    assert_eq!(other.flags().await, [], "a lower limit does not reach back");
    other.void(their_cashier, 1).await;
    other.close(their_cashier, "LBP", "-4000.01").await;
    shop.run().await;
    assert_eq!(other.flags().await.len(), 2);
    assert_eq!(other.who_was_told().await, [theirs, theirs]);
    assert_eq!(shop.flags().await.len(), 3);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn chosen_reviewers_are_told_only_while_they_may_review_that_location() {
    let (pool, _turn) = turn().await;
    let shop = Shop::open(&pool, "USD").await;
    let other = Shop::open(&pool, "USD").await;
    let admin = shop.member("Admin", "", None).await;
    let manager = shop
        .member("Manager", "pos:cash:approve", Some(shop.here))
        .await;
    let next_door = shop
        .member("Next door", "pos:cash:approve", Some(shop.there))
        .await;
    let accountant = shop
        .member("Accountant", "finance:expenses:approve", None)
        .await;
    let cashier = shop.member("Cashier", "pos:register:use", None).await;
    let stranger = other.member("Stranger", "pos:cash:approve", None).await;

    let approvers = |people: Vec<onion_pos_settings::domain::Reviewer>| {
        let mut ids: Vec<i64> = people.into_iter().map(|person| person.user_id).collect();
        ids.sort_unstable();
        ids
    };
    let directory = &shop.check.reviewers;
    assert_eq!(
        approvers(directory.approvers(shop.id).await.unwrap()),
        [shop.owner, admin, manager, next_door, accountant]
    );
    assert_eq!(
        approvers(directory.approvers(other.id).await.unwrap()),
        [other.owner, stranger]
    );

    let (id, here) = (shop.id, shop.here);
    let told = |about: i64, chosen: Vec<i64>| async move {
        let mut people = directory.for_flag(id, here, about, &chosen).await.unwrap();
        people.sort_unstable();
        people
    };
    assert_eq!(told(cashier, vec![accountant]).await, [accountant]);
    assert_eq!(
        told(cashier, vec![shop.owner, admin]).await,
        [shop.owner, admin]
    );
    let everyone = [shop.owner, admin, accountant];
    for lost in [stranger, next_door, cashier] {
        assert_eq!(told(cashier, vec![lost]).await, [manager], "{lost}");
    }
    assert_eq!(told(accountant, vec![accountant]).await, [manager]);
    assert_eq!(told(manager, vec![]).await, everyone);
    assert_eq!(told(manager, vec![manager]).await, everyone);

    sqlx::query("UPDATE authorization_business_members SET status='suspended' WHERE business_id=? AND user_id IN (?,?)")
        .bind(shop.id)
        .bind(manager)
        .bind(accountant)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(told(cashier, vec![accountant]).await, [shop.owner, admin]);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_failing_business_is_tried_again_without_holding_the_others() {
    let (pool, _turn) = turn().await;
    let shop = Shop::open(&pool, "USD").await;
    let broken = Shop::open(&pool, "USD").await;
    let dark = Shop::open(&pool, "USD").await;
    // Dark's own rule turns the Register off, ahead of every other rule (rules
    // sort by priority, then id, so a negative priority leaves no tie). Only
    // deleting it left dark to the rules a migration adds for the real test
    // businesses (ids 1 and 10), which a fresh database gives these shops.
    insert(&pool, format!("UPDATE feature_rules r JOIN feature_rule_conditions c ON c.rule_id=r.id SET r.priority=-1000000, r.rollout_percentage=0 WHERE r.description='{RULE}' AND c.value='{}'", dark.id)).await;
    broken.set("register_flag_limits", r#""?""#).await;
    shop.run().await;
    for place in [&shop, &broken, &dark] {
        place.void(place.owner + 1_000_000, 4).await;
    }
    shop.check.run().await.unwrap();
    assert!(shop.check.run().await.is_err());
    assert_eq!(shop.flags().await.len(), 1);
    assert_eq!(broken.flags().await, []);
    for _ in 0..3 {
        assert!(shop.check.run().await.is_err());
    }
    let kept = "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=? AND action='order.voided'";
    let voids: i64 = sqlx::query_scalar(kept)
        .bind(broken.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(voids, 4);

    insert(
        &pool,
        format!(
            "UPDATE pos_business_settings SET register_flag_limits=NULL WHERE business_id={}",
            broken.id
        ),
    )
    .await;
    shop.run().await;
    assert_eq!(broken.flags().await.len(), 1);
    assert_eq!(broken.who_was_told().await, [broken.owner]);
    assert_eq!(shop.who_was_told().await, [shop.owner]);
    assert_eq!(dark.flags().await, [], "the Register is off there");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_cashier_does_not_see_flags_among_their_own_lines() {
    let (pool, _turn) = turn().await;
    let shop = Shop::open(&pool, "USD").await;
    let cashier = shop.member("Cashier", "pos:register:use", None).await;
    shop.run().await;
    shop.void(cashier, 4).await;
    shop.run().await;
    let logs = Logs(pool.clone());
    let read = |visibility: Visibility| {
        let now = chrono::Utc::now();
        let filter = Filter::parse(ListAuditRequest {
            from: (now - chrono::Duration::days(1)).to_rfc3339(),
            to: (now + chrono::Duration::hours(1)).to_rfc3339(),
            location_id: shop.here,
            employee_id: cashier,
            ..Default::default()
        })
        .unwrap();
        let logs = &logs;
        let business = shop.id;
        async move {
            let page = logs.page(business, filter, &visibility).await.unwrap().logs;
            (
                page.iter()
                    .filter(|l| l.action == "history.flagged")
                    .count(),
                page.iter().filter(|l| l.action == "order.voided").count(),
            )
        }
    };
    assert_eq!(read(Visibility::Locations(vec![shop.here])).await, (1, 4));
    let own = Visibility::Own {
        location: shop.here,
        employee: cashier,
    };
    assert_eq!(read(own).await, (0, 4));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_edit_from_before_the_close_is_not_flagged_when_its_line_arrives_late() {
    let (pool, _turn) = turn().await;
    let shop = Shop::open(&pool, "USD").await;
    let manager = shop
        .member("Manager", "pos:cash:approve", Some(shop.here))
        .await;
    shop.run().await;

    let closed = shop.shift(shop.here, "closed").await;
    let before = shop.edit(manager, closed).await;
    shop.reviewed(before, 2, 2).await;
    let after = shop.edit(manager, closed).await;
    shop.reviewed(after, 2, 0).await;
    shop.run().await;

    let flags = shop.flags().await;
    assert_eq!(flags.len(), 1);
    assert_eq!(flags[0].3["line_id"], after);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_latest_edit_counts_from_when_it_was_reviewed() {
    let (pool, _turn) = turn().await;
    let shop = Shop::open(&pool, "USD").await;
    let manager = shop
        .member("Manager", "pos:cash:approve", Some(shop.here))
        .await;
    shop.run().await;

    let closed = shop.shift(shop.here, "closed").await;
    let mut lines = Vec::new();
    for hours_ago in [2, 0] {
        let line = shop.edit(manager, closed).await;
        sqlx::query("UPDATE pos_cash_movements m JOIN pos_audit_log l ON l.business_id=m.business_id AND l.entity_id=m.id SET m.review_version=2,m.reviewed_at=NOW()-INTERVAL ? HOUR WHERE l.id=?")
            .bind(hours_ago)
            .bind(line)
            .execute(&pool)
            .await
            .unwrap();
        lines.push(line);
    }
    shop.run().await;

    let flags = shop.flags().await;
    assert_eq!(flags.len(), 1);
    assert_eq!(flags[0].3["line_id"], lines[1]);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn people_and_device_lines_never_count_towards_a_flag() {
    let (pool, _turn) = turn().await;
    let shop = Shop::open(&pool, "USD").await;
    let cashier = shop.member("Cashier", "pos:register:use", None).await;
    shop.set(
        "register_flag_limits",
        r#"{"voids_per_shift":0,"short_close":"0","currency":"USD","edits_after_close":true}"#,
    )
    .await;
    shop.run().await;
    // As close to a void, a short close and an edit as each of them could look.
    let shift = shop.shift(shop.here, "closed").await;
    let entry = shop.edit(cashier, shift).await;
    sqlx::query("DELETE FROM pos_audit_log WHERE id=?")
        .bind(entry)
        .execute(&pool)
        .await
        .unwrap();
    for action in [
        "people.signed_in",
        "people.signed_out",
        "people.pin_wrong",
        "people.pin_locked",
        "people.pin_reset",
        "people.override_allowed",
        "people.override_refused",
        "device.terminal_added",
        "device.terminal_removed",
        "device.settings_changed",
        "device.synced_late",
    ] {
        let (id, here) = (shop.id, shop.here);
        insert(&pool, format!("INSERT INTO pos_audit_log (business_id,branch_id,terminal_id,session_id,employee_id,action,entity_type,entity_id,before_state,after_state,history_key) SELECT {id},{here},8,{shift},{cashier},'{action}','register_entry',id,'{{\"review_status\":\"approved\"}}','{{\"review_status\":\"approved\",\"currency\":\"USD\",\"difference\":\"-900\"}}',UUID() FROM pos_cash_movements WHERE business_id={id}")).await;
    }
    shop.run().await;
    assert_eq!(shop.flags().await, []);
    assert_eq!(shop.told().await, []);
    // The same shift is flagged for one real void.
    shop.void(cashier, 1).await;
    shop.run().await;
    let flags = shop.flags().await;
    assert_eq!(flags.len(), 1);
    assert_eq!(
        (flags[0].2.as_str(), &flags[0].3["void_count"]),
        ("voids", &json!(1))
    );
}
