use crate::{application::History, infrastructure::Logs, slip::record};
use axum::{extract::State, http::StatusCode, Extension};
use onion_platform::{
    auth::AuthUser,
    authorization::{EffectiveAccess, EffectiveAppAccess, Scope, APP_POS},
    tenant::TenantResolver,
};
use onion_pos_orders::application::{resume::Gate, Orders};
use serde_json::{json, Value};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};
use std::sync::Arc;

const NORTH: i64 = 99_351_001;
const SOUTH: i64 = 99_351_002;

struct Access;
#[async_trait::async_trait]
impl TenantResolver for Access {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}
#[async_trait::async_trait]
impl onion_pos_orders::application::resume::EmployeeAccess for Access {
    async fn load_employee(&self, _: i64, _: i64) -> Option<AuthUser> {
        panic!("unexpected employee lookup")
    }
}

pub(crate) fn history(pool: MySqlPool) -> Arc<History> {
    Arc::new(History {
        tenant: Arc::new(Access),
        orders: Orders {
            repository: Arc::new(onion_pos_orders::infrastructure::SqlOrders(pool.clone())),
            backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
        },
        gate: Arc::new(Gate::new("", Arc::new(Access))),
        logs: Logs(pool),
    })
}

/// A device account; `register_at` grants Use the Register at that location.
fn user(business: i64, owner: bool, admin: bool, register_at: Option<i64>) -> AuthUser {
    let mut app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        ..Default::default()
    };
    app.permissions.push("pos:orders:view".into());
    if let Some(id) = register_at {
        app.permissions.push("pos:register:use".into());
        app.permission_scopes.insert(
            "pos:register:use".into(),
            vec![Scope {
                scope_type: "pos_location".into(),
                id: id.to_string(),
            }],
        );
    }
    AuthUser {
        business_id: business,
        user_id: 7,
        effective_access: Some(EffectiveAccess {
            is_owner: owner,
            is_admin: admin,
            apps: vec![app],
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn cleanup(pool: &MySqlPool) -> sqlx::Result<()> {
    for table in [
        "pos_audit_log",
        "pos_cash_movements",
        "pos_sessions",
        "pos_locations",
        "businesses",
    ] {
        let column = if table == "businesses" {
            "id"
        } else {
            "business_id"
        };
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE {column} IN (?,?)"
        )))
        .bind(NORTH)
        .bind(SOUTH)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Seeds a till per business and its entries, by client entry id. The
/// first entry has its "recorded" History line; the others are older
/// entries without one. Returns the tills' locations, north then south.
/// MySQL picks the location and session ids, so they never meet a row another
/// test left behind.
async fn seed(pool: &MySqlPool) -> sqlx::Result<[i64; 2]> {
    cleanup(pool).await?;
    let mut places = [0; 2];
    for (index, business) in [NORTH, SOUTH].into_iter().enumerate() {
        sqlx::query("INSERT INTO businesses (id,name,owner_id,currency,timezone) VALUES (?,?,?,'USD','UTC')")
            .bind(business)
            .bind(format!("Slip test {business}"))
            .bind(business)
            .execute(pool)
            .await?;
        let place = sqlx::query("INSERT INTO pos_locations (business_id,owner_id,name,currency) VALUES (?,?,'Cafe','USD')")
            .bind(business)
            .bind(business)
            .execute(pool)
            .await?
            .last_insert_id() as i64;
        places[index] = place;
        let session = sqlx::query("INSERT INTO pos_sessions (business_id,owner_id,staff_id,location_id,status) VALUES (?,?,7,?,'open')")
            .bind(business)
            .bind(business)
            .bind(place)
            .execute(pool)
            .await?
            .last_insert_id() as i64;
        for key in ["slip-entry-1", "slip-entry-2", "slip-entry-3"] {
            let prefix = if business == NORTH { "north" } else { "south" };
            sqlx::query(
                "INSERT INTO pos_cash_movements (business_id,branch_id,session_id,employee_id,type,amount,currency,client_entry_id,occurred_at)
                 VALUES (?,?,?,7,'expense',12.5,'USD',?,'2026-12-20 09:00:00')",
            )
            .bind(business)
            .bind(place)
            .bind(session)
            .bind(format!("{prefix}-{key}"))
            .execute(pool)
            .await?;
        }
        sqlx::query(
            "INSERT INTO pos_audit_log (business_id,branch_id,session_id,employee_id,action,entity_type,entity_id,after_state,history_key)
             SELECT business_id,branch_id,session_id,7,'register.entry.recorded','register_entry',id,
               JSON_OBJECT('type','expense','amount','12.50','currency','USD','supplier_name','Grain Mill'),
               CONCAT('register.entry.recorded:',id)
             FROM pos_cash_movements WHERE business_id=? AND client_entry_id LIKE '%slip-entry-1'",
        )
        .bind(business)
        .execute(pool)
        .await?;
    }
    Ok(places)
}

async fn print(
    service: &Arc<History>,
    user: AuthUser,
    place: i64,
    key: &str,
    printed_at: &str,
) -> Result<Value, StatusCode> {
    let body = json!({
        "branch_id": place.to_string(), "client_entry_id": key, "printed_at": printed_at,
    });
    let request = axum::extract::Request::new(axum::body::Body::from(body.to_string()));
    let response = record(State(service.clone()), Extension(user), request)
        .await
        .map_err(|error| error.status())?;
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    Ok(serde_json::from_slice(&bytes).unwrap())
}

/// The slip lines of a business: entry client id, employee and state.
async fn lines(pool: &MySqlPool, business: i64) -> sqlx::Result<Vec<(String, i64, Value)>> {
    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT m.client_entry_id, l.employee_id, CAST(l.after_state AS CHAR)
         FROM pos_audit_log l JOIN pos_cash_movements m ON m.business_id=l.business_id AND m.id=l.entity_id
         WHERE l.business_id=? AND l.action='print.register_slip.printed' AND l.entity_type='register_entry'
         ORDER BY l.id",
    )
    .bind(business)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(key, employee, state)| (key, employee, serde_json::from_str(&state).unwrap()))
        .collect())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn register_slip_first_print_writes_one_history_line_for_allowed_tills() -> sqlx::Result<()> {
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    let _turn = crate::flag_tests::TURN.lock().await;
    let [north, south] = seed(&pool).await?;
    let service = history(pool.clone());
    let at = "2026-12-20T09:05:00Z";

    // Without Use the Register, or with it at another location, nothing is written.
    for denied in [
        user(NORTH, false, false, None),
        user(NORTH, false, false, Some(south)),
    ] {
        assert_eq!(
            print(&service, denied, north, "north-slip-entry-1", at).await,
            Err(StatusCode::FORBIDDEN)
        );
    }
    assert!(lines(&pool, NORTH).await?.is_empty());

    // Owner, admin and a cashier with the permission each record a first print.
    for (key, who) in [
        ("north-slip-entry-1", user(NORTH, true, false, None)),
        ("north-slip-entry-2", user(NORTH, false, true, None)),
        ("north-slip-entry-3", user(NORTH, false, false, Some(north))),
    ] {
        let response = print(&service, who, north, key, at).await.unwrap();
        assert_eq!(response["recorded"], true, "{key}");
    }

    // A reprint, by anyone allowed, writes nothing.
    let again = print(
        &service,
        user(NORTH, false, false, Some(north)),
        north,
        "north-slip-entry-1",
        at,
    )
    .await
    .unwrap();
    // Contracts leave a false bool out, so a reprint answers with the entry only.
    assert_eq!(again.get("recorded"), None);
    assert!(again["entry_id"].as_str().is_some_and(|id| !id.is_empty()));

    let written = lines(&pool, NORTH).await?;
    assert_eq!(written.len(), 3);
    let (key, employee, state) = &written[0];
    assert_eq!((key.as_str(), *employee), ("north-slip-entry-1", 7));
    assert_eq!(
        state,
        &json!({"type":"expense","amount":"12.50","currency":"USD","supplier_name":"Grain Mill",
            "client_entry_id":"north-slip-entry-1","printed_at":"2026-12-20T09:05:00Z"})
    );
    // An entry with no "recorded" line still gets its slip line, with only its id and time.
    assert_eq!(
        written[1].2,
        json!({"client_entry_id":"north-slip-entry-2","printed_at":"2026-12-20T09:05:00Z"})
    );

    // Another business's entry is never found, at its location or this one.
    let owner = || user(NORTH, true, false, None);
    for place in [north, south] {
        assert_eq!(
            print(&service, owner(), place, "south-slip-entry-1", at).await,
            Err(StatusCode::NOT_FOUND)
        );
    }
    assert_eq!(
        print(&service, owner(), north, "never-recorded", at).await,
        Err(StatusCode::NOT_FOUND)
    );
    assert!(lines(&pool, SOUTH).await?.is_empty());
    assert_eq!(lines(&pool, NORTH).await?.len(), 3);

    // A print time before the entry, in the future, or not a time, is refused.
    for bad in ["2026-12-20T08:00:00Z", "2099-01-01T00:00:00Z", "yesterday"] {
        assert_eq!(
            print(
                &service,
                user(SOUTH, true, false, None),
                south,
                "south-slip-entry-2",
                bad
            )
            .await,
            Err(StatusCode::BAD_REQUEST),
            "{bad}"
        );
    }
    assert!(lines(&pool, SOUTH).await?.is_empty());

    // Two first prints of one entry at the same moment: one line, and only
    // one of them is told it wrote it.
    let owner = || user(SOUTH, true, false, None);
    let (one, two) = tokio::join!(
        print(&service, owner(), south, "south-slip-entry-3", at),
        print(&service, owner(), south, "south-slip-entry-3", at),
    );
    let recorded = [one.unwrap(), two.unwrap()]
        .iter()
        .filter(|answer| answer.get("recorded") == Some(&Value::Bool(true)))
        .count();
    assert_eq!(recorded, 1);
    assert_eq!(lines(&pool, SOUTH).await?.len(), 1);

    cleanup(&pool).await
}
