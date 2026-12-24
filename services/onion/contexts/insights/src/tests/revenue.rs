use super::migrated;
use crate::{
    domain::{
        period,
        span::{slot_day, Span},
    },
    infrastructure::Store,
};
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;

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
}

#[test]
fn days_start_at_local_midnight() {
    // Beirut skips from 00:00 to 01:00 on 29 March 2026, so that day has 23 hours.
    let short = Span::days(day(3, 29), day(3, 29), Tz::Asia__Beirut);
    assert_eq!(short.from, "2026-03-28T22:00:00".parse().unwrap());
    assert_eq!(short.until, "2026-03-29T21:00:00".parse().unwrap());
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
    let clean = "DELETE FROM pos_orders WHERE business_id IN (8841,8842); DELETE FROM pos_refunds WHERE business_id IN (8841,8842);
        DELETE FROM pos_gift_card_transactions WHERE business_id IN (8841,8842); DELETE FROM pos_locations WHERE business_id IN (8841,8842);
        DELETE FROM store_orders WHERE business_id IN (8841,8842); DELETE FROM finance_invoices WHERE business_id IN (8841,8842);
        DELETE FROM finance_expenses WHERE business_id IN (8841,8842); DELETE FROM businesses WHERE id IN (8841,8842);
        DELETE FROM crm_deals WHERE business_id IN (8841,8842); DELETE FROM crm_contracts WHERE business_id IN (8841,8842);";
    sqlx::raw_sql(clean).execute(&db).await?;
    sqlx::raw_sql("INSERT INTO businesses(id,owner_id,name,currency,timezone) VALUES(8841,8841,'Insights 8841','USD','Asia/Beirut'),(8842,8842,'Insights 8842','USD','UTC');
        INSERT INTO pos_locations(id,owner_id,business_id,name,currency) VALUES(884101,8841,8841,'Main',NULL),(884102,8841,8841,'Lira till','LBP');
        INSERT INTO pos_orders(id,owner_id,business_id,order_number,location_id,total,payment_status,payment_method,paid_at) VALUES
        (884101,8841,8841,'after midnight',884101,100,'paid','cash','2026-02-28 22:30:00'),
        (884102,8841,8841,'before midnight',NULL,40,'paid','card','2026-02-28 21:30:00'),
        (884103,8841,8841,'part refunded',NULL,50,'paid','cash','2026-03-10 10:00:00'),
        (884104,8841,8841,'refunded',NULL,25,'refunded','cash','2026-03-10 10:00:00'),
        (884105,8841,8841,'tab',NULL,60,'paid','on_account','2026-03-31 10:00:00'),
        (884106,8841,8841,'voided tab',NULL,70,'paid','on_account','2026-03-12 10:00:00'),
        (884107,8841,8841,'gift card sold',NULL,45.10,'paid','cash','2026-03-13 10:00:00'),
        (884108,8841,8841,'gift card spent',NULL,30.05,'paid','split','2026-03-14 10:00:00'),
        (884109,8841,8841,'unpaid',NULL,500,'unpaid','cash',NULL),
        (884110,8841,8841,'other currency',884102,900000,'paid','cash','2026-03-14 10:00:00'),
        (884111,8841,8841,'summer time',NULL,8,'paid','cash','2026-03-29 21:30:00'),
        (884201,8842,8842,'other business',NULL,1,'paid','cash','2026-03-14 10:00:00');
        INSERT INTO pos_refunds(owner_id,business_id,order_id,amount,refunded_at) VALUES(8841,8841,884103,20,'2026-04-02'),(8841,8841,884104,25,'2026-04-02'),(8842,8842,884101,5,'2026-03-02');
        INSERT INTO pos_gift_card_transactions(gift_card_id,owner_id,business_id,type,order_ref,amount,balance_after,created_by) VALUES
        (884101,8841,8841,'issue','order:884107',30.05,30.05,1),(884101,8841,8841,'redeem','order:884108',30.05,0,1),(884201,8842,8842,'issue','order:884101',5,5,1);
        INSERT INTO store_orders(owner_id,business_id,status,total,created_at) VALUES
        (8841,8841,'pending',1000,'2026-03-05 10:00:00'),(8841,8841,'cancelled',1000,'2026-03-05 10:00:00'),(8841,8841,'refunded',1000,'2026-03-05 10:00:00'),
        (8841,8841,'confirmed',10,'2026-03-05 10:00:00'),(8841,8841,'processing',10,'2026-03-05 10:00:00'),(8841,8841,'shipped',10,'2026-03-05 10:00:00'),
        (8841,8841,'delivered',10,'2026-03-05 10:00:00'),(8841,8841,'completed',10,'2026-03-05 10:00:00'),(8842,8842,'completed',2,'2026-03-05 10:00:00');
        INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,paid_date,currency,total,source_type,source_id) VALUES
        (8841,8841,'1','x','paid','2026-02-01','2026-03-01','2026-03-15','USD',200,NULL,NULL),
        (8841,8841,'2','x','draft','2026-03-01','2026-03-01',NULL,'USD',999,NULL,NULL),
        (8841,8841,'3','x','paid','2026-03-01','2026-03-01','2026-03-15','EUR',77,NULL,NULL),
        (8841,8841,'4','x','paid','2026-03-31','2026-03-31','2026-04-05','USD',60,'pos_order',884105),
        (8841,8841,'5','x','void','2026-03-12','2026-03-12',NULL,'USD',70,'pos_order',884106),
        (8842,8842,'1','x','paid','2026-03-01','2026-03-01','2026-03-15','USD',4,NULL,NULL),
        (8842,8842,'2','x','void','2026-03-01','2026-03-01',NULL,'USD',60,'pos_order',884105);
        INSERT INTO finance_expenses(owner_id,business_id,description,amount,currency,expense_date,status) VALUES
        (8841,8841,'Rent',49.31,'USD','2026-03-03','approved'),(8841,8841,'Trip',33,'EUR','2026-03-03','approved'),(8842,8842,'Rent',9,'USD','2026-03-03','approved')")
        .execute(&db).await?;
    let s = Store(db.clone());
    let march = || period("2026-03-01,2026-03-31", day(3, 31), false).unwrap();
    let evening: DateTime<Utc> = "2026-03-31T20:00:00Z".parse().unwrap();

    let overview = s.overview(8841, march()).await?.overview.unwrap();
    assert_eq!(overview.total, 493.10);
    let on = |d: &str| overview.trend.iter().find(|p| p.date == d).unwrap().amount;
    assert_eq!(overview.trend.len(), 31);
    assert_eq!((on("2026-03-01"), on("2026-03-10")), (100., 30.));
    assert_eq!((on("2026-03-29"), on("2026-03-30")), (0., 8.));
    let cents = |v: f64| (v * 100.).round() as i64;
    let trend: i64 = overview.trend.iter().map(|p| cents(p.amount)).sum();
    assert_eq!(trend, 49_310);

    let flow = s.flow(8841, march()).await?.analytics.unwrap();
    assert_eq!((flow.inflows, flow.outflows), (493.10, 49.31));
    let expenses = s.expenses(8841, march()).await?.analytics.unwrap();
    assert_eq!(expenses.total, flow.outflows);
    let compared = s
        .compare(8841, march(), false, String::new())
        .await?
        .comparisons;
    assert_eq!((compared[0].current, compared[0].previous), (493.10, 40.));
    let apps = s.apps(8841, march()).await?.apps;
    let app = |name: &str| apps.iter().find(|a| a.app == name).unwrap().amount;
    assert_eq!(
        (app("pos"), app("erp"), app("finance"), app("crm")),
        (243.10, 50., 200., 0.)
    );
    assert_eq!(apps.iter().map(|a| cents(a.amount)).sum::<i64>(), 49_310);
    let summary = s.summary(8841, evening).await?;
    assert_eq!(summary.revenue.unwrap().value, 49_310);
    assert_eq!(summary.margin.unwrap().value, 90.);

    // One paid invoice each for a won deal's customer, a signed contract's customer, a customer whose
    // deal was lost and contract is unsigned, and a customer who only won a deal in the other business.
    sqlx::raw_sql("INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,paid_date,currency,total,customer_id) VALUES
        (8841,8841,'11','x','paid','2026-02-01','2026-02-01','2026-02-10','USD',1,1),(8841,8841,'12','x','paid','2026-02-01','2026-02-01','2026-02-11','USD',2,2),
        (8841,8841,'13','x','paid','2026-02-01','2026-02-01','2026-02-12','USD',4,3),(8841,8841,'14','x','paid','2026-02-01','2026-02-01','2026-02-13','USD',8,4);
        INSERT INTO crm_deals(owner_id,business_id,pipeline_id,stage_id,title,status,customer_id) VALUES
        (8841,8841,1,1,'a','won',1),(8841,8841,1,1,'again','won',1),(8841,8841,1,1,'c','lost',3),(8841,8841,1,1,'no customer','won',NULL),(8842,8842,1,1,'d','won',4);
        INSERT INTO crm_contracts(owner_id,business_id,customer_id,signed_at) VALUES(8841,8841,1,'2026-01-05'),(8841,8841,2,'2026-01-05'),(8841,8841,3,NULL),(8842,8842,4,'2026-01-05')")
        .execute(&db).await?;
    let february = || period("2026-02-01,2026-02-28", day(3, 31), false).unwrap();
    let apps = s.apps(8841, february()).await?.apps;
    let app = |name: &str| apps.iter().find(|a| a.app == name).unwrap().amount;
    assert_eq!(
        (app("pos"), app("erp"), app("finance"), app("crm")),
        (40., 0., 12., 3.)
    );
    let february = s.overview(8841, february()).await?.overview.unwrap();
    assert_eq!(february.total, 55.);

    // The tab counted in March, so settling it in April adds nothing.
    let april = period("2026-04-01,2026-04-30", day(4, 30), false).unwrap();
    assert_eq!(s.overview(8841, april).await?.overview.unwrap().total, 0.);
    let other = s.overview(8842, march()).await?.overview.unwrap();
    assert_eq!(other.total, 7.);
    sqlx::raw_sql(clean).execute(&db).await?;
    Ok(())
}
