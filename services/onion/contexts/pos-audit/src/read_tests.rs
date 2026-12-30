use crate::{api::list, application::History, slip_tests::history};
use axum::{
    extract::{RawQuery, Request, State},
    http::StatusCode,
    Extension,
};
use onion_platform::{
    auth::AuthUser,
    authorization::{EffectiveAccess, EffectiveAppAccess, Scope, APP_POS},
};
use serde_json::Value;
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};
use std::sync::Arc;

const OURS: i64 = 99_352_001;
const THEIRS: i64 = 99_352_002;
const DAYS: &str = "from=2026-12-01T00:00:00Z&to=2026-12-02T00:00:00Z";

/// Reads the whole History of a business, or of these locations only.
fn manager(business: i64, locations: &[i64]) -> AuthUser {
    let view = "pos:history:view";
    let mut app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        permissions: vec![view.into()],
        ..Default::default()
    };
    app.permission_scopes.insert(
        view.into(),
        locations
            .iter()
            .map(|id| Scope {
                scope_type: "pos_location".into(),
                id: id.to_string(),
            })
            .collect(),
    );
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

async fn cleanup(pool: &MySqlPool) {
    for sql in [
        "DELETE FROM pos_audit_log WHERE business_id IN (?,?)",
        "DELETE FROM pos_terminals WHERE business_id IN (?,?)",
        "DELETE FROM pos_locations WHERE business_id IN (?,?)",
        "DELETE FROM businesses WHERE id IN (?,?)",
    ] {
        sqlx::query(sql)
            .bind(OURS)
            .bind(THEIRS)
            .execute(pool)
            .await
            .unwrap();
    }
}

/// A location of the business with a till.
async fn place(pool: &MySqlPool, business: i64) -> (i64, i64) {
    let location = sqlx::query(
        "INSERT INTO pos_locations (business_id,owner_id,name,currency) VALUES (?,?,'Cafe','USD')",
    )
    .bind(business)
    .bind(business)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_id() as i64;
    let till =
        sqlx::query("INSERT INTO pos_terminals (business_id,branch_id,name) VALUES (?,?,'Till')")
            .bind(business)
            .bind(location)
            .execute(pool)
            .await
            .unwrap()
            .last_insert_id() as i64;
    (location, till)
}

async fn get(service: &Arc<History>, user: &AuthUser, query: &str) -> Result<Value, StatusCode> {
    let response = list(
        State(service.clone()),
        Extension(user.clone()),
        RawQuery(Some(format!("{DAYS}&{query}"))),
        Request::new(axum::body::Body::empty()),
    )
    .await
    .map_err(|refused| refused.status())?;
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    Ok(serde_json::from_slice(&bytes).unwrap())
}

/// Every line from this place in the list on, page by page, as an export reads
/// them, and the cursor of each page.
async fn export(
    service: &Arc<History>,
    user: &AuthUser,
    query: &str,
    from: &str,
) -> (Vec<String>, Vec<String>) {
    let (mut notes, mut cursors) = (Vec::new(), Vec::new());
    let mut cursor = from.to_string();
    loop {
        let page = get(service, user, &format!("{query}&limit=2&cursor={cursor}"))
            .await
            .unwrap();
        for line in page["logs"].as_array().into_iter().flatten() {
            notes.push(line["note"].as_str().unwrap().to_string());
        }
        cursor = page["next_cursor"].as_str().unwrap_or_default().to_string();
        if cursor.is_empty() {
            return (notes, cursors);
        }
        cursors.push(cursor.clone());
        assert!(cursors.len() < 20, "cursor did not advance");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn list_and_export_never_leave_the_business_or_the_granted_location() {
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let _turn = crate::flag_tests::TURN.lock().await;
    cleanup(&pool).await;
    for business in [OURS, THEIRS] {
        sqlx::query("INSERT INTO businesses (id,name,owner_id,currency,timezone) VALUES (?,?,?,'USD','UTC')")
            .bind(business)
            .bind(format!("Read test {business}"))
            .bind(business)
            .execute(&pool)
            .await
            .unwrap();
    }
    let (granted, granted_till) = place(&pool, OURS).await;
    let (other, other_till) = place(&pool, OURS).await;
    let (theirs, their_till) = place(&pool, THEIRS).await;
    // The lines take turns, so every page border falls between lines that may
    // not be read. The last one names our location in the other business: only
    // the business tells it apart.
    for turn in 0..5 {
        for (business, location, till, note) in [
            (OURS, granted, granted_till, "granted"),
            (OURS, other, other_till, "other location"),
            (THEIRS, theirs, their_till, "other business"),
            (THEIRS, granted, granted_till, "other business"),
        ] {
            sqlx::query(
                "INSERT INTO pos_audit_log (business_id,branch_id,terminal_id,employee_id,action,entity_type,note,after_state,created_at)
                 VALUES (?,?,?,17,'register.entry.recorded','register_entry',?,'{\"amount\":\"5.00\",\"currency\":\"USD\"}','2026-12-01 09:00:00' + INTERVAL ? MINUTE)",
            )
            .bind(business)
            .bind(location)
            .bind(till)
            .bind(note)
            .bind(turn)
            .execute(&pool)
            .await
            .unwrap();
        }
    }
    let service = history(pool.clone());
    let ours = manager(OURS, &[granted]);
    let whole_business = manager(OURS, &[]);
    let only = |lines: Vec<String>, count: usize| {
        assert_eq!(lines, vec!["granted"; count]);
    };

    // With or without the location, and with filters, to the last page.
    for query in [
        String::new(),
        format!("location_id={granted}"),
        "min_amount=1&max_amount=9&currency=USD".into(),
        "group=register".into(),
        "employee_id=17".into(),
    ] {
        only(export(&service, &ours, &query, "").await.0, 5);
    }

    // A page mark from someone who reads more opens nothing more.
    let (all, their_marks) = export(&service, &manager(THEIRS, &[]), "", "").await;
    assert_eq!(all, vec!["other business"; 10]);
    let (all, wider_marks) = export(&service, &whole_business, "", "").await;
    assert_eq!(all.len(), 10);
    assert!(!all.contains(&"other business".to_string()));
    let mut most = 0;
    for mark in their_marks.iter().chain(&wider_marks) {
        for query in [String::new(), format!("location_id={granted}")] {
            let (lines, _) = export(&service, &ours, &query, mark).await;
            let count = lines.len();
            assert!(count <= 5);
            only(lines, count);
            most = most.max(count);
        }
    }
    assert!(most > 0, "no mark was read from");

    // Asking for the other location is refused, and another business's is not
    // even known, on the first page and on a later one.
    for cursor in ["", wider_marks[0].as_str()] {
        for (user, query, answer) in [
            (&ours, format!("location_id={other}"), StatusCode::FORBIDDEN),
            (
                &ours,
                format!("location_id={theirs}"),
                StatusCode::NOT_FOUND,
            ),
            (
                &whole_business,
                format!("location_id={theirs}"),
                StatusCode::NOT_FOUND,
            ),
            (
                &whole_business,
                format!("terminal_id={their_till}"),
                StatusCode::NOT_FOUND,
            ),
        ] {
            let asked = format!("{query}&cursor={cursor}");
            assert_eq!(get(&service, user, &asked).await, Err(answer), "{query}");
        }
    }
    // Our own till at the other location exists, and answers nothing.
    let till = format!("terminal_id={other_till}");
    only(export(&service, &ours, &till, "").await.0, 0);
    cleanup(&pool).await;
}
