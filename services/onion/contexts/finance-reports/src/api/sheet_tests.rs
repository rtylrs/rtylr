use super::*;
use crate::infrastructure::Store;
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess, APP_ERP},
    backplane::Backplane,
    tenant::TenantResolver,
};
use sqlx::mysql::MySqlPoolOptions;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

const STOCKED: i64 = 93101;
const OTHER: i64 = 93102;
const EMPTY: i64 = 93103;

fn user(business_id: i64, is_owner: bool, is_admin: bool, finance: &[&str]) -> AuthUser {
    let app = |app_id: &str, permissions: &[&str]| EffectiveAppAccess {
        app_id: app_id.into(),
        licensed: true,
        has_access: true,
        permissions: permissions.iter().map(|p| (*p).into()).collect(),
        ..Default::default()
    };
    AuthUser {
        user_id: 9,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner,
            is_admin,
            // ERP inventory access alone must not open the Finance statement.
            apps: vec![
                app(APP_FINANCE, finance),
                app(APP_ERP, &["erp:inventory:view"]),
            ],
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn body(response: Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn balance_sheet_carries_inventory_value_for_finance_readers_only() {
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let ids = format!("{STOCKED},{OTHER},{EMPTY}");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DELETE FROM inventory_cost_layers WHERE business_id IN ({ids});
         DELETE FROM stock_levels WHERE business_id IN ({ids});
         DELETE FROM stock_locations WHERE business_id IN ({ids});
         DELETE FROM erp_products WHERE business_id IN ({ids});
         DELETE FROM businesses WHERE id IN ({ids});
         INSERT INTO businesses (id,name,owner_id,currency,is_active) VALUES
           ({STOCKED},'Balance sheet stocked',{STOCKED},'USD',TRUE),({OTHER},'Balance sheet other',{OTHER},'USD',TRUE),({EMPTY},'Balance sheet empty',{EMPTY},'USD',TRUE);
         INSERT INTO stock_locations (id,owner_id,business_id,kind,source_table,name,is_active) VALUES
           (9310101,{STOCKED},{STOCKED},'warehouse','native','Main',TRUE),
           (9310201,{OTHER},{OTHER},'warehouse','native','Main',TRUE);
         INSERT INTO erp_products (id,owner_id,business_id,name,is_active,track_inventory) VALUES
           (9310111,{STOCKED},{STOCKED},'Beans',TRUE,TRUE),(9310112,{STOCKED},{STOCKED},'Milk',TRUE,TRUE),
           (9310211,{OTHER},{OTHER},'Cups',TRUE,TRUE);
         INSERT INTO stock_levels (owner_id,business_id,location_id,product_id,on_hand) VALUES
           ({STOCKED},{STOCKED},9310101,9310111,3),({STOCKED},{STOCKED},9310101,9310112,2),
           ({OTHER},{OTHER},9310201,9310211,7);
         INSERT INTO inventory_cost_layers (owner_id,business_id,product_id,location_id,quantity_remaining,unit_cost) VALUES
           ({STOCKED},{STOCKED},9310111,9310101,3,1.5),({STOCKED},{STOCKED},9310112,9310101,2,4.05),
           ({OTHER},{OTHER},9310211,9310201,7,2);"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let store = Store(pool.clone());
    let backplane = Arc::new(Backplane::from_env().unwrap());
    let tenant: Arc<dyn TenantResolver> = Arc::new(TestTenant);
    let reports = Arc::new(Reports {
        ledger: Arc::new(onion_finance_accounts::application::Accounts {
            store: onion_finance_accounts::infrastructure::Store(pool.clone()),
            backplane: backplane.clone(),
            tenant: tenant.clone(),
        }),
        tenant,
        backplane,
        store,
    });
    let accountant = &["finance:reports:view"];
    for (who, caller, expected) in [
        ("owner", user(STOCKED, true, false, &[]), Some(12.6)),
        ("admin", user(STOCKED, false, true, &[]), Some(12.6)),
        (
            "accountant",
            user(STOCKED, false, false, accountant),
            Some(12.6),
        ),
        (
            "other business",
            user(OTHER, false, false, accountant),
            Some(14.),
        ),
        ("no stock", user(EMPTY, false, false, accountant), None),
    ] {
        let response = sheet(State(reports.clone()), Extension(caller), RawQuery(None))
            .await
            .unwrap_or_else(|r| r);
        assert_eq!(response.status(), StatusCode::OK, "{who}");
        let json = body(response).await;
        assert_eq!(
            json.get("inventory_value").and_then(|v| v.as_f64()),
            expected,
            "{who}"
        );
    }
    let refused = sheet(
        State(reports.clone()),
        Extension(user(STOCKED, false, false, &["finance:invoices:view"])),
        RawQuery(None),
    )
    .await
    .unwrap_or_else(|r| r);
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert!(body(refused).await.get("inventory_value").is_none());
}

const RECEIVABLE: i64 = 93104;

/// T-1350: Two Shots showed $90.50 owed on the Balance Sheet against $67.10 on
/// the Finance dashboard, because a draft counted as owed.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn balance_sheet_counts_only_what_clients_owe_as_receivable() {
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let b = RECEIVABLE;
    let invoice = |n: i64, status: &str, due: &str, currency: &str| {
        format!("({b},{b},'BS-{n}','Client','{status}','2026-12-01','2026-12-31','{currency}',{due},{due})")
    };
    let rows = [
        invoice(1, "draft", "23.40", "USD"),
        invoice(2, "sent", "45.00", "USD"),
        invoice(3, "viewed", "10.00", "USD"),
        invoice(4, "partial", "7.10", "USD"),
        invoice(5, "overdue", "5.00", "USD"),
        invoice(6, "paid", "0.00", "USD"),
        invoice(7, "cancelled", "100.00", "USD"),
        invoice(8, "void", "100.00", "USD"),
        // Sent but settled to nothing, and owed in another currency.
        invoice(9, "sent", "0.00", "USD"),
        invoice(10, "sent", "999.00", "LBP"),
    ]
    .join(",");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DELETE FROM finance_invoices WHERE business_id={b};
         DELETE FROM businesses WHERE id={b};
         INSERT INTO businesses (id,name,owner_id,currency,is_active) VALUES ({b},'Balance sheet receivable',{b},'USD',TRUE);
         INSERT INTO finance_invoices
           (owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,currency,total,amount_due)
         VALUES {rows};"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let backplane = Arc::new(Backplane::from_env().unwrap());
    let tenant: Arc<dyn TenantResolver> = Arc::new(TestTenant);
    let reports = Arc::new(Reports {
        ledger: Arc::new(onion_finance_accounts::application::Accounts {
            store: onion_finance_accounts::infrastructure::Store(pool.clone()),
            backplane: backplane.clone(),
            tenant: tenant.clone(),
        }),
        tenant,
        backplane,
        store: Store(pool.clone()),
    });

    let response = sheet(
        State(reports),
        Extension(user(b, false, false, &["finance:reports:view"])),
        RawQuery(None),
    )
    .await
    .unwrap_or_else(|r| r);
    assert_eq!(response.status(), StatusCode::OK);
    let json = body(response).await;
    // Sent, viewed, partial and overdue: 45.00 + 10.00 + 7.10 + 5.00.
    assert_eq!(
        json.get("accounts_receivable").and_then(|v| v.as_f64()),
        Some(67.1)
    );
}
