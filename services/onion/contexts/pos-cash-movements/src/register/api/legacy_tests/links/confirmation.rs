use super::*;
use onion_platform::idempotency::{idempotency_middleware, IdempotencyState};

pub(super) const ROUTE: &str = "/pos/cash/v1/legacy-links/confirm";

fn app(service: Arc<Register>) -> Router {
    router(Arc::into_inner(service).unwrap()).layer(axum::middleware::from_fn_with_state(
        Arc::new(IdempotencyState::new(None)),
        idempotency_middleware,
    ))
}

async fn confirm(app: &Router, device: &AuthUser, body: &Value) -> StatusCode {
    let response = query_link(app, device.clone(), body, ROUTE).await;
    let status = response.status();
    assert_eq!(response.headers()["cache-control"], "no-store");
    if status == StatusCode::OK {
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let result: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            result,
            json!({"movement_id":body["movement_id"],"queue_id":body["queue_id"],"duplicate":true})
        );
    }
    status
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn lost_reply_survives_a_terminal_move_without_authorizing_a_new_link() -> sqlx::Result<()> {
    let pool = fixtures().await?;
    let device = member("pos:orders:view", "2", None);
    let manager = member(APPROVE, "2", Some("2"));
    let s = service(&pool, manager.clone());
    let body = request(&s);
    let api = app(service(&pool, manager));
    let counts = || {
        sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT (SELECT COUNT(*) FROM pos_cash_movements WHERE business_id=1),
                (SELECT COUNT(*) FROM pos_outbox WHERE business_id=1),
                (SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1)",
        )
        .fetch_one(&pool)
    };
    assert_eq!(confirm(&api, &device, &body).await, StatusCode::CONFLICT);
    assert_eq!(counts().await?, (3, 0, 0));
    send(&s, device.clone(), &body).await.unwrap();
    let mut fresh = body.clone();
    fresh["movement_id"] = "33".into();
    fresh["queue_id"] = "cm_b".into();
    for (branch, active) in [(3, true), (2, false)] {
        sqlx::query(
            "UPDATE pos_terminals SET branch_id=?,is_active=? WHERE business_id=1 AND id=12",
        )
        .bind(branch)
        .bind(active)
        .execute(&pool)
        .await?;
        assert_eq!(confirm(&api, &device, &body).await, StatusCode::OK);
        for link in [&fresh, &body] {
            assert_eq!(
                send(&s, device.clone(), link).await,
                Err(StatusCode::CONFLICT)
            );
        }
        assert_eq!(confirm(&api, &device, &fresh).await, StatusCode::CONFLICT);
    }
    for (field, value) in [
        ("reason", "Different reason"),
        ("amount", "1.256"),
        ("currency", "USD"),
        ("evidence", "Different slip"),
        ("movement_id", "33"),
        ("queue_id", "cm_b"),
        ("type", "cash_in"),
        ("terminal_id", "13"),
        ("session_id", "23"),
    ] {
        let mut other = body.clone();
        other[field] = value.into();
        assert_eq!(confirm(&api, &device, &other).await, StatusCode::CONFLICT);
    }
    sqlx::query("UPDATE pos_users SET is_active=0 WHERE business_id=1 AND id=19")
        .execute(&pool)
        .await?;
    assert_eq!(confirm(&api, &device, &body).await, StatusCode::FORBIDDEN);
    sqlx::query("UPDATE pos_users SET is_active=1 WHERE business_id=1 AND id=19")
        .execute(&pool)
        .await?;
    assert_eq!(confirm(&api, &device, &body).await, StatusCode::OK);
    assert_eq!(counts().await?, (3, 0, 2));
    sqlx::query(
        "UPDATE pos_audit_log SET details=JSON_SET(details,'$.amount','9.000')
                 WHERE business_id=1 AND history_key='cash.legacy.queue:cm_a'",
    )
    .execute(&pool)
    .await?;
    assert_eq!(confirm(&api, &device, &body).await, StatusCode::CONFLICT);
    sqlx::query("UPDATE pos_audit_log SET details=NULL WHERE business_id=1 AND history_key='cash.legacy.queue:cm_a'")
        .execute(&pool).await?;
    assert_eq!(confirm(&api, &device, &body).await, StatusCode::CONFLICT);
    sqlx::query(
        "DELETE FROM pos_audit_log WHERE business_id=1 AND history_key='cash.legacy.queue:cm_a'",
    )
    .execute(&pool)
    .await?;
    assert_eq!(confirm(&api, &device, &body).await, StatusCode::CONFLICT);
    assert_eq!(counts().await?, (3, 0, 1));
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn confirmation_requires_original_session_and_current_grants() -> sqlx::Result<()> {
    let pool = fixtures().await?;
    let owner = actor(1, true, false, None);
    let s = service(&pool, owner.clone());
    let body = request(&s);
    send(&s, owner.clone(), &body).await.unwrap();
    let api = app(s);
    let other = actor(2, true, false, None);
    assert_eq!(confirm(&api, &other, &body).await, StatusCode::FORBIDDEN);
    let south = service(&pool, other.clone());
    let mut foreign = body.clone();
    foreign["business_id"] = "2".into();
    foreign["branch_id"] = "4".into();
    foreign["session_id"] = "24".into();
    foreign["terminal_id"] = "14".into();
    foreign["movement_id"] = "34".into();
    foreign["operator_token"] = south.gate.issue(2, 4, 9, 20, 7).unwrap().0.into();
    let south_api = app(service(&pool, other.clone()));
    assert_eq!(
        confirm(&south_api, &other, &foreign).await,
        StatusCode::CONFLICT
    );
    send(&south, other.clone(), &foreign).await.unwrap();
    assert_eq!(confirm(&south_api, &other, &foreign).await, StatusCode::OK);
    assert_eq!(confirm(&api, &owner, &body).await, StatusCode::OK);
    let mut new_roster = body.clone();
    new_roster["operator_token"] = south.gate.issue(1, 2, 9, 23, 7).unwrap().0.into();
    sqlx::query("UPDATE pos_users SET id=23 WHERE business_id=1 AND id=19")
        .execute(&pool)
        .await?;
    assert_eq!(
        confirm(&api, &owner, &new_roster).await,
        StatusCode::CONFLICT
    );
    sqlx::query("UPDATE pos_users SET id=19 WHERE business_id=1 AND id=23")
        .execute(&pool)
        .await?;
    for manager in [
        actor(1, false, false, Some("2")),
        member(APPROVE, "2", None),
        member(APPROVE, "3", Some("2")),
    ] {
        assert_eq!(
            confirm(&app(service(&pool, manager)), &owner, &body).await,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        confirm(&api, &member("pos:cash:drop", "2", None), &body).await,
        StatusCode::FORBIDDEN
    );
    for manager in [
        owner.clone(),
        actor(1, false, true, None),
        member(APPROVE, "2", Some("2")),
    ] {
        assert_eq!(
            confirm(&app(service(&pool, manager)), &owner, &body).await,
            StatusCode::OK
        );
    }
    for changed in ["staff_id=8", "terminal_id=13", "location_id=3"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE pos_sessions SET {changed} WHERE business_id=1 AND id=22"
        )))
        .execute(&pool)
        .await?;
        assert_eq!(confirm(&api, &owner, &body).await, StatusCode::CONFLICT);
        sqlx::query("UPDATE pos_sessions SET staff_id=7,terminal_id=12,location_id=2 WHERE business_id=1 AND id=22")
            .execute(&pool).await?;
    }
    sqlx::query(
        "UPDATE pos_sessions SET terminal_id=NULL,location_id=NULL WHERE business_id=1 AND id=22",
    )
    .execute(&pool)
    .await?;
    for (manager, expected) in [
        (member(APPROVE, "2", Some("")), StatusCode::CONFLICT),
        (member(APPROVE, "", Some("2")), StatusCode::CONFLICT),
        (member(APPROVE, "", Some("")), StatusCode::OK),
    ] {
        assert_eq!(
            confirm(&app(service(&pool, manager)), &owner, &body).await,
            expected
        );
    }
    Ok(())
}
