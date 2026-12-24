use super::*;
use crate::{
    application::SessionsService,
    domain::{CloseSessionInput, SessionError},
    infrastructure::SqlxSessionRepository,
};
use onion_platform::{auth::AuthUser, tenant::TenantResolver};
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};
use std::sync::Arc;

const MANIFEST: &str = r#"{
  "business_id": 1,
  "session_id": 11,
  "staff_id": 7,
  "location_id": 4,
  "closed_at": "2024-02-03T04:05:06Z",
  "counts": [
    {"id": 20, "created_at": "2024-02-03T04:05:06Z", "currency": "EUR", "expected": "9.00", "counted": "8.00", "difference": "-1.00"},
    {"id": 21, "created_at": "2024-02-03T04:05:06Z", "currency": "KWD", "expected": "1.235", "counted": null, "difference": null},
    {"id": 22, "created_at": "2024-02-03T04:05:06Z", "currency": "JPY", "expected": "2", "counted": "0", "difference": "-2"}
  ]
}
"#;

struct Tenant;
#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}

async fn fixture() -> sqlx::Result<MySqlPool> {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql(include_str!("../../../api/fixtures.sql"))
        .execute(&pool)
        .await?;
    sqlx::raw_sql("INSERT INTO pos_sessions (id,owner_id,business_id,staff_id,location_id,status,closed_at)
        VALUES (11,7,1,7,4,'closed','2024-02-03 04:05:06');
        INSERT INTO pos_session_close_counts (id,business_id,session_id,currency,expected,counted,difference,created_at)
        VALUES (20,1,11,'EUR',9,8,-1,'2024-02-03 04:05:06'), (21,1,11,'KWD',1.235,NULL,NULL,'2024-02-03 04:05:06'),
               (22,1,11,'JPY',2,0,-2,'2024-02-03 04:05:06');
        INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,recorded_by_user_id,
            action,entity_type,entity_id,history_key,created_at)
        VALUES (1,4,11,7,7,'session.close.counted','session',11,'session.close.counted:11:EUR','2024-02-03 04:05:07'),
               (2,4,11,7,7,'session.close.counted','session',11,'session.close.counted:11:KWD','2024-02-03 04:05:07');")
        .execute(&pool).await?;
    Ok(pool)
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn legacy_repair_survives_revocation_and_interrupted_delivery() -> sqlx::Result<()> {
    let pool = fixture().await?;
    let service = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    let user = AuthUser {
        business_id: 1,
        user_id: 7,
        ..Default::default()
    };
    let input = CloseSessionInput {
        business_id: 1,
        id: 11,
        staff_id: 7,
        owner_id: 7,
        closing_float: 8.0,
        ..Default::default()
    };
    assert!(matches!(
        service.close(&user, input).await,
        Err(SessionError::PermissionDenied)
    ));

    let mut conn = pool.acquire().await?;
    super::super::repair_due_history(&mut conn).await.unwrap();
    sqlx::query("ALTER TABLE pos_audit_log ADD CONSTRAINT reject_last CHECK (business_id <> 1 OR history_key <> 'session.close.counted:11:KWD')")
        .execute(&mut *conn).await?;
    assert!(apply(&mut conn, &parse(1, MANIFEST.as_bytes()).unwrap())
        .await
        .is_err());
    assert_eq!(own_events(&mut conn).await?, 1);
    sqlx::query("ALTER TABLE pos_audit_log DROP CHECK reject_last")
        .execute(&mut *conn)
        .await?;
    for expected in [2, 0] {
        let approved = parse(1, MANIFEST.as_bytes()).unwrap();
        assert_eq!(apply(&mut conn, &approved).await.unwrap(), expected);
        assert_eq!(own_events(&mut conn).await?, 3);
    }
    let preserved: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE session_id=11
        AND ((business_id=1 AND history_key='session.close.counted:11:EUR') OR
             (business_id=2 AND history_key='session.close.counted:11:KWD'))
        AND after_state IS NULL AND created_at='2024-02-03 04:05:07'",
    )
    .fetch_one(&mut *conn)
    .await?;
    assert_eq!(preserved, 2);
    let delivered: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log
        WHERE business_id=1 AND session_id=11 AND history_key='session.close.counted:11:KWD'
        AND employee_id=7 AND recorded_by_user_id=7 AND branch_id=4
        AND created_at='2024-02-03 04:05:06'
        AND after_state=JSON_OBJECT('currency','KWD','expected','1.235')",
    )
    .fetch_one(&mut *conn)
    .await?;
    assert_eq!(delivered, 1);
    Ok(())
}

async fn own_events(conn: &mut MySqlConnection) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=11")
        .fetch_one(conn)
        .await
}

#[test]
fn requires_explicit_amount_evidence_and_independent_business() {
    assert!(parse(2, MANIFEST.as_bytes()).is_err());
    for bad in [
        MANIFEST.replace("\"counted\": null,", ""),
        MANIFEST.replace(", \"difference\": null", ""),
        MANIFEST.replace("\"expected\": \"9.00\"", "\"expected\": 9"),
        MANIFEST.replace("\"staff_id\": 7", "\"staff_id\": 7, \"staff_id\": 7"),
        MANIFEST.replace("\"location_id\": 4", "\"location_id\": 0"),
        MANIFEST.replace("\"business_id\": 1", "\"business_id\": 1, \"force\": true"),
    ] {
        assert!(parse(1, bad.as_bytes()).is_err());
    }
    assert!(parse(1, &vec![0; MAX_MANIFEST_BYTES + 1]).is_err());
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn rejects_inexact_or_partial_evidence_without_inserting() -> sqlx::Result<()> {
    let pool = fixture().await?;
    let mut conn = pool.acquire().await?;
    for change in [
        ("staff_id", "7", "8"),
        ("location_id", "4", "5"),
        (
            "closed_at",
            "\"2024-02-03T04:05:06Z\"",
            "\"2024-02-03T04:05:07Z\"",
        ),
        ("id", "21", "22"),
        ("currency", "\"EUR\"", "\"eur\""),
        ("expected", "\"1.235\"", "\"1.23\""),
        ("counted", "null", "\"0.000\""),
        ("difference", "\"-1.00\"", "\"1.00\""),
    ] {
        let bad = MANIFEST.replace(
            &format!("\"{}\": {}", change.0, change.1),
            &format!("\"{}\": {}", change.0, change.2),
        );
        assert!(
            apply(&mut conn, &parse(1, bad.as_bytes()).unwrap())
                .await
                .is_err(),
            "{}",
            change.0
        );
    }
    let mut missing = parse(1, MANIFEST.as_bytes()).unwrap();
    missing.counts.pop();
    assert!(apply(&mut conn, &missing).await.is_err());
    assert_eq!(own_events(&mut conn).await?, 1);
    Ok(())
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn refuses_snapshot_rows_and_conflicting_delivery_without_overwrite() -> sqlx::Result<()> {
    for mutation in [
        "UPDATE pos_session_close_counts SET history_actor_id=7 WHERE business_id=1 AND session_id=11 AND id=22",
        "UPDATE pos_session_close_counts SET history_due_at=NOW() WHERE business_id=1 AND session_id=11 AND id=21",
        "UPDATE pos_session_close_counts SET expected=9.001 WHERE business_id=1 AND session_id=11 AND id=20",
        "UPDATE pos_sessions SET status='open' WHERE business_id=1 AND id=11",
        "UPDATE pos_sessions SET closed_at=NULL WHERE business_id=1 AND id=11",
        "UPDATE pos_audit_log SET branch_id=5 WHERE business_id=1 AND session_id=11",
        "UPDATE pos_audit_log SET recorded_by_user_id=NULL WHERE business_id=1 AND session_id=11",
        "UPDATE pos_audit_log SET after_state=JSON_OBJECT('currency','JPY') WHERE business_id=1 AND session_id=11",
        "UPDATE pos_audit_log SET history_key=NULL WHERE business_id=1 AND session_id=11",
        "UPDATE pos_audit_log SET history_key='session.close.counted:11:eur' WHERE business_id=1 AND session_id=11",
        "UPDATE pos_audit_log SET created_at='2024-02-03 04:05:05' WHERE business_id=1 AND session_id=11",
    ] {
        let pool=fixture().await?;
        let mut conn=pool.acquire().await?;
        sqlx::query(mutation).execute(&mut *conn).await?;
        assert!(apply(&mut conn,&parse(1,MANIFEST.as_bytes()).unwrap()).await.is_err(),"{mutation}");
        assert_eq!(own_events(&mut conn).await?,1);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn verifies_count_and_history_pages_before_writing() -> sqlx::Result<()> {
    let pool = fixture().await?;
    let mut conn = pool.acquire().await?;
    let mut approved = parse(1, MANIFEST.as_bytes()).unwrap();
    let currencies="AED AFN ALL AMD ANG AOA ARS AUD AWG AZN BAM BBD BDT BGN BHD BIF BMD BND BOB BRL BSD BTN BWP BYN BZD CAD CDF CHF CLP CNY COP CRC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB FJD FKP GBP GEL GHS GIP GMD GNF GTQ GYD HKD HNL";
    for code in currencies
        .split_ascii_whitespace()
        .filter(|code| is_cash_currency(code))
    {
        let id=sqlx::query("INSERT INTO pos_session_close_counts
        (business_id,session_id,currency,expected,created_at) VALUES(1,11,?,0,'2024-02-03 04:05:06')")
        .bind(code).execute(&mut *conn).await?.last_insert_id();
        approved.counts.push(Count {
            id: id.try_into().unwrap(),
            created_at: approved.closed_at.clone(),
            currency: code.into(),
            expected: crate::domain::CurrencyAmount(0).format(crate::domain::minor_units(code)),
            counted: None,
            difference: None,
        });
    }
    assert!(approved.counts.len() > PAGE);
    let last = approved.counts.pop().unwrap();
    assert!(apply(&mut conn, &approved).await.is_err());
    assert_eq!(own_events(&mut conn).await?, 1);
    approved.counts.push(last);
    assert_eq!(
        apply(&mut conn, &approved).await.unwrap(),
        approved.counts.len() - 1
    );
    assert_eq!(apply(&mut conn, &approved).await.unwrap(), 0);
    Ok(())
}
