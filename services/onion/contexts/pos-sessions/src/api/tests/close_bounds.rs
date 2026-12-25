use super::*;
use crate::domain::{build_close_counts, CurrencyCount};
use serde_json::{json, Value};

#[test]
fn base_close_checks_rounded_count_expected_and_difference() {
    let mut cash = SessionCash {
        currency: "KWD".into(),
        ..Default::default()
    };
    let max = 999_999_999_999_999;
    let close = |cash: &SessionCash, amount| build_close_counts(cash, CurrencyAmount(amount), &[]);
    assert_eq!(
        close(&cash, max * 10 + 4).unwrap()[0].counted,
        Some(CurrencyAmount(max * 10 + 4))
    );
    assert!(matches!(
        close(&cash, max * 10 + 5),
        Err(SessionError::InvalidClose(_))
    ));
    cash.paid_outs = max;
    assert_eq!(
        close(&cash, 0).unwrap()[0].difference,
        Some(CurrencyAmount(max * 10))
    );
    assert!(matches!(
        close(&cash, 5),
        Err(SessionError::InvalidClose(_))
    ));
    cash.paid_outs = 0;
    cash.opening_float = max;
    assert_eq!(
        close(&cash, 0).unwrap()[0].difference,
        Some(CurrencyAmount(-max * 10))
    );
    cash.cash_sales = i64::MAX;
    cash.cash_refunds = i64::MAX;
    assert_eq!(
        close(&cash, 0).unwrap()[0].expected,
        CurrencyAmount(max * 10)
    );
    cash.cash_refunds = 0;
    for more in [1, i64::MAX, i64::MIN] {
        cash.cash_sales = more;
        assert!(matches!(
            close(&cash, max * 10),
            Err(SessionError::InvalidClose(_))
        ));
    }
}

#[test]
fn foreign_close_checks_even_uncounted_and_offsetting_amounts() {
    let mut cash = SessionCash {
        currency: "USD".into(),
        ..Default::default()
    };
    let maximum = CurrencyAmount::parse("9999999999999.999").unwrap();
    cash.add_other("KWD", maximum, CurrencyAmount(0));
    let close = |cash: &SessionCash, counts: &[CurrencyCount]| {
        build_close_counts(cash, CurrencyAmount(0), counts)
    };
    let uncounted = close(&cash, &[]).unwrap();
    assert_eq!(uncounted[1].expected, maximum);
    assert_eq!(uncounted[1].difference, None);
    let count = CurrencyCount {
        currency: "KWD".into(),
        counted: CurrencyAmount(maximum.0 + 1),
    };
    assert!(matches!(
        close(&cash, &[count]),
        Err(SessionError::InvalidClose(_))
    ));
    cash.add_other("KWD", CurrencyAmount(1), CurrencyAmount(0));
    assert!(matches!(
        close(&cash, &[]),
        Err(SessionError::InvalidClose(_))
    ));
    cash.other_currencies[0].cash_in = CurrencyAmount(i64::MIN);
    cash.other_currencies[0].cash_out = CurrencyAmount(1);
    assert!(matches!(
        close(&cash, &[]),
        Err(SessionError::InvalidClose(_))
    ));
}

async fn body(response: Response, status: StatusCode) -> Value {
    assert_eq!(response.status(), status);
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn invalid_close_leaves_no_counts_and_allows_corrected_retry() -> sqlx::Result<()> {
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    ));
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name,currency)
           VALUES (4,7,1,'Till','KWD'),(5,7,2,'Other','USD');
         INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,status)
           VALUES (10,7,1,7,4,'open'),(11,7,2,7,5,'open');
         INSERT INTO pos_cash_movements
           (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,from_place_id,to_place)
           VALUES (1,4,10,7,'cash_out',1,'BHD','drawer',10,'outside'),
                  (1,4,10,7,'cash_out',1,'KWD','drawer',10,'outside'),
                  (2,5,10,7,'cash_out',2,'BHD','drawer',10,'outside')"
    ).execute(&pool).await?;
    let send = |user, mode: &str, closing: f64, counted: f64| {
        let payload = json!({"mode":mode,"expected_staff_id":"7","locationless":false,
          "expected_location_id":"4","closing_float":closing,
          "counts":[{"currency":"BHD","counted":counted}]});
        bound_close_session(
            State(service.clone()),
            Extension(user),
            Path("10".into()),
            Request::builder()
                .header("X-Business-Id", "1")
                .body(axum::body::Body::from(payload.to_string()))
                .unwrap(),
        )
    };
    let current = "verified_current";
    let blind = drawer_user(&[4], None);
    let mut denied = blind.clone();
    denied.effective_access.as_mut().unwrap().apps[0]
        .permissions
        .retain(|p| p != "pos:orders:create");
    assert_eq!(
        send(denied.clone(), current, 100_000_000., 0.)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let invalid = json!({"message":"invalid session close: amount outside supported range"});
    for (owner, admin) in [(true, false), (false, true), (false, false)] {
        let mut user = if owner || admin {
            denied.clone()
        } else {
            blind.clone()
        };
        let access = user.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        for (closing, counted) in [(0., 9_999_999_999_999.), (9_999_999_999_999.99, 0.)] {
            assert_eq!(
                body(
                    send(user.clone(), current, closing, counted).await,
                    StatusCode::BAD_REQUEST
                )
                .await,
                invalid
            );
        }
    }
    let still_open:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pos_sessions WHERE business_id=1 AND id=10 AND status='open'
        AND closing_cash IS NULL AND cash_difference IS NULL AND expected_cash IS NULL AND closed_at IS NULL")
        .fetch_one(&pool).await?;
    assert_eq!(still_open, 1);
    let rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_session_close_counts WHERE business_id=1 AND session_id=10",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(rows, 0);
    let events = || {
        sqlx::query_scalar::<_,i64>("SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=10 AND action='session.close.counted'").fetch_one(&pool)
    };
    assert_eq!(events().await?, 0);

    let corrected = send(blind, current, 150_000_000.994, 9_999_999_999_998.).await;
    assert_eq!(
        body(corrected, StatusCode::OK).await,
        json!({"message":"Session closed successfully","replayed":false})
    );
    let stored:(String,String,String)=sqlx::query_as("SELECT CAST(closing_cash AS CHAR), CAST(expected_cash AS CHAR), CAST(cash_difference AS CHAR)
        FROM pos_sessions WHERE business_id=1 AND id=10 AND status='closed'").fetch_one(&pool).await?;
    assert_eq!(
        stored,
        (
            "150000000.99".into(),
            "-1.00".into(),
            "150000001.99".into()
        )
    );
    let replay = send(
        drawer_user(&[4], Some(&[4])),
        "closed_only",
        100_000_000.,
        0.,
    )
    .await;
    let ack = body(replay, StatusCode::OK).await;
    assert_eq!(ack["replayed"], true);
    assert_eq!(ack["counts"][0]["counted"], 150_000_000.994);
    assert_eq!(ack["counts"][1]["difference"], 9_999_999_999_999.);
    assert_eq!(events().await?, 2);
    assert!(service.get(2, 11).await.unwrap().is_open());
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn legacy_close_checks_expected_when_the_count_and_difference_fit() -> sqlx::Result<()> {
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    ));
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name,currency) VALUES (4,7,1,'Till','USD');
         INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,status,opening_cash)
           VALUES (10,7,1,7,4,'open',9999999999999.99);
         INSERT INTO pos_cash_movements
           (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,to_place,to_place_id)
           VALUES (1,4,10,7,'cash_in',0.01,'USD','outside','drawer',10)"
    ).execute(&pool).await?;
    let response = close_session(
        State(service.clone()),
        Extension(drawer_user(&[4], None)),
        Path("10".into()),
        Request::new(axum::body::Body::from(
            json!({"closing_float":1}).to_string(),
        )),
    )
    .await;
    assert_eq!(
        body(response, StatusCode::BAD_REQUEST).await,
        json!({"message":"invalid session close: amount outside supported range"})
    );
    assert!(service.get(1, 10).await.unwrap().is_open());
    Ok(())
}
