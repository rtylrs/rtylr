use super::migrated;
use crate::{
    api::{reports::export, revenue::apps as apps_api},
    application::Insights,
    domain::{
        period,
        span::{slot_day, Span},
    },
    infrastructure::Store,
};
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use onion_platform::{
    auth::AuthUser,
    authorization::{EffectiveAccess, EffectiveAppAccess},
    tenant::TenantResolver,
};
use std::sync::Arc;

struct OwnBusiness;
#[async_trait::async_trait]
impl TenantResolver for OwnBusiness {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}
type Caller = (
    axum::extract::State<Arc<Insights>>,
    axum::Extension<AuthUser>,
);
fn owner(store: &Store, business: i64) -> Caller {
    let insights = Insights {
        tenant: Arc::new(OwnBusiness),
        store: Store(store.0.clone()),
    };
    let owner = AuthUser {
        user_id: business,
        business_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner: true,
            apps: vec![EffectiveAppAccess {
                app_id: "insights".into(),
                licensed: true,
                has_access: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    (
        axum::extract::State(Arc::new(insights)),
        axum::Extension(owner),
    )
}
#[tokio::test]
async fn template_detail_requires_access_and_a_resolved_business() {
    use crate::api::reports::template;
    use axum::{extract::Path, http::StatusCode};

    struct MissingBusiness;
    #[async_trait::async_trait]
    impl TenantResolver for MissingBusiness {
        async fn resolve_business_id(&self, _: i64, _: i64) -> Result<i64, String> {
            Err("no business".into())
        }
    }

    let store = Store(sqlx::MySqlPool::connect_lazy("mysql://localhost/unused").unwrap());
    for business in [3, 4] {
        let (state, user) = owner(&store, business);
        let response = template(state, user, Path("1".into())).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
    let (state, user) = owner(&store, 3);
    let missing = template(state, user, Path("999".into())).await.unwrap_err();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let (state, mut user) = owner(&store, 3);
    user.0.effective_access = None;
    let denied = template(state, user, Path("1".into())).await.unwrap_err();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    let (mut state, user) = owner(&store, 3);
    Arc::get_mut(&mut state.0).unwrap().tenant = Arc::new(MissingBusiness);
    let denied = template(state, user, Path("1".into())).await.unwrap_err();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
}

/// The status of the owner's revenue export for March 2026.
async fn export_status(store: &Store, business: i64) -> u16 {
    let (state, user) = owner(store, business);
    let march = Some("from_date=2026-03-01&to_date=2026-03-31".into());
    match export(state, user, axum::extract::RawQuery(march)).await {
        Ok(response) | Err(response) => response.status().as_u16(),
    }
}

fn day(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

#[test]
fn month_to_date_follows_the_business_clock() {
    // 23:30 UTC on 28 February is already 1 March in Beirut.
    let [month, previous] =
        Span::month_to_date("2026-02-28T23:30:00Z".parse().unwrap(), Tz::Asia__Beirut);
    assert_eq!((month.first, month.last), (day(3, 1), day(3, 1)));
    assert_eq!(month.from, "2026-02-28T22:00:00".parse().unwrap());
    assert_eq!((previous.first, previous.last), (day(2, 1), day(2, 1)));
    assert_eq!(previous.until, "2026-01-31T23:30:00".parse().unwrap());
    // February has no 31st, so the comparison stops where February does.
    let [month, previous] = Span::month_to_date("2026-03-31T12:00:00Z".parse().unwrap(), Tz::UTC);
    assert_eq!((previous.last, previous.until), (day(2, 28), month.from));
    // Noon is compared with noon, although Beirut's clock went forward on 29 March.
    let [month, previous] =
        Span::month_to_date("2026-04-30T09:00:00Z".parse().unwrap(), Tz::Asia__Beirut);
    assert_eq!((month.last, previous.last), (day(4, 30), day(3, 30)));
    assert_eq!(previous.until, "2026-03-30T09:00:00".parse().unwrap());
}

#[test]
fn days_start_at_local_midnight() {
    // Beirut skips from 00:00 to 01:00 on 29 March 2026, so that day has 23 hours.
    let short = Span::days(day(3, 29), day(3, 29), Tz::Asia__Beirut);
    assert_eq!(short.from, "2026-03-28T22:00:00".parse().unwrap());
    assert_eq!(short.until, "2026-03-29T21:00:00".parse().unwrap());
    // The last date a request can send.
    let far = period("2026-01-01,9999-12-31", day(1, 1), false).unwrap();
    assert!(Span::range(&far, Tz::UTC).until > short.until);
    // Kathmandu is 5:45 ahead of UTC.
    let slot = |t: &str| t.parse::<DateTime<Utc>>().unwrap().timestamp() / 900;
    let nepal = |t| slot_day(slot(t), Tz::Asia__Kathmandu).unwrap();
    assert_eq!(nepal("2026-03-10T18:14:59Z"), day(3, 10));
    assert_eq!(nepal("2026-03-10T18:15:00Z"), day(3, 11));
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn every_revenue_figure_adds_up_the_same_sales() -> sqlx::Result<()> {
    let db = migrated().await?;
    let clean = "DELETE FROM pos_orders WHERE business_id IN (9841,9842); DELETE FROM pos_refunds WHERE business_id IN (9841,9842);
        DELETE FROM pos_gift_card_transactions WHERE business_id IN (9841,9842); DELETE FROM pos_locations WHERE business_id IN (9841,9842);
        DELETE FROM pos_sessions WHERE business_id IN (9841,9842);
        DELETE FROM store_orders WHERE business_id IN (9841,9842); DELETE FROM finance_invoices WHERE business_id IN (9841,9842);
        DELETE FROM finance_expenses WHERE business_id IN (9841,9842); DELETE FROM businesses WHERE id IN (9841,9842);
        DELETE FROM crm_deals WHERE business_id IN (9841,9842); DELETE FROM crm_contracts WHERE business_id IN (9841,9842);";
    sqlx::raw_sql(clean).execute(&db).await?;
    sqlx::raw_sql("INSERT INTO businesses(id,owner_id,name,currency,timezone) VALUES(9841,9841,'Insights 9841','USD','Asia/Beirut'),(9842,9842,'Insights 9842','USD','UTC');
        INSERT INTO pos_locations(id,owner_id,business_id,name,currency) VALUES(984101,9841,9841,'Main',NULL),(984102,9841,9841,'Lira till','LBP');
        INSERT INTO pos_orders(id,owner_id,business_id,order_number,location_id,total,payment_status,payment_method,paid_at) VALUES
        (984101,9841,9841,'after midnight',984101,100,'paid','cash','2026-02-28 22:30:00'),
        (984102,9841,9841,'before midnight',NULL,40,'paid','card','2026-02-28 21:30:00'),
        (984103,9841,9841,'part refunded',NULL,50,'paid','cash','2026-03-10 10:00:00'),
        (984104,9841,9841,'refunded',NULL,25,'refunded','cash','2026-03-10 10:00:00'),
        (984105,9841,9841,'tab',NULL,60,'paid','on_account','2026-03-31 10:00:00'),
        (984106,9841,9841,'voided tab',NULL,70,'paid','on_account','2026-03-12 10:00:00'),
        (984107,9841,9841,'gift card sold',NULL,45.10,'paid','cash','2026-03-13 10:00:00'),
        (984108,9841,9841,'gift card spent',NULL,30.05,'paid','split','2026-03-14 10:00:00'),
        (984109,9841,9841,'unpaid',NULL,500,'unpaid','cash',NULL),
        (984110,9841,9841,'other currency',984102,900000,'paid','cash','2026-03-14 10:00:00'),
        (984111,9841,9841,'summer time',NULL,8,'paid','cash','2026-03-29 21:30:00'),
        (984201,9842,9842,'other business',NULL,1,'paid','cash','2026-03-14 10:00:00');
        INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id) VALUES(984101,9841,9841,1,984102);
        INSERT INTO pos_orders(id,owner_id,business_id,order_number,location_id,branch_id,session_id,total,payment_status,payment_method,paid_at) VALUES
        (984112,9841,9841,'other currency by branch',0,984102,NULL,800000,'paid','cash','2026-03-14 10:00:00'),
        (984113,9841,9841,'other currency by session',NULL,NULL,984101,700000,'paid','cash','2026-03-14 10:00:00');
        INSERT INTO pos_orders(id,owner_id,business_id,order_number,total,payment_status,payment_method,paid_at) VALUES
        (984114,9841,9841,'no total, alone in its slot',NULL,'paid','cash','2026-03-20 10:00:00');
        INSERT INTO pos_refunds(owner_id,business_id,order_id,amount,refunded_at) VALUES(9841,9841,984103,20,'2026-04-02'),(9841,9841,984104,25,'2026-04-02'),(9842,9842,984101,5,'2026-03-02');
        INSERT INTO pos_gift_card_transactions(gift_card_id,owner_id,business_id,type,order_ref,amount,balance_after,created_by) VALUES
        (984101,9841,9841,'issue','order:984107',30.05,30.05,1),(984101,9841,9841,'redeem','order:984108',30.05,0,1),(984201,9842,9842,'issue','order:984101',5,5,1);
        INSERT INTO store_orders(owner_id,business_id,status,total,created_at) VALUES
        (9841,9841,'pending',1000,'2026-03-05 10:00:00'),(9841,9841,'cancelled',1000,'2026-03-05 10:00:00'),(9841,9841,'refunded',1000,'2026-03-05 10:00:00'),
        (9841,9841,'confirmed',10,'2026-03-05 10:00:00'),(9841,9841,'processing',10,'2026-03-05 10:00:00'),(9841,9841,'shipped',10,'2026-03-05 10:00:00'),
        (9841,9841,'delivered',10,'2026-03-05 10:00:00'),(9841,9841,'completed',10,'2026-03-05 10:00:00'),(9842,9842,'completed',2,'2026-03-05 10:00:00');
        INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,paid_date,currency,total,source_type,source_id) VALUES
        (9841,9841,'1','x','paid','2026-02-01','2026-03-01','2026-03-15','USD',200,NULL,NULL),
        (9841,9841,'2','x','draft','2026-03-01','2026-03-01',NULL,'USD',999,NULL,NULL),
        (9841,9841,'3','x','paid','2026-03-01','2026-03-01','2026-03-15','EUR',77,NULL,NULL),
        (9841,9841,'4','x','paid','2026-03-31','2026-03-31','2026-04-05','USD',60,'pos_order',984105),
        (9841,9841,'5','x','void','2026-03-12','2026-03-12',NULL,'USD',70,'pos_order',984106),
        (9841,9841,'6','no total, alone on its day','paid','2026-03-20','2026-03-20','2026-03-20','USD',NULL,NULL,NULL),
        (9842,9842,'1','x','paid','2026-03-01','2026-03-01','2026-03-15','USD',4,NULL,NULL),
        (9842,9842,'2','x','void','2026-03-01','2026-03-01',NULL,'USD',60,'pos_order',984105);
        INSERT INTO finance_expenses(owner_id,business_id,description,amount,currency,expense_date,status) VALUES
        (9841,9841,'Rent',49.31,'USD','2026-03-03','approved'),(9841,9841,'Trip',33,'EUR','2026-03-03','approved'),(9842,9842,'Rent',9,'USD','2026-03-03','approved')")
        .execute(&db).await?;
    let s = Store(db.clone());
    let march = || period("2026-03-01,2026-03-31", day(3, 31), false).unwrap();
    let evening: DateTime<Utc> = "2026-03-31T20:00:00Z".parse().unwrap();

    let overview = s.overview(9841, march()).await?;
    assert!(overview.missing_sources.is_empty());
    let overview = overview.overview.unwrap();
    assert_eq!(overview.total, 493.10);
    let on = |d: &str| overview.trend.iter().find(|p| p.date == d).unwrap().amount;
    assert_eq!(overview.trend.len(), 31);
    assert_eq!((on("2026-03-01"), on("2026-03-10")), (100., 30.));
    assert_eq!((on("2026-03-29"), on("2026-03-30")), (0., 8.));
    let cents = |v: f64| (v * 100.).round() as i64;
    let trend: i64 = overview.trend.iter().map(|p| cents(p.amount)).sum();
    assert_eq!(trend, 49_310);

    let flow = s.flow(9841, march()).await?.analytics.unwrap();
    assert_eq!((flow.inflows, flow.outflows), (493.10, 49.31));
    let expenses = s.expenses(9841, march()).await?.analytics.unwrap();
    assert_eq!(expenses.total, flow.outflows);
    let compared = s
        .compare(9841, march(), false, String::new())
        .await?
        .comparisons;
    assert_eq!((compared[0].current, compared[0].previous), (493.10, 40.));
    let apps = s.apps(9841, march()).await?.apps;
    let app = |name: &str| apps.iter().find(|a| a.app == name).unwrap().amount;
    assert_eq!(
        (app("pos"), app("erp"), app("finance"), app("crm")),
        (243.10, 50., 200., 0.)
    );
    assert_eq!(apps.iter().map(|a| cents(a.amount)).sum::<i64>(), 49_310);
    let summary = s.summary(9841, evening).await?;
    assert_eq!(summary.revenue.unwrap().value, 49_310);
    assert_eq!(summary.margin.unwrap().value, 90.);

    // One paid invoice each for a won deal's customer, a signed contract's customer, a customer whose
    // deal was lost and contract is unsigned, and a customer who only won a deal in the other business.
    sqlx::raw_sql("INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,paid_date,currency,total,customer_id) VALUES
        (9841,9841,'11','x','paid','2026-02-01','2026-02-01','2026-02-10','USD',1,1),(9841,9841,'12','x','paid','2026-02-01','2026-02-01','2026-02-11','USD',2,2),
        (9841,9841,'13','x','paid','2026-02-01','2026-02-01','2026-02-12','USD',4,3),(9841,9841,'14','x','paid','2026-02-01','2026-02-01','2026-02-13','USD',8,4);
        INSERT INTO crm_deals(owner_id,business_id,pipeline_id,stage_id,title,status,customer_id) VALUES
        (9841,9841,1,1,'a','won',1),(9841,9841,1,1,'again','won',1),(9841,9841,1,1,'c','lost',3),(9841,9841,1,1,'no customer','won',NULL),(9842,9842,1,1,'d','won',4);
        INSERT INTO crm_contracts(owner_id,business_id,customer_id,signed_at) VALUES(9841,9841,1,'2026-01-05'),(9841,9841,2,'2026-01-05'),(9841,9841,3,NULL),(9842,9842,4,'2026-01-05')")
        .execute(&db).await?;
    let february = || period("2026-02-01,2026-02-28", day(3, 31), false).unwrap();
    let apps = s.apps(9841, february()).await?.apps;
    let app = |name: &str| apps.iter().find(|a| a.app == name).unwrap().amount;
    assert_eq!(
        (app("pos"), app("erp"), app("finance"), app("crm")),
        (40., 0., 12., 3.)
    );
    // The page asks the API, which has to pass the period on.
    let (state, user) = owner(&s, 9841);
    let query = Some("period=2026-02-01,2026-02-28".into());
    let Ok(answer) = apps_api(state, user, axum::extract::RawQuery(query)).await else {
        panic!("revenue by app was refused");
    };
    let answer = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
    let answer: serde_json::Value = serde_json::from_slice(&answer.unwrap()).unwrap();
    let crm = &answer["apps"][3];
    assert_eq!(
        (crm["app"].as_str(), crm["amount"].as_f64()),
        (Some("crm"), Some(3.))
    );
    let february = s.overview(9841, february()).await?.overview.unwrap();
    assert_eq!(february.total, 55.);

    // The tab counted in March, so settling it in April adds nothing.
    let april = period("2026-04-01,2026-04-30", day(4, 30), false).unwrap();
    assert_eq!(s.overview(9841, april).await?.overview.unwrap().total, 0.);
    let other = s.overview(9842, march()).await?.overview.unwrap();
    assert_eq!(other.total, 7.);
    assert_eq!(export_status(&s, 9841).await, 200);
    sqlx::raw_sql(clean).execute(&db).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_source_that_cannot_be_read_is_named_and_the_others_still_count() -> sqlx::Result<()> {
    // A database that never got the gift card ledger, as production did not.
    let db = migrated().await?;
    let remove = "DROP DATABASE IF EXISTS insights_no_ledger";
    sqlx::raw_sql(remove).execute(&db).await?;
    sqlx::raw_sql("CREATE DATABASE insights_no_ledger")
        .execute(&db)
        .await?;
    for table in [
        "businesses",
        "crm_contracts",
        "crm_customers",
        "crm_deals",
        "finance_expenses",
        "finance_invoices",
        "pos_locations",
        "pos_orders",
        "pos_refunds",
        "pos_sessions",
        "store_orders",
    ] {
        let copy = format!("CREATE TABLE insights_no_ledger.{table} LIKE {table}");
        sqlx::raw_sql(sqlx::AssertSqlSafe(copy.as_str()))
            .execute(&db)
            .await?;
    }
    let options = (*db.connect_options())
        .clone()
        .database("insights_no_ledger");
    let bare = sqlx::MySqlPool::connect_with(options).await?;
    sqlx::raw_sql("INSERT INTO businesses(id,owner_id,name,currency,timezone) VALUES(9851,9851,'Insights 9851','USD','UTC');
        INSERT INTO pos_orders(owner_id,business_id,order_number,total,payment_status,payment_method,paid_at,created_at) VALUES
        (9851,9851,'mine',10,'paid','cash','2026-03-10 10:00:00','2026-03-10 10:00:00'),
        (9852,9852,'other business',10,'paid','cash','2026-03-10 10:00:00','2026-03-10 10:00:00');
        INSERT INTO crm_customers(owner_id,business_id,first_name,created_at) VALUES(9851,9851,'New','2026-03-10 10:00:00');
        INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,paid_date,currency,total) VALUES
        (9851,9851,'1','x','paid','2026-03-01','2026-03-01','2026-03-15','USD',200),(9852,9852,'1','x','paid','2026-03-01','2026-03-01','2026-03-15','USD',4)")
        .execute(&bare).await?;
    let s = Store(bare.clone());
    let march = || period("2026-03-01,2026-03-31", day(3, 31), false).unwrap();
    let evening: DateTime<Utc> = "2026-03-31T20:00:00Z".parse().unwrap();
    // The till cannot be read: the invoice still counts and every figure names what it lacks.
    let overview = s.overview(9851, march()).await?;
    assert_eq!(overview.missing_sources, ["pos"]);
    assert_eq!(overview.overview.unwrap().total, 200.);
    let apps = s.apps(9851, march()).await?;
    assert_eq!(apps.missing_sources, ["pos"]);
    let compared = s.compare(9851, march(), false, String::new()).await?;
    assert_eq!(compared.missing_sources, ["pos"]);
    let flow = s.flow(9851, march()).await?;
    assert_eq!(flow.missing_sources, ["pos"]);
    let summary = s.summary(9851, evening).await?;
    assert_eq!(summary.missing_sources, ["pos"]);
    assert_eq!(summary.revenue.unwrap().value, 20_000);
    assert_eq!(summary.orders.unwrap().value, 1);
    assert_eq!(summary.customers.unwrap().value, 1);
    // A file cannot name what it lacks, so there is none.
    assert_eq!(export_status(&s, 9851).await, 500);
    // Invoices that take too long are missing too, and do not hold up the rest.
    let mut lock = bare.acquire().await?;
    sqlx::raw_sql("LOCK TABLES finance_invoices WRITE")
        .execute(&mut *lock)
        .await?;
    let wait = std::time::Duration::from_secs(20);
    let overview = tokio::time::timeout(wait, s.overview(9851, march())).await;
    sqlx::raw_sql("UNLOCK TABLES").execute(&mut *lock).await?;
    drop(lock);
    let overview = overview.expect("a locked source must not hold up the others")?;
    assert_eq!(overview.missing_sources, ["pos", "finance"]);
    // With no source left there is no figure to show.
    sqlx::raw_sql("DROP TABLE store_orders; DROP TABLE finance_invoices")
        .execute(&bare)
        .await?;
    assert!(s.overview(9851, march()).await.is_err());
    bare.close().await;
    sqlx::raw_sql(remove).execute(&db).await?;
    Ok(())
}
