use super::*;
use serde_json::json;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn close_counts_name_the_register_only_when_the_location_owns_it() -> sqlx::Result<()> {
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new_with_base_currency(
            pool.clone(),
            Arc::new(Tenant),
        )),
        Arc::new(Tenant),
    ));
    sqlx::raw_sql(
        "INSERT INTO pos_locations (id,owner_id,business_id,name,currency)
          VALUES (4,7,1,'Till','USD'),(5,7,1,'Other','USD');
         INSERT INTO pos_terminals (id,business_id,branch_id,name)
          VALUES (21,1,4,'Front'),(22,1,5,'Elsewhere'),(23,2,4,'Stranger');",
    )
    .execute(&pool)
    .await?;
    for (session, sent, kept) in [
        (10, Some("21"), Some(21)),
        (11, Some("22"), None),
        (12, Some("23"), None),
        (13, None, None),
    ] {
        sqlx::query(
            "INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,opening_cash,status)
             VALUES (?,7,1,7,4,45,'open')",
        )
        .bind(session)
        .execute(&pool)
        .await?;
        let mut payload = json!({
            "mode":"verified_current","expected_staff_id":"7","locationless":false,
            "expected_location_id":"4","closing_float":45
        });
        if let Some(register) = sent {
            payload["terminal_id"] = json!(register);
        }
        let response = bound_close_session(
            State(service.clone()),
            Extension(drawer_user(&[4], Some(&[4]))),
            Path(session.to_string()),
            axum::http::Request::builder()
                .header("X-Business-Id", "1")
                .body(axum::body::Body::from(payload.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "{payload}");
        let recorded: Option<i64> = sqlx::query_scalar(
            "SELECT terminal_id FROM pos_audit_log
             WHERE business_id=1 AND session_id=? AND action='session.close.counted'",
        )
        .bind(session)
        .fetch_one(&pool)
        .await?;
        assert_eq!(recorded, kept, "{payload}");
    }
    Ok(())
}
