use crate::api::register_types::tests::{call, member, offline, service};
use serde_json::json;
use sqlx::MySqlPool;

const VIEW: &str = "hub:business:settings:view";
const MANAGE: &str = "hub:business:settings:manage";
const REVIEWERS: &str = "/hub/business/v1/register-reviewers";
const LIMITS: &str = "/hub/business/v1/register-flag-limits";
const CLEAR: &str = r#"{"reviewer_ids":[]}"#;
const SOME: &str =
    r#"{"voids_per_shift":5,"short_close":"7.5","currency":"USD","edits_after_close":false}"#;

#[tokio::test]
async fn reviewers_and_limits_need_dash_settings_access() {
    let service = offline();
    for (path, body) in [(REVIEWERS, CLEAR), (LIMITS, SOME)] {
        for user in [
            member(1, &[]),
            member(1, &["pos:cash:approve", "pos:register:use"]),
        ] {
            call(&service, &user, path, &[], None, 403).await;
            call(&service, &user, path, &[], Some(body), 403).await;
        }
        call(&service, &member(1, &[VIEW]), path, &[], Some(body), 403).await;
        let mut owner = member(1, &[]);
        owner.effective_access.as_mut().unwrap().is_owner = true;
        for write in [None, Some(body)] {
            call(&service, &owner, path, &["cashier"], write, 403).await;
            let till = format!("{path}?location_id=3");
            call(&service, &owner, &till, &[], write, 403).await;
        }
    }
}

#[tokio::test]
async fn a_broken_save_never_clears_reviewers_or_limits() {
    let service = offline();
    let manager = member(1, &[MANAGE]);
    let many = format!(
        r#"{{"reviewer_ids":[{}]}}"#,
        (1..=21)
            .map(|id| format!(r#""{id}""#))
            .collect::<Vec<_>>()
            .join(",")
    );
    for body in [
        "",
        "null",
        "{}",
        r#"{"reviewer_ids":null}"#,
        r#"{"reviewer_ids":"31"}"#,
        r#"{"reviewer_ids":["Maya"]}"#,
        // 41 belongs to the other business, and 99 cannot approve here.
        r#"{"reviewer_ids":["41"]}"#,
        r#"{"reviewer_ids":["31","41"]}"#,
        r#"{"reviewer_ids":["99"]}"#,
        &many,
    ] {
        call(&service, &manager, REVIEWERS, &[], Some(body), 400).await;
    }
    for body in [
        "",
        "null",
        "{}",
        "[]",
        r#"{"voids_per_shift":3,"currency":"USD"}"#,
        r#"{"voids_per_shift":-1,"currency":"USD","edits_after_close":true}"#,
        r#"{"voids_per_shift":1001,"currency":"USD","edits_after_close":true}"#,
        r#"{"voids_per_shift":1.5,"currency":"USD","edits_after_close":true}"#,
        r#"{"short_close":"five","currency":"USD","edits_after_close":true}"#,
        r#"{"short_close":"5.005","currency":"USD","edits_after_close":true}"#,
    ] {
        call(&service, &manager, LIMITS, &[], Some(body), 400).await;
    }
}

async fn stored(pool: &MySqlPool, business: i64, column: &str) -> Option<String> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT CAST({column} AS CHAR) FROM pos_business_settings WHERE business_id=?"
    )))
    .bind(business)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn each_business_keeps_its_own_reviewers_and_limits() {
    let pool = crate::infrastructure::settings_test_pool().await;
    let service = service(pool.clone());
    let mut owner = member(1, &[]);
    owner.effective_access.as_mut().unwrap().is_owner = true;
    let mut admin = member(2, &[]);
    admin.effective_access.as_mut().unwrap().is_admin = true;
    let view = member(1, &[VIEW]);
    let manage = member(1, &[MANAGE]);

    let options = json!([{"user_id":"31","name":"Maya"},{"user_id":"32","name":"Rana"}]);
    let none = json!({"reviewer_ids": [], "options": options});
    assert_eq!(call(&service, &view, REVIEWERS, &[], None, 200).await, none);
    let rana = json!({"reviewer_ids": ["32"], "options": options});
    let body = r#"{"business_id":2,"reviewer_ids":["32","32"]}"#;
    assert_eq!(
        call(&service, &manage, REVIEWERS, &[], Some(body), 200).await,
        rana
    );
    let body = r#"{"reviewer_ids":["32","41"]}"#;
    call(&service, &owner, REVIEWERS, &[], Some(body), 400).await;
    assert_eq!(call(&service, &view, REVIEWERS, &[], None, 200).await, rana);
    let theirs = call(&service, &admin, REVIEWERS, &[], None, 200).await;
    assert_eq!(theirs["reviewer_ids"], json!([]));
    assert_eq!(theirs["options"], json!([{"user_id":"41","name":"Karim"}]));

    let default =
        json!({"voids_per_shift":3,"short_close":"5.00","currency":"USD","edits_after_close":true});
    assert_eq!(call(&service, &view, LIMITS, &[], None, 200).await, default);
    // 5 LBP would flag every close, so that business starts without an amount.
    let pounds = json!({"voids_per_shift":3,"currency":"LBP","edits_after_close":true});
    assert_eq!(call(&service, &admin, LIMITS, &[], None, 200).await, pounds);
    let saved = json!({"voids_per_shift":5,"short_close":"7.50","currency":"USD","edits_after_close":false});
    assert_eq!(
        call(&service, &manage, LIMITS, &[], Some(SOME), 200).await,
        saved
    );
    call(&service, &admin, LIMITS, &[], Some(SOME), 400).await;
    assert_eq!(call(&service, &admin, LIMITS, &[], None, 200).await, pounds);
    let off = r#"{"currency":"LBP","edits_after_close":true}"#;
    assert_eq!(
        call(&service, &admin, LIMITS, &[], Some(off), 200).await,
        json!({"currency":"LBP","edits_after_close":true})
    );

    // Other settings writes leave both alone.
    let legacy = "/pos/settings/v1/settings";
    let theme = r#"{"theme":"light","register_reviewers":[],"register_flag_limits":{}}"#;
    let answer = call(&service, &owner, legacy, &[], Some(theme), 200).await;
    assert!(!answer.to_string().contains("reviewer") && !answer.to_string().contains("limit"));
    let types = "/hub/business/v1/register-types";
    let drop = r#"{"enabled_types":["drop"]}"#;
    call(&service, &owner, types, &[], Some(drop), 200).await;
    assert_eq!(
        call(&service, &owner, REVIEWERS, &[], None, 200).await,
        rana
    );
    assert_eq!(call(&service, &owner, LIMITS, &[], None, 200).await, saved);

    call(&service, &owner, REVIEWERS, &[], Some(CLEAR), 200).await;
    assert_eq!(stored(&pool, 1, "register_reviewers").await, None);

    // Someone who lost the permission is left out and does not block a save.
    sqlx::query(
        "UPDATE pos_business_settings SET register_reviewers='[31,99]' WHERE business_id=1",
    )
    .execute(&pool)
    .await
    .unwrap();
    let left = call(&service, &view, REVIEWERS, &[], None, 200).await;
    assert_eq!(left["reviewer_ids"], json!(["31"]));
}
