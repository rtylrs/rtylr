mod revenue;
async fn migrated() -> sqlx::Result<sqlx::MySqlPool> {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    sqlx::MySqlPool::connect(&url).await
}
#[tokio::test]
#[ignore = "isolated Insights schema"]
async fn rank_buyers_with_deleted_contacts_and_inactive_cohorts() -> sqlx::Result<()> {
    use crate::domain::Ranking;
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/reports").await?;
    sqlx::raw_sql("CREATE TABLE crm_customers(id BIGINT PRIMARY KEY,business_id BIGINT,first_name TEXT,last_name TEXT,created_at DATETIME);
        CREATE TABLE pos_orders(id BIGINT PRIMARY KEY,business_id BIGINT,customer_id BIGINT,customer_name TEXT,total DECIMAL(12,2),payment_status VARCHAR(15),created_at DATETIME);
        INSERT INTO crm_customers VALUES(1,7,'New','Name','2024-01-01'),(2,8,'Other','Tenant','2024-02-02'),(3,7,'Lapsed',NULL,'2024-01-02'),(4,7,'New',NULL,'2024-02-29'),(5,7,'Never',NULL,'2024-02-28');
        INSERT INTO pos_orders VALUES(1,7,1,'Old',60,'paid','2024-02-01'),(2,7,1,'Old',40,'paid','2024-02-29 23:59:59'),
        (3,7,2,'Recorded',510,'paid','2024-02-02'),(4,7,3,'Lapsed',33,'paid','2024-01-01'),(5,7,3,'Lapsed',50,'pending','2024-02-10'),
        (6,8,2,'Other',123,'paid','2024-02-10')").execute(&pool).await?;
    let s = Store(pool);
    let feb = || {
        period(
            "month",
            chrono::NaiveDate::from_ymd_opt(2024, 2, 1).unwrap(),
            true,
        )
        .unwrap()
    };
    assert_eq!(s.buyers(7, &feb()).await?, (2, 1));
    assert_eq!(s.customers(7, &feb()).await?, (4, 2));
    let top = s
        .top(7, feb(), Ranking::new(1, 1, "order count", "").unwrap())
        .await?;
    assert_eq!(top.customers[0].name, "New Name");
    assert!(top.pagination.unwrap().has_next);
    let top = s
        .top(7, feb(), Ranking::new(1, 10, "", "").unwrap())
        .await?;
    assert_eq!(top.customers[0].name, "Recorded");
    let ltv = s.ltv(7).await?;
    sqlx::raw_sql("CREATE TABLE erp_categories(id BIGINT PRIMARY KEY,business_id BIGINT,name TEXT);
        CREATE TABLE erp_products(id BIGINT PRIMARY KEY,business_id BIGINT,name VARCHAR(50),category_id BIGINT,stock_quantity DECIMAL(10,3),track_inventory BOOLEAN,is_active BOOLEAN,sale_price DECIMAL(10,2),cost_price DECIMAL(10,2));
        CREATE TABLE pos_order_items(order_id BIGINT,menu_item_id BIGINT,quantity DECIMAL(10,3),total DECIMAL(10,2),status VARCHAR(16));
        INSERT INTO erp_categories VALUES(1,7,'Fruit');
        INSERT INTO erp_products VALUES(1,7,'Apple',1,0,TRUE,TRUE,10,7.5),(2,7,'Pear',1,4,TRUE,TRUE,12,0),(3,7,'Orange',NULL,8,FALSE,TRUE,5,6);
        INSERT INTO pos_order_items VALUES(2,1,2.50,25,'done'),(2,2,1,12,'cancelled'),(6,1,10,100,'done')").execute(&s.0).await?;
    let now = feb().end.and_hms_opt(23, 59, 59).unwrap();
    let best = s.best(7, now, 10).await?;
    assert_eq!(best.products.len(), 1);
    assert_eq!(best.products[0].units_sold, 2.5);
    assert_eq!(
        s.categories(7, now).await?.categories[0].revenue_minor_units,
        2500
    );
    assert_eq!(s.performance(7).await?.out_of_stock, 1);
    // Products sold at cost have a real 0% margin, unlike a business with no prices.
    sqlx::raw_sql("INSERT INTO erp_products VALUES(4,8,'Kiwi',NULL,1,FALSE,TRUE,3,3),(5,9,'Lime',NULL,1,FALSE,TRUE,0,3)").execute(&s.0).await?;
    assert_eq!(s.performance(8).await?.avg_margin_pct, Some(0.));
    assert_eq!(s.performance(9).await?.avg_margin_pct, None);
    assert_eq!(s.slow(7, now, 60).await?.products[0].name, "Orange");
    assert_eq!(s.buckets(7).await?[3].product_count, 1);
    let margins = s.margins(7).await?;
    assert_eq!(margins[0].cost_minor_units, Some(750));
    assert_eq!(margins[1].cost_minor_units, None);
    assert_eq!(ltv.segments[0].customer_count, 2);
    assert_eq!(ltv.segments[1].customer_count, 1);
    Ok(())
}
#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn settings_preserve_lists_and_validate_fiscal_dates() -> sqlx::Result<()> {
    use crate::domain::validate_settings;
    let s = Store(migrated().await?);
    sqlx::raw_sql(
        "DELETE FROM insights_settings WHERE business_id IN (9851,9852); DELETE FROM businesses WHERE id=9851;
         INSERT INTO businesses(id,owner_id,name,currency) VALUES(9851,9851,'Insights 9851','aed')",
    )
    .execute(&s.0)
    .await?;
    let mut settings = s.settings(9851).await?;
    assert_eq!(settings.currency, "AED");
    settings.fiscal_year_start = "02-30".into();
    assert!(validate_settings(&settings).is_err());
    settings.fiscal_year_start = "02-29".into();
    settings.timezone = "Local".into();
    assert!(validate_settings(&settings).is_err());
    settings.timezone = "Asia/Beirut".into();
    validate_settings(&settings).unwrap();
    settings.dashboard_widgets = vec!["sales".into(), "orders".into()];
    s.save_settings(9851, &settings).await?;
    settings.compare_previous = true;
    s.save_settings(9851, &settings).await?;
    let saved = s.settings(9851).await?;
    assert_eq!(saved.dashboard_widgets, settings.dashboard_widgets);
    assert!(saved.compare_previous);
    assert!(s.settings(9852).await?.dashboard_widgets.is_empty());
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Insights schema"]
async fn operations_use_historical_headcount_and_inclusive_workdays() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/reports").await?;
    sqlx::raw_sql("CREATE TABLE hr_employees(business_id BIGINT,status VARCHAR(16),start_date DATE,end_date DATE);
        INSERT INTO hr_employees VALUES(1,'inactive',NULL,'2024-02-02'),(1,'active','2024-02-02',NULL),(2,'active',NULL,NULL);
        CREATE TABLE hr_shift_assignments(business_id BIGINT,shift_id BIGINT,date DATE,status VARCHAR(16));
        INSERT INTO hr_shift_assignments VALUES(1,1,'2024-02-02','completed'),(1,1,'2024-02-03','no_show'),(1,1,'2024-02-04','cancelled'),(1,1,CURDATE(),'completed'),(1,1,CURDATE(),'cancelled'),(2,1,CURDATE(),'completed');
        CREATE TABLE hr_shifts(id BIGINT,business_id BIGINT,start_time VARCHAR(5),end_time VARCHAR(5));
        INSERT INTO hr_shifts VALUES(1,1,'09:00','11:30');
        CREATE TABLE hr_leave_requests(business_id BIGINT,status VARCHAR(16),start_date DATE);
        INSERT INTO hr_leave_requests VALUES(1,'pending','2024-02-02'),(1,'rejected','2024-02-02'),(1,'approved','2024-02-01')").execute(&pool).await?;
    let s = Store(pool);
    let range = || {
        period(
            "2024-02-02,2024-02-04",
            chrono::Utc::now().date_naive(),
            false,
        )
        .unwrap()
    };
    let h = s.headcount(1, range()).await?.metrics.unwrap();
    assert_eq!(
        (
            h.current,
            h.hired_this_period,
            h.departed_this_period,
            h.turnover_rate
        ),
        (1, 1, 1, 100.)
    );
    let shifts = s.shifts(1, range()).await?.metrics.unwrap();
    assert_eq!(
        (shifts.covered, shifts.missed, shifts.coverage_rate),
        (1, 1, 50.)
    );
    let util = s.utilization(1, range()).await?.metrics.unwrap();
    assert_eq!(
        (util.available_hours, util.total_hours, util.avg_utilization),
        (8., 5., 62.5)
    );
    assert_eq!(
        s.leave(1, range()).await?.metrics.unwrap().total_requests,
        1
    );
    let now = s.operations(1).await?;
    assert_eq!((now.open_leave_requests, now.shifts_this_week), (2, 1));
    Ok(())
}
#[test]
fn template_details_match_filtered_and_paginated_lists() {
    use crate::domain::{reports, Ranking};

    let page = |n, limit| Ranking::new(n, limit, "", "").unwrap();
    let all = reports::templates(page(1, 50), "", "", "").unwrap();
    for (index, row) in all.templates.iter().enumerate() {
        assert_eq!(row.id, index as i64 + 1);
        let detail = reports::template(row.id).unwrap();
        assert_eq!(detail.name, row.name);
        assert_eq!(detail.description, row.description);
        assert_eq!(detail.r#type, row.r#type);
    }
    let second = reports::templates(page(2, 1), "id", "desc", "revenue").unwrap();
    let detail = reports::template(second.templates[0].id).unwrap();
    assert_eq!(detail.name, "Daily Revenue");
    assert!(reports::template(i64::MAX).is_none());
}

#[tokio::test]
#[ignore = "isolated Insights schema"]
async fn schedules_preserve_omitted_activation_and_tenant_ownership() -> sqlx::Result<()> {
    use crate::{
        domain::{
            reports::{templates, ScheduleOrder},
            Ranking,
        },
        reports::CreateScheduledReportRequest,
    };
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/reports").await?);
    let page = || Ranking::new(1, 1, "", "").unwrap();
    let catalog = templates(page(), "name", "desc", "revenue").unwrap();
    assert_eq!(catalog.templates[0].name, "Monthly Revenue");
    assert_eq!(catalog.pagination.unwrap().total, 2);
    let input = CreateScheduledReportRequest {
        template_slug: "revenue-daily".into(),
        frequency: "weekly".into(),
        channel: "email".into(),
        recipient_email: "reader@example.invalid".into(),
        is_active: false,
    };
    let row = s.schedule(3, None, input.clone(), None).await?;
    assert!(row.is_active);
    let id = Some(row.id);
    assert!(matches!(
        s.schedule(4, id, input.clone(), Some(false)).await,
        Err(sqlx::Error::RowNotFound)
    ));
    assert!(
        !s.schedule(3, id, input.clone(), Some(false))
            .await?
            .is_active
    );
    assert!(!s.schedule(3, id, input, None).await?.is_active);
    assert!(s.delete_schedule(4, row.id).await.is_err());
    let list = s
        .schedules(3, page(), ScheduleOrder::new("frequency", "asc").unwrap())
        .await?;
    assert_eq!(list.reports[0].template_name, "revenue-daily");
    s.delete_schedule(3, row.id).await?;
    Ok(())
}
use crate::{domain::period, infrastructure::Store};
#[tokio::test]
#[ignore = "isolated Insights schema"]
async fn dashboard_compares_equal_elapsed_time_and_annualizes_monthly_deals() -> sqlx::Result<()> {
    let s = Store(
        sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect("mysql://root:fixture@127.0.0.1:33306/reports")
            .await?,
    );
    sqlx::raw_sql("CREATE TEMPORARY TABLE crm_deals(business_id BIGINT,billing VARCHAR(12),value DECIMAL(14,2),status VARCHAR(12),closed_at DATETIME);
        INSERT INTO crm_deals VALUES(1,'monthly',8,'open',NULL),(1,'monthly',1,'won','2024-02-05'),(1,'yearly',6,'won','2024-01-03'),(1,'monthly',9,'won','2024-01-29'),(2,'monthly',8,'open',NULL);
        CREATE TEMPORARY TABLE crm_contracts(business_id BIGINT,billing VARCHAR(12),value DECIMAL(14,2),mrr DECIMAL(14,2),signed_at DATE,start_date DATE,end_date DATE);
        INSERT INTO crm_contracts VALUES(1,'yearly',120,0,'2024-01-03',NULL,NULL),(1,'monthly',12,10,'2024-02-01',NULL,NULL),(1,'monthly',17,0,NULL,NULL,NULL);
        CREATE TEMPORARY TABLE finance_invoices(business_id BIGINT,status VARCHAR(12),total DECIMAL(14,2),paid_date DATE,issue_date DATE,reporting_date DATE GENERATED ALWAYS AS (COALESCE(paid_date,issue_date)) STORED,currency VARCHAR(10),source_type VARCHAR(32),source_id BIGINT);
        INSERT INTO finance_invoices(business_id,status,total,paid_date,issue_date) VALUES(1,'paid',20,'2024-02-08',NULL),(1,'paid',10,NULL,'2024-01-02');
        CREATE TEMPORARY TABLE finance_expenses(business_id BIGINT,status VARCHAR(12),amount DECIMAL(14,3),expense_date DATE,currency VARCHAR(10));
        INSERT INTO finance_expenses VALUES(1,'approved',5,'2024-02-01',NULL),(1,'approved',5,'2024-01-01',NULL),(1,'pending',20,'2024-02-02',NULL);
        CREATE TEMPORARY TABLE businesses(id BIGINT,currency VARCHAR(10),timezone VARCHAR(50));
        CREATE TEMPORARY TABLE pos_orders(id BIGINT,business_id BIGINT,created_at DATETIME,paid_at DATETIME,total DECIMAL(10,2),payment_status VARCHAR(16),payment_method VARCHAR(16),location_id BIGINT,branch_id BIGINT,session_id BIGINT);
        CREATE TEMPORARY TABLE pos_sessions(id BIGINT,business_id BIGINT,location_id BIGINT);
        CREATE TEMPORARY TABLE pos_refunds(order_id BIGINT,business_id BIGINT,amount DECIMAL(10,2));
        CREATE TEMPORARY TABLE pos_gift_card_transactions(business_id BIGINT,type VARCHAR(16),order_ref VARCHAR(128),amount DECIMAL(10,2));
        CREATE TEMPORARY TABLE pos_locations(id BIGINT,business_id BIGINT,currency VARCHAR(10));
        CREATE TEMPORARY TABLE store_orders(business_id BIGINT,status VARCHAR(16),total DECIMAL(10,2),created_at DATETIME);
        CREATE TEMPORARY TABLE crm_customers(business_id BIGINT,created_at DATETIME);
        INSERT INTO pos_orders(business_id,created_at) VALUES(1,'2024-02-10 11:00:00'),(1,'2024-02-10 13:00:00');
        ALTER TABLE crm_deals ADD customer_id BIGINT; ALTER TABLE crm_contracts ADD customer_id BIGINT; ALTER TABLE finance_invoices ADD customer_id BIGINT").execute(&s.0).await?;
    let now: chrono::DateTime<chrono::Utc> = "2024-02-10T12:00:00Z".parse().unwrap();
    let result = s.sales(1, now.naive_utc()).await?;
    assert_eq!(
        (result.open_pipeline_value, result.recent_won_deal_count),
        (9600, 3)
    );
    assert_eq!(result.won.unwrap().delta_pct, 100.);
    let mrr = result.mrr.unwrap();
    assert_eq!((mrr.value, mrr.delta_pct), (2000, 100.));
    let summary = s.summary(1, now).await?;
    assert_eq!(summary.orders.unwrap().value, 1);
    assert_eq!(summary.revenue.unwrap().delta_pct, 100.);
    let margin = summary.margin.unwrap();
    assert_eq!((margin.value, margin.delta_pct), (75., 50.));
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Insights schema"]
async fn delivery_includes_private_time_without_exposing_project_names() -> sqlx::Result<()> {
    let s =
        Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowreports").await?);
    sqlx::raw_sql("CREATE TABLE flow_tasks(id BIGINT PRIMARY KEY,business_id BIGINT,project_id BIGINT,status VARCHAR(32),status_id BIGINT,assignee_id BIGINT,created_at DATETIME,completed_at DATETIME,due_date DATE,archived BOOLEAN,parent_task_id BIGINT);
        CREATE TABLE flow_projects(id BIGINT PRIMARY KEY,business_id BIGINT,name VARCHAR(50),visibility VARCHAR(12),status VARCHAR(12),start_date DATE,due_date DATE,created_at DATETIME);
        CREATE TABLE flow_statuses(id BIGINT,project_id BIGINT,bucket VARCHAR(16));
        CREATE TABLE flow_time_logs(task_id BIGINT,time_entry_id BIGINT,logged_at DATETIME,duration_minutes INT);
        CREATE TABLE hr_time_entries(business_id BIGINT,project_id BIGINT,task_id BIGINT,status VARCHAR(16),date DATE,duration_minutes INT);
        INSERT INTO flow_projects VALUES(1,1,'Shared','public','active',NULL,NULL,NOW()),(2,1,'Private','private','active',NULL,NULL,NOW());
        INSERT INTO flow_tasks VALUES(1,1,1,'done',NULL,7,NOW()-INTERVAL 2 DAY,NOW(),NULL,0,NULL),(2,1,2,'in_progress',NULL,7,NOW(),NULL,CURDATE()-INTERVAL 1 DAY,0,NULL),(3,1,1,'cancelled',NULL,7,NOW(),NULL,NULL,0,NULL),(4,2,3,'done',NULL,8,NOW(),NOW(),NULL,0,NULL);
        ALTER TABLE flow_projects ADD system_key VARCHAR(32);
        INSERT INTO flow_time_logs VALUES(1,NULL,'2024-02-02',30),(2,NULL,'2024-02-02',60),(2,3,'2024-02-02',70),(1,NULL,'2024-01-02',45)").execute(&s.0).await?;
    let d = s.delivery(1).await?;
    assert_eq!(
        (
            d.total_tasks,
            d.completed_tasks,
            d.overdue_tasks,
            d.velocity
        ),
        (3, 1, 1, 1)
    );
    let team = s.workload(1).await?.workload;
    assert_eq!(
        (
            team.len(),
            team[0].user_id,
            team[0].open_tasks,
            team[0].total_active
        ),
        (1, 7, 1, 2)
    );
    let projects = s.roadmap(1).await?.projects;
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].progress_percent, 100.);
    let hours = s.hours(1, "2024-02-15T10:00:00".parse().unwrap()).await?;
    assert_eq!(hours.projects.len(), 1);
    assert_eq!(hours.projects[0].project_name, "Shared");
    assert_eq!(hours.projects[0].minutes, 30);
    let card = hours.logged.unwrap();
    assert_eq!((card.value, card.delta_pct), (90, 100.));
    sqlx::raw_sql("ALTER TABLE flow_projects ADD owner_id BIGINT DEFAULT 7, ADD created_by BIGINT DEFAULT 7, ADD workspace_id BIGINT, ADD is_personal BOOLEAN DEFAULT FALSE, ADD archived_at DATETIME;
        ALTER TABLE flow_tasks ADD title VARCHAR(32) DEFAULT 'Late';
        CREATE TABLE flow_project_members(project_id BIGINT,user_id BIGINT);
        CREATE TABLE flow_workspace_members(workspace_id BIGINT,user_id BIGINT);
        CREATE TABLE hr_staff(id BIGINT,business_id BIGINT,user_id BIGINT,department_id BIGINT,manager_staff_id BIGINT,status VARCHAR(16));
        CREATE TABLE hr_departments(id BIGINT,business_id BIGINT,manager_staff_id BIGINT);
        INSERT INTO hr_staff VALUES(1,1,7,NULL,2,'active'),(2,1,8,NULL,NULL,'active');
        CREATE TABLE businesses(id BIGINT,owner_id BIGINT);
        INSERT INTO businesses VALUES(1,7);
        CREATE TABLE users(id BIGINT,business_id BIGINT,full_name VARCHAR(32));
        INSERT INTO users VALUES(7,1,'Assignee');
        CREATE TABLE authorization_business_members(business_id BIGINT,user_id BIGINT);
        CREATE TABLE finance_invoices(business_id BIGINT,project_id BIGINT,status VARCHAR(12),total DECIMAL(12,2),amount_paid DECIMAL(12,2),amount_due DECIMAL(12,2),due_date DATE);
        INSERT INTO finance_invoices VALUES (1,2,'partial',10,1.25,8.75,'2023-01-01'),(1,2,'overdue',5,0,5,'2999-01-01'),(1,2,'draft',12,0,12,NULL),(2,2,'paid',30,30,0,NULL)").execute(&s.0).await?;
    let now = "2024-02-15T10:00:00".parse().unwrap();
    assert_eq!(s.projects(1, 9).await?.projects.len(), 1);
    assert_eq!(s.projects(1, 8).await?.projects.len(), 2);
    sqlx::raw_sql("INSERT INTO flow_projects(id,business_id,name,visibility,status,created_at,owner_id,created_by) VALUES
        (3,1,'Report is a member','private','active',NOW(),20,20),(4,1,'Report owns','private','active',NOW(),7,20),
        (5,1,'Unrelated','private','active',NOW(),20,20),(6,1,'Own membership','private','active',NOW(),20,20),
        (7,2,'Other tenant','private','active',NOW(),20,20),(8,1,'Archived','private','archived',NOW(),7,7);
        INSERT INTO flow_project_members VALUES(3,7),(5,30),(6,8),(7,7),(7,8)").execute(&s.0).await?;
    let ids =
        |r: voxie_contracts::contracts::insights::dashboard::v1::types::ListProjectsResponse| {
            r.projects.iter().map(|p| p.project_id).collect::<Vec<_>>()
        };
    // The manager sees what their report created, owns or belongs to, plus their own memberships.
    assert_eq!(ids(s.projects(1, 8).await?), [6, 2, 3, 4, 1]);
    assert_eq!(ids(s.projects(1, 7).await?), [2, 3, 4, 1]);
    assert_eq!(ids(s.projects(1, 9).await?), [1]);
    assert!(s
        .project_dashboard(1, 9, 2, false, true, now)
        .await?
        .is_none());
    assert!(s
        .project_dashboard(2, 9, 2, true, true, now)
        .await?
        .is_none());
    let report = s
        .project_dashboard(1, 8, 2, false, false, now)
        .await?
        .unwrap();
    assert!(report.invoices.is_none());
    assert_eq!(
        report.overdue_tasks[0].assignee_name.as_deref(),
        Some("Assignee")
    );
    assert_eq!(report.hours.unwrap().all_time_minutes, 60);
    let invoices = s
        .project_dashboard(1, 9, 2, true, true, now)
        .await?
        .unwrap()
        .invoices
        .unwrap();
    assert_eq!(
        (invoices.invoice_count, invoices.paid, invoices.outstanding),
        (2, 125, 1375)
    );
    assert_eq!((invoices.overdue, invoices.overdue_count), (875, 1));
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Insights schema"]
async fn register_targets_and_local_cash_out_boundaries() -> sqlx::Result<()> {
    use crate::domain::{
        register::{cash_out, Window},
        Ranking,
    };
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/reports").await?);
    sqlx::raw_sql("CREATE TABLE feature_flags(feature_key VARCHAR(64),enabled BOOLEAN,rollout_percentage INT);
        CREATE TABLE feature_targets(feature_key VARCHAR(64),owner_id BIGINT,enabled BOOLEAN);
        CREATE TABLE feature_rules(id BIGINT,feature_key VARCHAR(64),enabled BOOLEAN,priority INT,rollout_percentage INT);
        CREATE TABLE feature_rule_conditions(rule_id BIGINT,attribute VARCHAR(64),operator VARCHAR(16),value VARCHAR(64));
        INSERT INTO feature_flags VALUES('app.pos.register',FALSE,0);
        INSERT INTO feature_targets VALUES('app.pos.register',12,TRUE);
        INSERT INTO feature_rules VALUES(1,'app.pos.register',TRUE,1,100);
        INSERT INTO feature_rule_conditions VALUES(1,'user_id','eq','13'),(1,'business_id','eq','1');
        ALTER TABLE businesses ADD timezone VARCHAR(64) DEFAULT 'America/New_York';
        CREATE TABLE pos_locations(id BIGINT,business_id BIGINT,name VARCHAR(64),currency VARCHAR(3),is_active BOOLEAN);
        INSERT INTO pos_locations VALUES(1,1,'A','USD',NULL),(2,2,'B','USD',TRUE);
        CREATE TABLE pos_cash_movements(id BIGINT PRIMARY KEY AUTO_INCREMENT,void_of_id BIGINT,business_id BIGINT,branch_id BIGINT,type VARCHAR(32),currency VARCHAR(3),amount DECIMAL(12,3),base_amount DECIMAL(12,3),base_currency VARCHAR(3),occurred_at DATETIME,created_at DATETIME,to_place VARCHAR(20),review_status VARCHAR(20),from_place VARCHAR(20));
        INSERT INTO pos_cash_movements(business_id,branch_id,type,currency,amount,base_amount,base_currency,occurred_at,created_at,to_place,review_status,from_place) VALUES
        (1,1,'cash_out','',3.25,1.025,'KWD',NULL,'2024-03-10 05:00:00','','approved',''),
        (1,1,'bill','JPY',500,NULL,NULL,'2024-03-11 03:59:59',NULL,'outside','approved','drawer'),
        (1,1,'bill','JPY',100,NULL,NULL,'2024-03-11 04:00:00',NULL,'outside','approved','drawer'),
        (1,1,'bill','JPY',100,NULL,NULL,'2024-03-10 13:00:00',NULL,'outside','rejected','drawer'),
        (1,1,'bill','JPY',70,NULL,NULL,'2024-03-10 13:00:00',NULL,'outside','settled','drawer'),
        (1,1,'bill','JPY',40,NULL,NULL,'2024-03-10 13:00:00',NULL,'outside','written_off','drawer'),
        (1,1,'cash_out','JPY',30,NULL,NULL,'2024-03-10 13:00:00',NULL,'outside','voided','drawer'),
        (1,1,'expense','JPY',25,NULL,NULL,'2024-03-10 13:00:00',NULL,'outside','approved','drawer'),
        (1,1,'void','JPY',25,NULL,NULL,'2024-03-10 13:00:00',NULL,'outside','none','drawer'),
        (1,1,'delivery_on_account','JPY',900,NULL,NULL,'2024-03-10 13:00:00',NULL,'outside','pending','payable');
        UPDATE pos_cash_movements v JOIN pos_cash_movements e ON e.type='expense' SET v.void_of_id=e.id WHERE v.type='void'").execute(&s.0).await?;
    assert!(s.register_access(1, 12).await?);
    assert!(!s.register_access(1, 13).await?);
    sqlx::query("UPDATE feature_flags SET enabled=TRUE")
        .execute(&s.0)
        .await?;
    assert!(s.register_access(1, 13).await?);
    assert!(!s.register_access(2, 13).await?);
    let page = || Ranking::new(1, 1, "", "").unwrap();
    assert!(s.locations(1, page()).await?.locations[0].is_active);
    assert!(s.preferences(1, Some(2)).await?.is_none());
    let (base, tz) = s.preferences(1, Some(1)).await?.unwrap();
    let w = Window::new(
        chrono::Utc::now(),
        &tz,
        base,
        Some(1),
        "2024-03-10",
        "2024-03-10",
    )
    .unwrap();
    let rows = s.cash_buckets(1, &w, "type").await?;
    let report = cash_out(w, "type".into(), page(), rows);
    assert_eq!(
        (report.entry_count, report.missing_base_amount_count),
        (3, 2)
    );
    // Goods taken on account left no cash, so they never count as cash out.
    assert_eq!(report.groups[0].key, "cash_out");
    assert_eq!(report.pagination.unwrap().total, 2);
    // The written off one still cost the business its cash. The rejected and
    // the settled ones did not.
    assert_eq!(report.totals[0].amount, "540");
    assert_eq!(report.totals[1].amount, "3.25");
    assert_eq!(report.base_totals[0].amount, "1.025");
    sqlx::raw_sql("ALTER TABLE businesses ADD owner_id BIGINT;
        CREATE TABLE users(id BIGINT,business_id BIGINT,full_name TEXT,email TEXT);
        CREATE TABLE authorization_business_members(business_id BIGINT,user_id BIGINT);
        CREATE TABLE pos_users(id BIGINT,business_id BIGINT,user_id BIGINT,name TEXT);
        CREATE TABLE pos_sessions(id BIGINT,business_id BIGINT,location_id BIGINT,pos_user_id BIGINT,staff_id BIGINT,status VARCHAR(12),opened_at DATETIME,closed_at DATETIME,cash_difference DECIMAL(12,3),closing_cash DECIMAL(12,3),expected_cash DECIMAL(12,3));
        CREATE TABLE pos_session_close_counts(business_id BIGINT,session_id BIGINT,currency VARCHAR(3),counted DECIMAL(12,3),expected DECIMAL(12,3),difference DECIMAL(12,3));
        INSERT INTO users VALUES(12,1,'Alex',NULL),(13,2,'Other',NULL);
        INSERT INTO pos_users VALUES(3,1,12,'');
        INSERT INTO pos_sessions VALUES
        (1,1,1,3,0,'closed',NULL,'2024-03-10 12:00:00',99,NULL,NULL),
        (2,1,1,NULL,12,'closed',NULL,'2024-03-10 13:00:00',NULL,8,10),
        (3,1,1,NULL,13,'closed',NULL,'2024-03-10 14:00:00',99,NULL,NULL),
        (4,1,1,NULL,13,'open','2024-03-10 14:00:00',NULL,NULL,NULL,NULL);
        INSERT INTO pos_session_close_counts VALUES(1,1,'USD',12,11,NULL),(1,1,'JPY',2,2,NULL),(1,1,'KWD',NULL,10,NULL),(1,3,'USD',NULL,9,NULL)").execute(&s.0).await?;
    let w = Window::new(
        chrono::Utc::now(),
        &tz,
        "KWD".into(),
        None,
        "2024-03-10",
        "2024-03-10",
    )
    .unwrap();
    let drawers = s.drawers(1, w, page()).await?;
    assert_eq!(
        (
            drawers.counted_sessions_count,
            drawers.open_sessions_excluded,
            drawers.uncounted_sessions_excluded,
            drawers.uncounted_currency_counts_excluded
        ),
        (2, 1, 1, 2)
    );
    assert_eq!(drawers.cashiers[0].cashier_name, "Alex");
    assert_eq!(drawers.cashiers[0].session_count, 2);
    assert_eq!(drawers.totals[0].exact_count, 1);
    assert_eq!(drawers.totals[1].net_amount, "-1.00");
    let s = Store(
        sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect("mysql://root:fixture@127.0.0.1:33306/reports")
            .await?,
    );
    sqlx::raw_sql("ALTER TABLE pos_locations ADD warehouse_id BIGINT DEFAULT 4;
        CREATE TEMPORARY TABLE erp_warehouses(id BIGINT,business_id BIGINT,is_active BOOLEAN DEFAULT TRUE);
        INSERT INTO erp_warehouses(id,business_id) VALUES(4,1);
        CREATE TEMPORARY TABLE stock_locations(id BIGINT,owner_id BIGINT,business_id BIGINT,source_table VARCHAR(32),source_id BIGINT,name TEXT);
        INSERT INTO stock_locations VALUES(6,1,1,'erp_warehouses',4,'Warehouse');
        CREATE TEMPORARY TABLE pos_stock_movements(id BIGINT,branch_id BIGINT,business_id BIGINT,type VARCHAR(12),product_id BIGINT,quantity DECIMAL(10,3),created_at DATETIME);
        INSERT INTO pos_stock_movements VALUES(1,1,1,'waste',7,1.25,'2024-03-10 12:00:00'),(2,1,1,'waste',8,2,'2024-03-10 13:00:00');
        CREATE TEMPORARY TABLE stock_ledger(business_id BIGINT,reference_type VARCHAR(32),reference_id BIGINT,location_id BIGINT,product_id BIGINT,quantity_change DECIMAL(10,3),entry_type VARCHAR(12),created_at DATETIME);
        INSERT INTO stock_ledger VALUES(1,NULL,NULL,6,7,-1.25,'waste','2024-03-10 12:00:00'),(1,NULL,NULL,6,9,-1,'waste','2024-03-10 12:00:00'),
            (1,'pos_stock_use',21,6,7,-9,'waste','2024-03-10 14:00:00'),(1,'pos_stock_use',22,6,7,-9,'waste','2024-03-10 14:00:00'),(1,'pos_stock_use',23,6,8,-3,'waste','2024-03-10 14:00:00');
        CREATE TEMPORARY TABLE pos_stock_uses(id BIGINT,business_id BIGINT,use_kind VARCHAR(20) CHARACTER SET ascii COLLATE ascii_bin);
        INSERT INTO pos_stock_uses VALUES(21,1,'staff_meal'),(22,1,'used_in_service'),(23,1,'waste');
        CREATE TEMPORARY TABLE erp_products(id BIGINT,business_id BIGINT,name TEXT,unit TEXT,currency VARCHAR(3),cost_price DECIMAL(10,3));
        INSERT INTO erp_products VALUES(7,1,'A','kg','KWD',1),(8,1,'B','kg','KWD',1);
        CREATE TEMPORARY TABLE inventory_cost_layers(id BIGINT,business_id BIGINT,product_id BIGINT,location_id BIGINT,received_at DATETIME,unit_cost DECIMAL(12,6));
        INSERT INTO inventory_cost_layers VALUES(1,1,7,6,'2024-03-09',2.002),(2,1,7,5,'2024-03-10',3),(3,1,7,6,'2024-03-10 13:00:00',4)").execute(&s.0).await?;
    let w = Window::new(
        chrono::Utc::now(),
        &tz,
        "KWD".into(),
        Some(1),
        "2024-03-10",
        "2024-03-10",
    )
    .unwrap();
    let rows = s.waste(1, &w).await?;
    let waste = crate::domain::register::waste::summarize(w, page(), "product".into(), rows);
    assert_eq!(
        (
            waste.entry_count,
            waste.cost_layer_entry_count,
            waste.fallback_product_cost_entry_count,
            waste.missing_cost_entry_count
        ),
        // The staff meal and the stock used in service are not waste; the fourth entry is.
        (4, 1, 2, 1)
    );
    assert_eq!(waste.groups[0].quantity.as_deref(), Some("5"));
    assert_eq!(waste.totals[0].amount, "7.503");
    Ok(())
}
#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn financial_series_and_aging() -> sqlx::Result<()> {
    let pool = migrated().await?;
    sqlx::raw_sql("DELETE FROM finance_invoices WHERE business_id=9855; DELETE FROM finance_expenses WHERE business_id=9855;
        INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,issue_date,due_date,paid_date,status,total,amount_due) VALUES
        (9855,9855,'P','Paid','2024-02-01','2024-02-28','2024-02-29','paid',15,0),
        (9855,9855,'A','Due',CURDATE(),CURDATE(),NULL,'sent',12,12),
        (9855,9855,'B','Late',CURDATE(),DATE_SUB(CURDATE(),INTERVAL 31 DAY),NULL,'partial',15,4),
        (9855,9855,'C','Void',CURDATE(),CURDATE(),NULL,'void',15,15);
        INSERT INTO finance_expenses(owner_id,business_id,description,amount,expense_date,status) VALUES
        (9855,9855,'Fuel',1.125,'2024-02-02','approved'),(9855,9855,'Hotel',4,'2024-02-02','pending')").execute(&pool).await?;
    let s = Store(pool);
    let today = chrono::NaiveDate::from_ymd_opt(2024, 2, 20).unwrap();
    assert!(period("month", today, false).is_none());
    assert!(period("2024-02-29,2024-02-01", today, false).is_none());
    let flow = s
        .flow(9855, period("this_month", today, true).unwrap())
        .await?
        .analytics
        .unwrap();
    assert_eq!(flow.trend.len(), 29);
    assert_eq!(flow.trend[28].inflow, 15.);
    assert_eq!(flow.outflows, 1.13);
    let revenue = s
        .overview(9855, period("month", today, true).unwrap())
        .await?
        .overview
        .unwrap();
    assert_eq!(revenue.total, 15.);
    let comparison = s
        .compare(
            9855,
            period("2024-02-29,2024-02-29", today, false).unwrap(),
            true,
            "leap".into(),
        )
        .await?;
    assert_eq!(comparison.comparisons[0].current, 15.);
    let expenses = s
        .expenses(9855, period("2024-02-01,2024-02-29", today, false).unwrap())
        .await?
        .analytics
        .unwrap();
    assert_eq!(expenses.by_category[0].percentage, 100.);
    assert_eq!(expenses.total, flow.outflows);
    let aging = s.aging(9855).await?.aging.unwrap();
    assert_eq!(aging.total_outstanding, 16.);
    assert_eq!(aging.buckets.len(), 5);
    assert_eq!(aging.buckets[1].count, 0);
    assert_eq!(aging.buckets[2].amount, 4.);
    Ok(())
}

mod aging;
#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn margins_add_up_each_products_own_sales() -> sqlx::Result<()> {
    let db = migrated().await?;
    let clean = "DELETE i FROM pos_order_items i JOIN pos_orders o ON o.id=i.order_id WHERE o.business_id IN (8831,8832);
        DELETE FROM pos_orders WHERE business_id IN (8831,8832); DELETE FROM erp_products WHERE business_id IN (8831,8832);";
    sqlx::raw_sql(clean).execute(&db).await?;
    // 40 orders with 75 lines each over three products: one sells, one has no cost, one was only
    // refunded. Another business sold the first product too, which must not count.
    sqlx::raw_sql(
        "INSERT INTO erp_products(id,owner_id,business_id,name,cost_price) VALUES(883101,8831,8831,'Tea',1.25),(883102,8831,8831,'Cake',0),(883103,8831,8831,'Refunded',1);
         INSERT INTO pos_orders(id,owner_id,business_id,order_number)
            WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<40)
            SELECT 883100+i,IF(i<40,8831,8832),IF(i<40,8831,8832),CONCAT('M',i) FROM n;
         INSERT INTO pos_order_items(order_id,menu_item_id,name,quantity,unit_price,total)
            WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<74)
            SELECT o.id,883101+n.i%3,'x',IF(n.i%3=2,-1,2),3,IF(n.i%3=2,-3,6) FROM pos_orders o JOIN n WHERE o.business_id=8831;
         INSERT INTO pos_order_items(order_id,menu_item_id,name,quantity,unit_price,total) VALUES(883140,883101,'x',500,1,500);
        ",
    )
    .execute(&db)
    .await?;
    let margins = Store(db.clone()).margins(8831).await?;
    let shown: Vec<_> = margins
        .iter()
        .map(|m| {
            (
                m.name.as_str(),
                m.units_sold,
                m.revenue_minor_units,
                m.cost_minor_units,
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("Tea", 2_000., 600_000, Some(125)),
            ("Cake", 2_000., 600_000, None)
        ]
    );
    sqlx::raw_sql(clean).execute(&db).await?;
    Ok(())
}
mod hours;
