use crate::{
    application::Repository,
    domain::{digits, Lead},
};
use onion_platform::{config::env_trimmed, tenant::active_users};
use sqlx::MySqlPool;
use sqlx::Row;
use voxie_contracts::contracts::crm::sales::v1::types::{Lead as Record, ListLeadFacetsResponse};
const LEADS:&str="SELECT l.*,CAST(value AS CHAR) amount,CAST(UNIX_TIMESTAMP(last_activity_at) AS SIGNED) activity,DATE_FORMAT(next_follow_up,'%Y-%m-%d') follow_up,CAST(UNIX_TIMESTAMP(converted_at) AS SIGNED) converted,CAST(UNIX_TIMESTAMP(created_at) AS SIGNED) created,CAST(UNIX_TIMESTAMP(updated_at) AS SIGNED) updated FROM crm_leads l WHERE business_id=?";
fn record(row: sqlx::mysql::MySqlRow) -> sqlx::Result<Record> {
    let text = |column: &str| {
        row.try_get::<Option<String>, _>(column)
            .map(Option::unwrap_or_default)
    };
    Ok(Record {
        id: row.try_get("id")?,
        first_name: text("first_name")?,
        last_name: text("last_name")?,
        job_title: text("job_title")?,
        email: text("email")?,
        phone: text("phone")?,
        company_name: text("company_name")?,
        website: text("website")?,
        linkedin: text("linkedin")?,
        industry: text("industry")?,
        size: text("size")?,
        city: text("city")?,
        country: text("country")?,
        source: text("source")?,
        status: text("status")?,
        disqualify_reason: text("disqualify_reason")?,
        assigned_to: row.try_get("assigned_to")?,
        value: row.try_get("amount")?,
        billing: text("billing")?,
        notes: text("notes")?,
        attempt_count: row.try_get("attempt_count")?,
        last_activity_at: row.try_get("activity")?,
        next_follow_up: row.try_get("follow_up")?,
        customer_id: row.try_get("customer_id")?,
        company_id: row.try_get("company_id")?,
        deal_id: row.try_get("deal_id")?,
        converted_at: row.try_get("converted")?,
        import_batch_id: row.try_get("import_batch_id")?,
        created_at: row.try_get("created")?,
        updated_at: row.try_get("updated")?,
    })
}
pub struct SqlSales(pub MySqlPool);
mod activity;
mod contracts;
mod dashboard;
mod deals;
use crate::domain::deals::Board;
use voxie_contracts::contracts::crm::sales::v1::types::{
    ConvertLeadResponse, GetSalesActivityResponse,
};
use voxie_contracts::contracts::crm::sales::v1::types::{
    GetDealBoardResponse, GetDealStatsResponse, ListDealsRequest, ListDealsResponse,
};
pub mod forms;
mod imports;
mod pipelines;
mod search;
mod work;
use crate::domain::Chunk;
use crate::domain::SalesError;
use voxie_contracts::contracts::crm::sales::v1::types::{Deal, DealFields, GetDealResponse};
use voxie_contracts::contracts::crm::sales::v1::types::{
    ImportLeadRowResult, LeadImport, UndoLeadImportResponse,
};
use voxie_contracts::contracts::crm::sales::v1::types::{Pipeline, PipelineFields};
/// Text columns stored as NULL when empty.
fn texts<'a>(lead: &'a Lead, phone: &'a String) -> [(&'static str, &'a String); 14] {
    [
        ("first_name", &lead.first),
        ("last_name", &lead.last),
        ("job_title", &lead.job_title),
        ("email", &lead.email),
        ("phone", &lead.phone),
        ("phone_digits", phone),
        ("website", &lead.website),
        ("linkedin", &lead.linkedin),
        ("industry", &lead.industry),
        ("size", &lead.size),
        ("city", &lead.city),
        ("country", &lead.country),
        ("disqualify_reason", &lead.reason),
        ("notes", &lead.notes),
    ]
}
async fn write(
    conn: &mut sqlx::MySqlConnection,
    business: i64,
    actor: i64,
    id: Option<i64>,
    lead: &Lead,
) -> sqlx::Result<i64> {
    let mut q = sqlx::QueryBuilder::<sqlx::MySql>::new(if id.is_some() {
        "UPDATE crm_leads SET "
    } else {
        "INSERT INTO crm_leads SET "
    });
    if id.is_none() {
        q.push("business_id=")
            .push_bind(business)
            .push(",owner_id=")
            .push_bind(actor)
            .push(",");
    }
    let phone = digits(&lead.phone);
    for (key, value) in texts(lead, &phone) {
        q.push(key)
            .push("=")
            .push_bind((!value.is_empty()).then_some(value.clone()))
            .push(",");
    }
    q.push("company_name=")
        .push_bind(&lead.company)
        .push(",source=")
        .push_bind(&lead.source)
        .push(",status=")
        .push_bind(if id.is_none() { "new" } else { &lead.status })
        .push(",assigned_to=")
        .push_bind(lead.assigned)
        .push(",value=")
        .push_bind(lead.value.map(onion_platform::money::format_cents))
        .push(",billing=")
        .push_bind(&lead.billing);
    if let Some(id) = id {
        q.push(" WHERE business_id=")
            .push_bind(business)
            .push(" AND id=")
            .push_bind(id);
    }
    let result = q.build().execute(conn).await?;
    match id {
        Some(id) => Ok(id),
        None => i64::try_from(result.last_insert_id())
            .map_err(|_| sqlx::Error::Protocol("lead id overflow".into())),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires isolated MySQL"]
    async fn capture_targets_only_the_configured_workspace_and_deduplicates_activation(
    ) -> sqlx::Result<()> {
        let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/sales").await?;
        sqlx::raw_sql("CREATE TABLE businesses(id BIGINT PRIMARY KEY,owner_id BIGINT,name TEXT,slug VARCHAR(64) UNIQUE,is_active BOOLEAN);
            INSERT INTO businesses VALUES(1,10,'CRM','voxire',TRUE),(2,20,'Venue','venue',TRUE);
            CREATE TABLE users(id BIGINT PRIMARY KEY,full_name TEXT,email TEXT);
            INSERT INTO users VALUES(10,NULL,'crm@example.invalid'),(20,'Ada A Test','Venue@example.invalid'),(21,'Inactive','inactive@example.invalid');
            CREATE TABLE authorization_business_members(business_id BIGINT,user_id BIGINT,status TEXT);
            INSERT INTO authorization_business_members VALUES(2,21,'revoked');
            CREATE TABLE config(business_id BIGINT,site_name TEXT,contact_email TEXT,contact_number TEXT);
            INSERT INTO config VALUES(2,' Venue Name ',NULL,'+1 234');
            CREATE TABLE crm_leads(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT,first_name TEXT,last_name TEXT,job_title TEXT,email TEXT,phone TEXT,phone_digits TEXT,company_name TEXT,website TEXT,source TEXT,status TEXT,billing TEXT,notes TEXT,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP);").execute(&pool).await?;
        sqlx::raw_sql("ALTER TABLE crm_leads ADD industry TEXT,ADD size TEXT,ADD country TEXT,ADD city TEXT,ADD linkedin TEXT,ADD disqualify_reason TEXT,ADD assigned_to BIGINT,ADD value DECIMAL(12,2),ADD attempt_count INT DEFAULT 0,ADD last_activity_at TIMESTAMP NULL,ADD next_follow_up DATE,ADD customer_id BIGINT,ADD company_id BIGINT,ADD deal_id BIGINT,ADD converted_at TIMESTAMP NULL,ADD import_batch_id BIGINT,ADD updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP;
            CREATE TABLE crm_tasks(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,owner_id BIGINT,lead_id BIGINT,deal_id BIGINT,title TEXT,type ENUM('call','email','meeting','todo'),due_date DATE,assigned_to BIGINT,completed_at TIMESTAMP NULL,created_by BIGINT,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,flow_task_id BIGINT,KEY idx_crm_tasks_lead(business_id,lead_id),KEY idx_crm_tasks_deal(business_id,deal_id));
            CREATE TABLE flow_projects(id BIGINT PRIMARY KEY AUTO_INCREMENT,workspace_id BIGINT,owner_id BIGINT,business_id BIGINT,name TEXT,visibility TEXT,created_by BIGINT,system_key VARCHAR(32),UNIQUE(business_id,system_key));
            CREATE TABLE flow_status_templates(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,name TEXT,bucket VARCHAR(16),legacy_status VARCHAR(16),color TEXT,sort_order INT);
            CREATE TABLE flow_statuses(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,project_id BIGINT,name TEXT,bucket VARCHAR(16),legacy_status VARCHAR(16),color TEXT,sort_order INT,is_default BOOLEAN,created_by BIGINT);
            CREATE TABLE flow_tasks(id BIGINT PRIMARY KEY AUTO_INCREMENT,project_id BIGINT,workspace_id BIGINT,owner_id BIGINT,business_id BIGINT,title TEXT,assignee_id BIGINT,reporter_id BIGINT,due_date DATE,labels JSON,section_id BIGINT,status_id BIGINT,status VARCHAR(16),completed_at TIMESTAMP NULL,archived BOOLEAN DEFAULT FALSE,parent_task_id BIGINT,epic_id BIGINT,description TEXT,decision_note TEXT);
            CREATE TABLE flow_time_logs(task_id BIGINT);
            CREATE TABLE hr_time_entries(task_id BIGINT,business_id BIGINT);
            CREATE TABLE flow_task_comments(task_id BIGINT);
            CREATE TABLE flow_task_attachments(task_id BIGINT);
            CREATE TABLE flow_task_links(task_id BIGINT,business_id BIGINT);
            CREATE TABLE flow_task_field_values(task_id BIGINT,business_id BIGINT);
            CREATE TABLE flow_cycles(id BIGINT,business_id BIGINT);
            CREATE TABLE flow_cycle_tasks(task_id BIGINT,cycle_id BIGINT);
            CREATE TABLE flow_cycle_carryovers(task_id BIGINT,business_id BIGINT);
            CREATE TABLE flow_task_client_keys(task_id BIGINT,business_id BIGINT);
            CREATE TABLE crm_pipelines(id BIGINT AUTO_INCREMENT PRIMARY KEY,business_id BIGINT,name TEXT,position INT,default_marker TINYINT,UNIQUE(business_id,default_marker));
            CREATE TABLE crm_pipeline_stages(id BIGINT AUTO_INCREMENT PRIMARY KEY,business_id BIGINT,pipeline_id BIGINT,name TEXT,position INT,probability TINYINT UNSIGNED,kind ENUM('open','won','lost'));
            CREATE TABLE crm_deals(products JSON,id BIGINT AUTO_INCREMENT PRIMARY KEY,business_id BIGINT,lead_id BIGINT,title TEXT,customer_id BIGINT,assigned_to BIGINT,status TEXT,last_activity_at TIMESTAMP NULL,next_follow_up DATE,pipeline_id BIGINT,stage_id BIGINT,owner_id BIGINT,company_id BIGINT,contact_name TEXT,company_name TEXT,value DECIMAL(12,2),billing ENUM('one_time','monthly','yearly'),expected_close_date DATE,source TEXT,lost_reason TEXT,closed_at TIMESTAMP NULL,notes TEXT,stage_changed_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE crm_touchpoints(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,customer_id BIGINT,business_id BIGINT,lead_id BIGINT,deal_id BIGINT,type VARCHAR(50),outcome TEXT,notes TEXT,duration_seconds INT,created_by BIGINT,occurred_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,task_id BIGINT UNIQUE);").execute(&pool).await?;
        let repo = SqlSales(pool.clone());
        let (left, right) = tokio::join!(repo.pipelines(1), repo.pipelines(1));
        let left = left.unwrap();
        assert_eq!(left, right.unwrap());
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].stages.len(), 6);
        assert!(matches!(
            repo.delete_pipeline(1, left[0].id).await,
            Err(SalesError::Invalid(_))
        ));
        let mut fields = crate::domain::pipelines::defaults();
        fields.name = "Renewals".into();
        let extra = repo.save_pipeline(1, None, fields.clone()).await.unwrap();
        assert!(matches!(
            repo.delete_pipeline(2, extra.id).await,
            Err(SalesError::MissingPipeline)
        ));
        sqlx::query("INSERT INTO crm_deals(id,business_id,pipeline_id,stage_id) VALUES(77,1,?,?)")
            .bind(extra.id)
            .bind(extra.stages[0].id)
            .execute(&pool)
            .await?;
        fields.name = "Renamed".into();
        assert!(matches!(
            repo.save_pipeline(1, Some(extra.id), fields.clone()).await,
            Err(SalesError::StageInUse)
        ));
        assert_eq!(repo.pipelines(1).await.unwrap()[1], extra);
        fields.stages[0].id = Some(extra.stages[0].id);
        let saved = repo.save_pipeline(1, Some(extra.id), fields).await.unwrap();
        assert_eq!(saved.stages[0].id, extra.stages[0].id);
        assert!(matches!(
            repo.delete_pipeline(1, extra.id).await,
            Err(SalesError::PipelineInUse)
        ));
        sqlx::query("DELETE FROM crm_deals WHERE id=77")
            .execute(&pool)
            .await?;
        repo.delete_pipeline(1, extra.id).await.unwrap();
        assert_eq!(repo.reps(1).await?, [(10, String::new())]);
        assert_eq!(repo.reps(2).await?, [(20, "Ada A Test".into())]);
        assert!(repo.capture(1).await?.is_none());
        let (a, b) = tokio::try_join!(repo.capture(2), repo.capture(2))?;
        assert_ne!(a.is_some(), b.is_some());
        let (_, id, _) = a.or(b).unwrap();
        sqlx::query("INSERT INTO crm_deals(id,business_id,lead_id,customer_id) VALUES(8,1,?,18)")
            .bind(id)
            .execute(&pool)
            .await?;
        sqlx::query("INSERT INTO crm_touchpoints(id,business_id,lead_id,deal_id,type,outcome,notes,created_by) VALUES (1,1,?,NULL,'call','',NULL,10),(2,1,NULL,8,'stage_change','','legacy',10),(3,2,NULL,8,'note','','private',20)").bind(id).execute(&pool).await?;
        // An activity on both the lead and its deal is listed once, across pages.
        sqlx::query("INSERT INTO crm_touchpoints(id,business_id,lead_id,deal_id,type,outcome,created_by) VALUES (4,1,?,8,'call','',10)").bind(id).execute(&pool).await?;
        let mut seen = Vec::new();
        let mut cursor = String::new();
        loop {
            let page = repo.timeline(1, true, 8, cursor, 2).await.unwrap();
            assert!(page.activities.len() <= 2);
            seen.extend(page.activities.iter().map(|a| a.id));
            cursor = page.next_cursor;
            if cursor.is_empty() {
                break;
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, [1, 2, 4]);
        sqlx::query("DELETE FROM crm_touchpoints WHERE id=4")
            .execute(&pool)
            .await?;
        sqlx::query("CREATE TABLE crm_contracts(id BIGINT AUTO_INCREMENT PRIMARY KEY,owner_id BIGINT,business_id BIGINT,lead_id BIGINT,deal_id BIGINT,plan TEXT,mrr DECIMAL(10,2),seats INT,value DECIMAL(12,2),billing ENUM('one_time','monthly','yearly'),start_date DATE,end_date DATE,customer_id BIGINT,signed_at DATE,signed_by_name TEXT,closed_by BIGINT,notes TEXT,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP)").execute(&pool).await?;
        use crate::domain::contracts::Terms;
        use voxie_contracts::contracts::crm::sales::v1::types::CreateContractRequest;
        let mut terms = CreateContractRequest {
            deal_id: Some(8),
            plan: "Annual".into(),
            billing: Some("yearly".into()),
            value: "100".into(),
            ..Default::default()
        };
        assert!(matches!(
            repo.save_contract(2, 20, None, Terms::parse(terms.clone()).unwrap())
                .await,
            Err(SalesError::MissingDeal)
        ));
        let draft = repo
            .save_contract(1, 10, None, Terms::parse(terms.clone()).unwrap())
            .await
            .unwrap();
        assert_eq!(draft.mrr, "8.33");
        assert_eq!(draft.customer_id, Some(18));
        assert!(matches!(
            repo.delete_deal(1, 8).await,
            Err(SalesError::DealHasContract)
        ));
        use voxie_contracts::contracts::crm::sales::v1::types::{DealProduct, DealProducts};
        let mut sale = DealFields {
            products: Some(Box::new(DealProducts {
                items: vec![DealProduct {
                    name: " Seats ".into(),
                    quantity: 3,
                }],
            })),
            company_name: " Example ".into(),
            value: "12.34".into(),
            billing: "monthly".into(),
            ..Default::default()
        };
        crate::domain::deals::normalize(&mut sale).unwrap();
        let (_, opened, _) = repo.save_deal(1, 10, None, sale.clone()).await.unwrap();
        assert_eq!(opened.title, "Example");
        assert_eq!(opened.products, sale.products);
        assert_eq!(opened.products.as_ref().unwrap().items[0].name, "Seats");
        assert_eq!(opened.amount, "148.08");
        let board = Board {
            pipeline: Some(opened.pipeline_id),
            assigned: Some(0),
        };
        let summary = repo.board(1, board, "Example".into()).await.unwrap();
        assert_eq!(summary.columns[0].weighted_amount, "14.80");
        let day = crate::domain::search::day("", 0);
        let stats = repo.deal_stats(1, board, day).await.unwrap();
        assert_eq!(stats.open_amount, "148.08");
        let request = ListDealsRequest {
            pipeline_id: board.pipeline,
            sort: "value".into(),
            limit: 1,
            ..Default::default()
        };
        let page = repo.deals(1, request).await.unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.deals[0], opened);
        let column = ListDealsRequest {
            stage_id: Some(opened.stage_id),
            sort: "stage".into(),
            limit: 10,
            ..Default::default()
        };
        assert_eq!(repo.deals(1, column).await.unwrap().deals, page.deals);
        assert!(opened.closed_at.is_none());
        assert!(matches!(
            repo.deal(2, opened.id).await,
            Err(SalesError::MissingDeal)
        ));
        let mut legacy = sale.clone();
        legacy.products = None;
        let (_, preserved, _) = repo
            .save_deal(1, 10, Some(opened.id), legacy)
            .await
            .unwrap();
        assert_eq!(preserved.products, opened.products);
        sale.products.as_mut().unwrap().items.clear();
        sale.stage_id = Some(left[0].stages[4].id);
        let (_, edited, _) = repo.save_deal(1, 10, Some(opened.id), sale).await.unwrap();
        assert!(edited.products.as_ref().unwrap().items.is_empty());
        assert_eq!(edited.stage_id, opened.stage_id);
        assert_eq!(
            repo.deal(1, opened.id).await.unwrap().deal.as_deref(),
            Some(&edited)
        );
        use crate::domain::deals::Transition;
        use voxie_contracts::contracts::crm::sales::v1::types::ContractFields;
        let lost = repo
            .transition(1, 10, opened.id, Transition::Lose("Price".into()))
            .await
            .unwrap();
        assert_eq!(lost.deal.lost_reason, "Price");
        let again = repo
            .transition(1, 10, opened.id, Transition::Lose("Changed".into()))
            .await
            .unwrap();
        assert_eq!(again.deal.lost_reason, "Price");
        // A lost deal is a real 0%, unlike a pipeline that has closed nothing.
        let stats = repo.deal_stats(1, board, day).await.unwrap();
        assert_eq!((stats.closed_deals, stats.win_rate), (1, 0.0));
        let history = repo
            .timeline(1, true, opened.id, String::new(), 50)
            .await
            .unwrap();
        assert_eq!(history.activities.len(), 1);
        assert_eq!(
            history.activities[0].from_stage.as_deref(),
            Some("Qualified")
        );
        let reopened = repo
            .transition(1, 10, opened.id, Transition::Reopen(None))
            .await
            .unwrap();
        assert!(reopened.deal.closed_at.is_none());
        let bad = ContractFields {
            start_date: Some("bad".into()),
            ..Default::default()
        };
        assert!(matches!(
            repo.transition(1, 10, opened.id, Transition::Win(Some(Box::new(bad))))
                .await,
            Err(SalesError::Invalid(_))
        ));
        assert_eq!(
            repo.deal(1, opened.id).await.unwrap().deal.unwrap().status,
            "open"
        );
        let won = repo
            .transition(1, 10, opened.id, Transition::Win(Some(Box::default())))
            .await
            .unwrap();
        let contract = won.contract.unwrap();
        let stats = repo.deal_stats(1, board, day).await.unwrap();
        assert_eq!(stats.won_amount_this_month, "148.08");
        assert_eq!(stats.win_rate, 100.0);
        assert_eq!(stats.closed_deals, 1);
        assert_eq!(contract.mrr, "12.34");
        assert_eq!(contract.plan, "Example");
        assert_eq!(
            repo.deal(1, opened.id).await.unwrap().contract.as_deref(),
            Some(&contract)
        );
        assert!(matches!(
            repo.delete_deal(1, opened.id).await,
            Err(SalesError::DealHasContract)
        ));
        sqlx::query("DELETE FROM crm_contracts WHERE id=?")
            .bind(contract.id)
            .execute(&pool)
            .await?;
        repo.delete_deal(1, opened.id).await.unwrap();
        assert_eq!(repo.contracts(1, Some(true), 20, 0).await.unwrap().total, 0);
        terms.signed_at = Some("2027-01-01".into());
        let signed = repo
            .save_contract(1, 10, Some(draft.id), Terms::parse(terms).unwrap())
            .await
            .unwrap();
        assert_eq!(signed.lead_id, Some(id));
        assert_eq!(
            repo.contracts(1, Some(true), 20, 0)
                .await
                .unwrap()
                .contracts,
            [signed]
        );
        assert!(matches!(
            repo.contract(2, draft.id).await,
            Err(SalesError::MissingContract)
        ));
        let first = repo.timeline(1, true, 8, String::new(), 1).await.unwrap();
        assert_eq!(first.activities[0].lost_reason.as_deref(), Some("legacy"));
        let next = repo
            .timeline(1, true, 8, first.next_cursor, 1)
            .await
            .unwrap();
        assert_eq!(next.activities[0].id, 1);
        assert!(next.next_cursor.is_empty());
        assert!(matches!(
            repo.delete_activity(1, 2).await,
            Err(SalesError::Immutable)
        ));
        assert!(matches!(
            repo.delete_activity(1, 3).await,
            Err(SalesError::MissingActivity)
        ));
        repo.delete_activity(1, 1).await.unwrap();
        sqlx::query("UPDATE crm_leads SET value=0,next_follow_up='2027-02-01'")
            .execute(&pool)
            .await?;
        let lead = repo.lead(1, id).await?.unwrap();
        assert_eq!(lead.value.as_deref(), Some("0.00"));
        assert_eq!(lead.next_follow_up.as_deref(), Some("2027-02-01"));
        assert!(lead.last_activity_at.is_none());
        assert!(repo.lead(2, id).await?.is_none());
        assert_eq!(repo.facets(1).await?.sources, ["rennili"]);
        assert!(repo.facets(2).await?.sources.is_empty());
        let stored = sqlx::query_as::<_, (i64, i64, String, String, String, String)>(
            "SELECT business_id,owner_id,company_name,last_name,email,phone_digits FROM crm_leads",
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(
            stored,
            (
                1,
                10,
                "Venue Name".into(),
                "A Test".into(),
                "venue@example.invalid".into(),
                "1234".into()
            )
        );
        let input = |assigned| Lead {
            company: "Example".into(),
            assigned,
            billing: "one_time".into(),
            ..Default::default()
        };
        assert!(matches!(
            repo.save(1, 10, None, input(Some(20))).await,
            Err(SalesError::Invalid(_))
        ));
        let (_, other) = repo.save(1, 10, None, input(Some(10))).await.unwrap();
        let (previous, updated) = repo.save(1, 10, Some(other.id), input(None)).await.unwrap();
        assert_eq!(previous, Some(10));
        assert!(updated.assigned_to.is_none());
        let assign = crate::domain::Bulk::Assign(Some(10));
        let (changed, notices) = repo.bulk(1, &[other.id, other.id], &assign).await.unwrap();
        assert_eq!((changed, notices.len()), (1, 1));
        use crate::domain::work::{activity, Change};
        use voxie_contracts::contracts::crm::sales::v1::types::{
            LogActivityRequest, SalesTaskFields,
        };
        let mut call = LogActivityRequest {
            lead_id: Some(other.id),
            r#type: "call".into(),
            outcome: "busy".into(),
            follow_up: Some(Box::new(SalesTaskFields {
                due_date: "2027-01-02".into(),
                deal_id: Some(8),
                ..Default::default()
            })),
            ..Default::default()
        };
        let at = activity(&mut call, 1700000000).unwrap();
        let logged = repo.log(1, 10, call, at).await.unwrap();
        let task = logged.follow_up.unwrap();
        assert_eq!(task.assigned_to, Some(10));
        assert_eq!(task.deal_id, None);
        let worked = repo.lead(1, other.id).await?.unwrap();
        assert_eq!(worked.status, "attempting");
        assert_eq!(worked.attempt_count, 1);
        assert_eq!(worked.next_follow_up.as_deref(), Some("2027-01-02"));
        let today = crate::domain::work::today("2027-01-02");
        use crate::domain::search::Filter;
        use voxie_contracts::contracts::crm::sales::v1::types::ListLeadsRequest;
        for sort in ["newest", "follow_up", "company", "recent_activity"] {
            let mut request = ListLeadsRequest {
                sort: sort.into(),
                limit: 1,
                ..Default::default()
            };
            let first = repo
                .leads(1, Filter::parse(request.clone()).unwrap())
                .await
                .unwrap();
            assert_eq!(first.total, 2);
            assert!(!first.next_cursor.is_empty());
            request.cursor = first.next_cursor;
            let second = repo
                .leads(1, Filter::parse(request).unwrap())
                .await
                .unwrap();
            assert_eq!(second.total, 2);
            assert_ne!(first.leads[0].id, second.leads[0].id);
            assert!(second.next_cursor.is_empty());
        }
        let query = ListLeadsRequest {
            reps: "10".into(),
            contacted: "yes".into(),
            today: "2023-11-14".into(),
            attempts_min: Some(1),
            ..Default::default()
        };
        let stats = repo.stats(1, Filter::parse(query).unwrap()).await.unwrap();
        assert_eq!((stats.calls_today, stats.connected_today), (1, 0));
        assert_eq!(
            stats
                .by_status
                .iter()
                .find(|s| s.status == "attempting")
                .unwrap()
                .count,
            1
        );
        let literal = ListLeadsRequest {
            search: "%".into(),
            ..Default::default()
        };
        assert_eq!(
            repo.leads(1, Filter::parse(literal).unwrap())
                .await
                .unwrap()
                .total,
            0
        );
        let unassigned = ListLeadsRequest {
            reps: "0".into(),
            sources: r#"["rennili"]"#.into(),
            ..Default::default()
        };
        assert_eq!(
            repo.leads(1, Filter::parse(unassigned).unwrap())
                .await
                .unwrap()
                .leads[0]
                .id,
            id
        );
        assert_eq!(repo.counts(1, Some(10), today).await.unwrap().due_today, 1);
        assert_eq!(repo.counts(1, Some(0), today).await.unwrap().due_today, 0);
        let mut filter = voxie_contracts::contracts::crm::sales::v1::types::ListSalesTasksRequest {
            limit: 1,
            due: "today".into(),
            today: today.to_string(),
            ..Default::default()
        };
        crate::domain::work::filter(&mut filter).unwrap();
        let second = repo
            .task(
                1,
                10,
                Change::Create(SalesTaskFields {
                    lead_id: Some(other.id),
                    title: "Second".into(),
                    r#type: "todo".into(),
                    due_date: today.to_string(),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .unwrap();
        let page = repo.tasks(1, filter.clone()).await.unwrap();
        assert_eq!(page.tasks[0].company_name, "Example");
        assert_eq!(page.tasks[0].id, task.id);
        filter.cursor = page.next_cursor;
        assert_eq!(repo.tasks(1, filter).await.unwrap().tasks[0].id, second.id);
        repo.task(1, 10, Change::Delete(second.id)).await.unwrap();
        assert!(matches!(
            repo.task(2, 20, Change::Delete(task.id)).await,
            Err(SalesError::MissingTask)
        ));
        for done in [true, false] {
            let updated = repo
                .task(1, 10, Change::Complete(task.id, done))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(updated.completed_at.is_some(), done);
            assert_eq!(
                repo.lead(1, other.id)
                    .await?
                    .unwrap()
                    .next_follow_up
                    .is_none(),
                done
            );
        }
        repo.task(1, 10, Change::Delete(task.id)).await.unwrap();
        assert_eq!(repo.bulk(1, &[other.id], &assign).await.unwrap().0, 0);
        let status = crate::domain::Bulk::Status("disqualified".into(), "Closed".into());
        assert_eq!(repo.bulk(1, &[other.id], &status).await.unwrap().0, 1);
        assert_eq!(repo.bulk(1, &[other.id], &status).await.unwrap().0, 0);
        sqlx::query("UPDATE crm_leads SET status='qualified' WHERE id=?")
            .bind(id)
            .execute(&pool)
            .await?;
        assert!(matches!(
            repo.remove(1, &[id], true).await,
            Err(SalesError::Converted)
        ));
        assert_eq!(repo.bulk(1, &[id], &status).await.unwrap().0, 0);
        assert!(matches!(
            repo.remove(2, &[other.id], true).await,
            Err(SalesError::Missing)
        ));
        sqlx::query("INSERT INTO crm_tasks(business_id,lead_id) VALUES(1,?),(1,?),(2,?)")
            .bind(id)
            .bind(other.id)
            .bind(other.id)
            .execute(&pool)
            .await?;
        assert_eq!(
            repo.remove(1, &[id, other.id, other.id], false)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM crm_tasks")
                .fetch_one(&pool)
                .await?,
            2
        );
        sqlx::raw_sql("CREATE TABLE crm_companies(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,owner_id BIGINT,name TEXT,website TEXT,industry TEXT,size TEXT,city TEXT,country TEXT,assigned_to BIGINT);
            CREATE TABLE crm_outbox(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,event_type VARCHAR(64),subject_type VARCHAR(64),subject_id BIGINT,payload JSON,dedupe_key VARCHAR(191),occurred_at TIMESTAMP,UNIQUE(business_id,dedupe_key))").execute(&pool).await?;
        let (_, prospect) = repo
            .save(
                1,
                10,
                None,
                Lead {
                    first: "Ada".into(),
                    ..input(Some(10))
                },
            )
            .await
            .unwrap();
        let mut fields = DealFields {
            title: "Example".into(),
            ..Default::default()
        };
        crate::domain::deals::normalize(&mut fields).unwrap();
        let (a, b) = tokio::join!(
            repo.convert(1, 10, prospect.id, Some(fields.clone())),
            repo.convert(1, 10, prospect.id, Some(fields))
        );
        let (result, _) = match (a, b) {
            (Ok(v), Err(SalesError::Converted)) | (Err(SalesError::Converted), Ok(v)) => v,
            _ => panic!("conversion must have a single winner"),
        };
        let opened = result.deal.unwrap();
        assert_eq!(opened.assigned_to, Some(10));
        assert_eq!(opened.contact_name, "Ada");
        assert_eq!(opened.company_id, result.lead.unwrap().company_id);
        let report = repo
            .activity(1, Some(10), 7, crate::domain::search::day("", 0))
            .await
            .unwrap();
        assert_eq!(report.days.len(), 7);
        assert_eq!(report.leads_qualified, 1);
        repo.delete_deal(1, opened.id).await.unwrap();
        assert_eq!(
            repo.lead(1, prospect.id).await?.unwrap().status,
            "connected"
        );
        repo.convert(1, 10, prospect.id, None).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM crm_outbox WHERE subject_type='crm_lead'"
            )
            .fetch_one(&pool)
            .await?,
            1
        );
        sqlx::query("CREATE TABLE crm_import_batches(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,created_by BIGINT,file_name TEXT,total_rows INT,created_count INT DEFAULT 0,updated_count INT DEFAULT 0,skipped_count INT DEFAULT 0,failed_count INT DEFAULT 0,status ENUM('running','completed','undone') DEFAULT 'running',created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,completed_at TIMESTAMP NULL)").execute(&pool).await?;
        let batch = repo.start(1, 10, "fixture.csv".into(), 5).await.unwrap();
        let first = || Lead {
            company: "North".into(),
            email: "a@example.invalid".into(),
            assigned: Some(20),
            ..Default::default()
        };
        let chunk = |rows, fill| Chunk {
            assigned: Some(10),
            source: "csv".into(),
            rows,
            fill,
        };
        let results = repo
            .chunk(
                1,
                10,
                batch.id,
                chunk(
                    vec![
                        (1, first()),
                        (2, first()),
                        (3, Lead::default()),
                        (
                            4,
                            Lead {
                                company: "South".into(),
                                ..Default::default()
                            },
                        ),
                    ],
                    false,
                ),
            )
            .await
            .unwrap();
        assert_eq!(results[0].row, 3);
        assert_eq!(results[1].lead_id, results[2].lead_id);
        let imported = results[1].lead_id.unwrap();
        let fill = Lead {
            phone: "555 0100".into(),
            company: "Changed".into(),
            ..first()
        };
        repo.chunk(1, 10, batch.id, chunk(vec![(5, fill)], true))
            .await
            .unwrap();
        let filled = repo.lead(1, imported).await?.unwrap();
        assert_eq!(filled.company_name, "North");
        assert_eq!(filled.phone, "555 0100");
        assert_eq!(repo.shares(1, batch.id).await?, [(10, 2)]);
        let done = repo.finish(1, batch.id).await.unwrap();
        assert_eq!(
            (done.created, done.skipped, done.failed, done.updated),
            (2, 1, 1, 1)
        );
        assert!(matches!(
            repo.chunk(1, 10, batch.id, chunk(vec![(6, first())], false))
                .await,
            Err(SalesError::ImportClosed)
        ));
        assert!(matches!(
            repo.undo(2, batch.id).await,
            Err(SalesError::MissingImport)
        ));
        sqlx::query("UPDATE crm_leads SET status='connected' WHERE id=?")
            .bind(imported)
            .execute(&pool)
            .await?;
        let undo = repo.undo(1, batch.id).await.unwrap();
        assert_eq!((undo.removed, undo.kept), (1, 1));
        assert!(matches!(
            repo.undo(1, batch.id).await,
            Err(SalesError::ImportClosed)
        ));
        // The Portal keeps rows with an unclear amount out. Corrected and imported on their own,
        // each makes one lead with its value, and a person who is already there stays one lead.
        let person = |first: &str, company: &str| Lead {
            first: first.into(),
            last: "Test".into(),
            company: company.into(),
            value: Some(150_000),
            ..Default::default()
        };
        let before = repo.start(1, 10, "list.csv".into(), 1).await.unwrap();
        repo.chunk(
            1,
            10,
            before.id,
            chunk(vec![(2, person("Sam", "Cedar"))], false),
        )
        .await
        .unwrap();
        repo.finish(1, before.id).await.unwrap();
        for (file, fill, twice) in [
            ("first.csv", false, "skipped"),
            ("again.csv", true, "updated"),
        ] {
            let again = repo.start(1, 10, file.into(), 5).await.unwrap();
            let rows = vec![
                (3, person(&format!("Lee {file}"), "")),
                (
                    4,
                    Lead {
                        email: format!("ana@{file}"),
                        ..person("Ana", "")
                    },
                ),
                (
                    5,
                    Lead {
                        phone: if fill { "71 123 456" } else { "70 123 457" }.into(),
                        ..person("Max", "")
                    },
                ),
                (6, person("Kim", file)),
                (7, person("Sam", "Cedar")),
            ];
            let results = repo
                .chunk(1, 10, again.id, chunk(rows, fill))
                .await
                .unwrap();
            assert_eq!(
                results
                    .iter()
                    .map(|result| result.outcome.as_str())
                    .collect::<Vec<_>>(),
                ["created", "created", "created", "created", twice]
            );
            let saved: (i64, i64) = sqlx::query_as(
                "SELECT COUNT(*),CAST(SUM(value=1500.00) AS SIGNED) FROM crm_leads WHERE business_id=1 AND import_batch_id=?",
            )
            .bind(again.id)
            .fetch_one(&pool)
            .await?;
            assert_eq!(saved, (4, 4));
        }
        let sam: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM crm_leads WHERE business_id=1 AND company_name='Cedar'",
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(sam, 1);
        Ok(())
    }
}
/// Deletes the leads that are not converted. Returns nothing, and changes nothing, when a task got
/// its Work task after the first read.
async fn remove_once(
    pool: &MySqlPool,
    business: i64,
    ids: &[i64],
    single: bool,
) -> Result<Option<i64>, crate::domain::SalesError> {
    use crate::domain::SalesError;
    let seen = work::linked(pool, business, "lead_id", ids, false).await?;
    let mut tx = pool.begin().await?;
    let work = onion_follow_ups::lock_tasks(&mut tx, business, &seen).await?;
    let mut select = sqlx::QueryBuilder::<sqlx::MySql>::new(
        "SELECT id,status FROM crm_leads WHERE business_id=",
    );
    select.push_bind(business).push(" AND id IN (");
    let mut args = select.separated(",");
    for &id in ids {
        args.push_bind(id);
    }
    select.push(") ORDER BY id FOR UPDATE");
    let records = select
        .build_query_as::<(i64, String)>()
        .fetch_all(&mut *tx)
        .await?;
    if single && records.is_empty() {
        return Err(SalesError::Missing);
    }
    let valid: Vec<_> = records
        .into_iter()
        .filter_map(|(id, status)| (status != "qualified").then_some(id))
        .collect();
    if valid.is_empty() {
        return if single {
            Err(SalesError::Converted)
        } else {
            Ok(Some(0))
        };
    }
    let mut gone = work::linked(&mut *tx, business, "lead_id", &valid, true).await?;
    if gone.iter().any(|task| !seen.contains(task)) {
        tx.rollback().await?;
        return Ok(None);
    }
    gone.retain(|task| work.contains(task));
    for (table, key) in [
        ("crm_tasks", "lead_id"),
        ("crm_touchpoints", "lead_id"),
        ("crm_leads", "id"),
    ] {
        let mut q = sqlx::QueryBuilder::<sqlx::MySql>::new(format!(
            "DELETE FROM {table} WHERE business_id="
        ));
        q.push_bind(business).push(format!(" AND {key} IN ("));
        let mut args = q.separated(",");
        for &id in &valid {
            args.push_bind(id);
        }
        q.push(")").build().execute(&mut *tx).await?;
    }
    onion_follow_ups::release(&mut tx, business, &gone).await?;
    tx.commit().await?;
    Ok(Some(valid.len() as i64))
}
#[async_trait::async_trait]
impl Repository for SqlSales {
    async fn imports(&self, b: i64) -> Result<Vec<LeadImport>, SalesError> {
        imports::list(&self.0, b).await
    }
    async fn start(
        &self,
        b: i64,
        actor: i64,
        name: String,
        total: i32,
    ) -> Result<LeadImport, SalesError> {
        imports::start(&self.0, b, actor, name, total).await
    }
    async fn chunk(
        &self,
        b: i64,
        actor: i64,
        id: i64,
        chunk: Chunk,
    ) -> Result<Vec<ImportLeadRowResult>, SalesError> {
        imports::rows(&self.0, b, actor, id, chunk).await
    }
    async fn finish(&self, b: i64, id: i64) -> Result<LeadImport, SalesError> {
        imports::finish(&self.0, b, id).await
    }
    async fn shares(&self, b: i64, id: i64) -> sqlx::Result<Vec<(i64, i64)>> {
        sqlx::query_as("SELECT assigned_to,COUNT(*) FROM crm_leads WHERE business_id=? AND import_batch_id=? AND assigned_to IS NOT NULL GROUP BY assigned_to ORDER BY assigned_to LIMIT 500").bind(b).bind(id).fetch_all(&self.0).await
    }
    async fn undo(&self, b: i64, id: i64) -> Result<UndoLeadImportResponse, SalesError> {
        imports::undo(&self.0, b, id).await
    }
    async fn activity(
        &self,
        b: i64,
        rep: Option<i64>,
        days: i32,
        day: (chrono::NaiveDate, chrono::Duration),
    ) -> Result<GetSalesActivityResponse, SalesError> {
        activity::report(&self.0, b, rep, days, day).await
    }
    async fn convert(
        &self,
        b: i64,
        actor: i64,
        id: i64,
        fields: Option<DealFields>,
    ) -> Result<(ConvertLeadResponse, String), SalesError> {
        deals::convert(&self.0, b, actor, id, fields).await
    }
    async fn deals(&self, b: i64, f: ListDealsRequest) -> Result<ListDealsResponse, SalesError> {
        deals::list(&self.0, b, f).await
    }
    async fn board(
        &self,
        b: i64,
        f: Board,
        search: String,
    ) -> Result<GetDealBoardResponse, SalesError> {
        deals::board(&self.0, b, f, search).await
    }
    async fn deal_stats(
        &self,
        b: i64,
        f: Board,
        day: (chrono::NaiveDate, chrono::Duration),
    ) -> Result<GetDealStatsResponse, SalesError> {
        deals::stats(&self.0, b, f, day).await
    }
    async fn transition(
        &self,
        b: i64,
        actor: i64,
        id: i64,
        change: crate::domain::deals::Transition,
    ) -> Result<crate::domain::deals::Moved, SalesError> {
        deals::transition(&self.0, b, actor, id, change).await
    }
    async fn deal(&self, b: i64, id: i64) -> Result<GetDealResponse, SalesError> {
        deals::detail(&self.0, b, id).await
    }
    async fn save_deal(
        &self,
        b: i64,
        actor: i64,
        id: Option<i64>,
        fields: DealFields,
    ) -> Result<(Option<i64>, Deal, String), SalesError> {
        deals::save(&self.0, b, actor, id, fields).await
    }
    async fn delete_deal(&self, b: i64, id: i64) -> Result<(), SalesError> {
        deals::delete(&self.0, b, id).await
    }
    async fn contracts(
        &self,
        b: i64,
        signed: Option<bool>,
        limit: i32,
        offset: i32,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::ListContractsResponse, SalesError>
    {
        contracts::list(&self.0, b, signed, limit, offset).await
    }
    async fn contract(
        &self,
        b: i64,
        id: i64,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::Contract, SalesError> {
        contracts::read(&mut *self.0.acquire().await?, b, id).await
    }
    async fn save_contract(
        &self,
        b: i64,
        actor: i64,
        id: Option<i64>,
        terms: crate::domain::contracts::Terms,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::Contract, SalesError> {
        contracts::save(&self.0, b, actor, id, terms).await
    }
    async fn pipelines(&self, b: i64) -> Result<Vec<Pipeline>, SalesError> {
        pipelines::list(&self.0, b).await
    }
    async fn save_pipeline(
        &self,
        b: i64,
        id: Option<i64>,
        p: PipelineFields,
    ) -> Result<Pipeline, SalesError> {
        pipelines::save(&self.0, b, id, p).await
    }
    async fn delete_pipeline(&self, b: i64, id: i64) -> Result<(), SalesError> {
        pipelines::delete(&self.0, b, id).await
    }
    async fn leads(
        &self,
        b: i64,
        f: crate::domain::search::Filter,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::ListLeadsResponse, SalesError>
    {
        search::leads(&self.0, b, f).await
    }
    async fn stats(
        &self,
        b: i64,
        f: crate::domain::search::Filter,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::GetLeadStatsResponse, SalesError>
    {
        search::stats(&self.0, b, f).await
    }
    async fn counts(
        &self,
        b: i64,
        assigned: Option<i64>,
        today: chrono::NaiveDate,
    ) -> Result<
        voxie_contracts::contracts::crm::sales::v1::types::GetSalesTaskCountsResponse,
        SalesError,
    > {
        let (overdue,due_today,upcoming)=sqlx::query_as::<_,(i64,i64,i64)>("SELECT COUNT(IF(due_date<?,1,NULL)),COUNT(IF(due_date=?,1,NULL)),COUNT(IF(due_date>?,1,NULL)) FROM crm_tasks WHERE business_id=? AND completed_at IS NULL AND (? IS NULL OR COALESCE(assigned_to,0)=?)")
            .bind(today).bind(today).bind(today).bind(b).bind(assigned).bind(assigned).fetch_one(&self.0).await?;
        Ok(
            voxie_contracts::contracts::crm::sales::v1::types::GetSalesTaskCountsResponse {
                overdue,
                due_today,
                upcoming,
            },
        )
    }
    async fn tasks(
        &self,
        b: i64,
        f: voxie_contracts::contracts::crm::sales::v1::types::ListSalesTasksRequest,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::ListSalesTasksResponse, SalesError>
    {
        work::list(&self.0, b, f).await
    }
    async fn task(
        &self,
        business: i64,
        actor: i64,
        change: crate::domain::work::Change,
    ) -> Result<Option<voxie_contracts::contracts::crm::sales::v1::types::SalesTask>, SalesError>
    {
        work::task(&self.0, business, actor, change).await
    }
    async fn work_tasks(&self, b: i64, key: &str, ids: &[i64]) -> sqlx::Result<Vec<i64>> {
        work::linked(&self.0, b, key, ids, false).await
    }
    async fn log(
        &self,
        business: i64,
        actor: i64,
        input: voxie_contracts::contracts::crm::sales::v1::types::LogActivityRequest,
        at: i64,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::LogActivityResponse, SalesError>
    {
        work::log(&self.0, business, actor, input, at).await
    }
    async fn timeline(
        &self,
        business: i64,
        deal: bool,
        id: i64,
        cursor: String,
        limit: i32,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::ListActivitiesResponse, SalesError>
    {
        use crate::domain::timeline::{Cursor, StageChange};
        use voxie_contracts::contracts::crm::sales::v1::types::{Activity, ListActivitiesResponse};
        let (lead, deal) = if deal {
            let lead = sqlx::query_scalar::<_, Option<i64>>(
                "SELECT lead_id FROM crm_deals WHERE business_id=? AND id=?",
            )
            .bind(business)
            .bind(id)
            .fetch_optional(&self.0)
            .await?
            .ok_or(SalesError::MissingDeal)?;
            (lead, Some(id))
        } else {
            if sqlx::query("SELECT id FROM crm_leads WHERE business_id=? AND id=?")
                .bind(business)
                .bind(id)
                .fetch_optional(&self.0)
                .await?
                .is_none()
            {
                return Err(SalesError::Missing);
            }
            (Some(id), None)
        };
        let cursor = Cursor::decode(&cursor, "activity")?;
        let time = cursor.as_ref().map(Cursor::at).transpose()?;
        let before = cursor.map(|c| c.id);
        // Each side reads its own index in order; an OR would read every activity in the business.
        let rows=sqlx::query("SELECT t.*,CAST(t.occurred_at AS DATETIME(6)) occurred FROM (
            (SELECT id FROM crm_touchpoints WHERE business_id=? AND lead_id=? AND (? IS NULL OR (occurred_at,id)<(?,?)) ORDER BY occurred_at DESC,id DESC LIMIT ?)
            UNION (SELECT id FROM crm_touchpoints WHERE business_id=? AND deal_id=? AND (? IS NULL OR (occurred_at,id)<(?,?)) ORDER BY occurred_at DESC,id DESC LIMIT ?)
            ) page JOIN crm_touchpoints t ON t.id=page.id ORDER BY t.occurred_at DESC,t.id DESC LIMIT ?")
            .bind(business).bind(lead).bind(time).bind(time).bind(before).bind(limit+1)
            .bind(business).bind(deal).bind(time).bind(time).bind(before).bind(limit+1)
            .bind(limit+1).fetch_all(&self.0).await?;
        let mut page = ListActivitiesResponse::default();
        let more = rows.len() > limit as usize;
        for row in rows.into_iter().take(limit as usize) {
            let kind: String = row.try_get("type")?;
            let mut notes = row
                .try_get::<Option<String>, _>("notes")?
                .unwrap_or_default();
            let stage = if kind == "stage_change" {
                StageChange::parse(std::mem::take(&mut notes))
            } else {
                StageChange::default()
            };
            let at = row
                .try_get::<chrono::NaiveDateTime, _>("occurred")?
                .and_utc();
            let id = row.try_get("id")?;
            page.activities.push(Activity {
                id,
                lead_id: row.try_get("lead_id")?,
                deal_id: row.try_get("deal_id")?,
                r#type: kind,
                outcome: row.try_get("outcome")?,
                notes,
                from_stage: stage.from,
                to_stage: stage.to,
                lost_reason: stage.reason,
                duration_seconds: row.try_get("duration_seconds")?,
                created_by: row.try_get("created_by")?,
                occurred_at: at.timestamp(),
            });
            if more && page.activities.len() == limit as usize {
                page.next_cursor = Cursor::encode(
                    "activity",
                    at.format("%Y-%m-%dT%H:%M:%S%.fZ").to_string(),
                    id,
                )
            }
        }
        Ok(page)
    }
    async fn delete_activity(&self, business: i64, id: i64) -> Result<(), SalesError> {
        let mut tx = self.0.begin().await?;
        let kind = sqlx::query_scalar::<_, String>(
            "SELECT type FROM crm_touchpoints WHERE business_id=? AND id=? FOR UPDATE",
        )
        .bind(business)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(SalesError::MissingActivity)?;
        if kind == "stage_change" {
            return Err(SalesError::Immutable);
        }
        sqlx::query("DELETE FROM crm_touchpoints WHERE business_id=? AND id=?")
            .bind(business)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
    async fn bulk(
        &self,
        business: i64,
        ids: &[i64],
        change: &crate::domain::Bulk,
    ) -> Result<(i64, Vec<crate::domain::Handover>), SalesError> {
        use crate::domain::{Bulk, Handover};
        let mut tx = self.0.begin().await?;
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new("UPDATE crm_leads SET ");
        let mut changes = Vec::new();
        match change {
            Bulk::Assign(next) => {
                validate_assignee(&mut tx, business, *next).await?;
                let mut select=sqlx::QueryBuilder::<sqlx::MySql>::new("SELECT id,assigned_to,COALESCE(NULLIF(company_name,''),TRIM(CONCAT_WS(' ',first_name,last_name))) FROM crm_leads WHERE business_id=");
                select.push_bind(business).push(" AND id IN (");
                let mut args = select.separated(",");
                for &id in ids {
                    args.push_bind(id);
                }
                let refs = select
                    .push(") ORDER BY id FOR UPDATE")
                    .build_query_as::<(i64, Option<i64>, String)>()
                    .fetch_all(&mut *tx)
                    .await?;
                changes = refs
                    .into_iter()
                    .filter_map(|(id, previous, title)| {
                        (previous != *next).then_some(Handover {
                            id,
                            previous,
                            title,
                        })
                    })
                    .collect();
                query
                    .push("assigned_to=")
                    .push_bind(*next)
                    .push(" WHERE NOT (assigned_to <=> ")
                    .push_bind(*next)
                    .push(")");
            }
            Bulk::Status(status, reason) => {
                let reason = (!reason.is_empty()).then_some(reason.as_str());
                query
                    .push("status=")
                    .push_bind(status)
                    .push(",disqualify_reason=")
                    .push_bind(reason)
                    .push(" WHERE status<>'qualified' AND (status<>")
                    .push_bind(status)
                    .push(" OR NOT (BINARY disqualify_reason <=> ")
                    .push_bind(reason)
                    .push("))");
            }
        }
        query
            .push(" AND business_id=")
            .push_bind(business)
            .push(" AND id IN (");
        let mut args = query.separated(",");
        for &id in ids {
            args.push_bind(id);
        }
        let count = query
            .push(")")
            .build()
            .execute(&mut *tx)
            .await?
            .rows_affected();
        tx.commit().await?;
        Ok((count as i64, changes))
    }
    async fn save(
        &self,
        business: i64,
        actor: i64,
        id: Option<i64>,
        mut lead: Lead,
    ) -> Result<(Option<i64>, Record), SalesError> {
        let mut tx = self.0.begin().await?;
        validate_assignee(&mut tx, business, lead.assigned).await?;
        let previous = if let Some(id) = id {
            let (status, assigned) = sqlx::query_as::<_, (String, Option<i64>)>(
                "SELECT status,assigned_to FROM crm_leads WHERE id=? AND business_id=? FOR UPDATE",
            )
            .bind(id)
            .bind(business)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(SalesError::Missing)?;
            lead.changes(&status)?;
            assigned
        } else {
            None
        };
        let id = write(&mut tx, business, actor, id, &lead).await?;
        tx.commit().await?;
        Ok((
            previous,
            self.lead(business, id).await?.ok_or(SalesError::Missing)?,
        ))
    }
    async fn remove(
        &self,
        business: i64,
        ids: &[i64],
        single: bool,
    ) -> Result<i64, crate::domain::SalesError> {
        for _ in 0..work::DELETE_TRIES {
            if let Some(count) = remove_once(&self.0, business, ids, single).await? {
                return Ok(count);
            }
        }
        Err(crate::domain::SalesError::Busy)
    }
    async fn lead(&self, business: i64, id: i64) -> sqlx::Result<Option<Record>> {
        sqlx::query(sqlx::AssertSqlSafe(format!("{LEADS} AND id=?")))
            .bind(business)
            .bind(id)
            .fetch_optional(&self.0)
            .await?
            .map(record)
            .transpose()
    }
    async fn facets(&self, business: i64) -> sqlx::Result<ListLeadFacetsResponse> {
        let values = |column: &'static str| async move {
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT DISTINCT {column} FROM crm_leads WHERE business_id=? AND {column}<>'' ORDER BY {column} LIMIT 500"))).bind(business).fetch_all(&self.0).await
        };
        let (sources, industries, sizes, countries, cities) = tokio::try_join!(
            values("source"),
            values("industry"),
            values("size"),
            values("country"),
            values("city"),
        )?;
        Ok(ListLeadFacetsResponse {
            sources,
            industries,
            sizes,
            countries,
            cities,
        })
    }
    async fn reps(&self, business: i64) -> sqlx::Result<Vec<(i64, String)>> {
        Ok(active_users(&self.0, business)
            .await?
            .into_iter()
            .map(|(id, name, _)| (id, name))
            .collect())
    }
    async fn capture(&self, venue: i64) -> sqlx::Result<Option<(i64, i64, Lead)>> {
        let mut tx = self.0.begin().await?;
        let Some((business, owner)) = target(&mut tx).await? else {
            return Ok(None);
        };
        if business == venue {
            return Ok(None);
        }
        let (name,site,slug,email,phone,full,account)=sqlx::query_as::<_,(String,String,String,String,String,String,String)>("SELECT b.name,COALESCE(c.site_name,''),COALESCE(b.slug,''),COALESCE(c.contact_email,''),COALESCE(c.contact_number,''),COALESCE(u.full_name,''),COALESCE(u.email,'') FROM businesses b LEFT JOIN config c ON c.business_id=b.id LEFT JOIN users u ON u.id=b.owner_id WHERE b.id=? AND b.is_active=TRUE LIMIT 1").bind(venue).fetch_one(&mut *tx).await?;
        let mut parts = if full.trim().is_empty() {
            &account
        } else {
            &full
        }
        .split_whitespace();
        let mut lead = Lead {
            first: parts.next().unwrap_or_default().into(),
            last: parts.collect::<Vec<_>>().join(" "),
            company: if site.trim().is_empty() { name } else { site },
            email: if email.trim().is_empty() {
                account
            } else {
                email
            },
            phone,
            source: "rennili".into(),
            website: if slug.trim().is_empty() {
                String::new()
            } else {
                format!("https://rennili.rtylr.com/{}", slug.trim())
            },
            notes: format!("Signed up for free Rennili pager (business #{venue})"),
            ..Default::default()
        };
        lead.normalize()
            .map_err(|_| sqlx::Error::Protocol("invalid venue contact".into()))?;
        let search = if lead.email.is_empty() {
            &lead.company
        } else {
            &lead.email
        };
        if !search.is_empty() {
            let (pattern, phone) = search::patterns(search);
            let matches=sqlx::query_as::<_,(String,String)>("SELECT COALESCE(email,''),company_name FROM crm_leads WHERE business_id=? AND source=? AND (company_name LIKE ? OR CONCAT_WS(' ',first_name,last_name) LIKE ? OR email LIKE ? OR job_title LIKE ? OR phone_digits LIKE ?) ORDER BY created_at DESC,id DESC LIMIT 20")
                .bind(business).bind(&lead.source).bind(&pattern).bind(&pattern).bind(&pattern).bind(&pattern).bind(phone).fetch_all(&mut *tx).await?;
            if matches.iter().any(|(email, company)| {
                if lead.email.is_empty() {
                    company.to_lowercase() == lead.company.to_lowercase()
                } else {
                    email.to_lowercase() == lead.email
                }
            }) {
                return Ok(None);
            }
        }
        let id = write(&mut tx, business, owner, None, &lead).await?;
        tx.commit().await?;
        Ok(Some((business, id, lead)))
    }
}
/// The workspace that receives Voxire's own leads, and its owner. Its row is
/// locked so two arrivals from one person cannot both create a lead.
async fn target(tx: &mut sqlx::MySqlConnection) -> sqlx::Result<Option<(i64, i64)>> {
    let configured = env_trimmed("VOXIRE_CRM_BUSINESS_ID")
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0);
    let slug = env_trimmed("VOXIRE_CRM_BUSINESS_SLUG");
    let target=sqlx::query_as::<_,(i64,i64)>("SELECT id,COALESCE(owner_id,0) FROM businesses WHERE is_active=TRUE AND (id=? OR (? IS NULL AND slug=?)) LIMIT 1 FOR UPDATE")
        .bind(configured).bind(configured).bind(if slug.is_empty(){"voxire"}else{&slug}).fetch_optional(tx).await?;
    Ok(target.filter(|(_, owner)| *owner > 0))
}
async fn validate_assignee(
    conn: &mut sqlx::MySqlConnection,
    business: i64,
    assigned: Option<i64>,
) -> Result<(), SalesError> {
    if let Some(user) = assigned.filter(|id| *id > 0) {
        if sqlx::query("SELECT id FROM businesses b WHERE b.id=? AND COALESCE(b.is_active,TRUE)=TRUE AND (b.owner_id=? OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=? AND m.status='active'))")
            .bind(business).bind(user).bind(user).fetch_optional(conn).await?.is_none(){return Err(SalesError::Invalid("Assignee is not a member of this business".into()))}
    }
    Ok(())
}

#[derive(serde::Deserialize, Default)]
struct CustomerLinkedEvent {
    #[serde(default)]
    source_type: String,
    #[serde(default)]
    source_id: i64,
    #[serde(default)]
    customer_id: i64,
}

/// Records the customer a converted lead's person became on the lead, its
/// deals and their contracts, once per link.
pub async fn link_lead_customer(
    pool: &MySqlPool,
    business_id: i64,
    lead_id: i64,
    customer_id: i64,
) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE crm_leads SET customer_id = ? WHERE id = ? AND business_id = ?")
        .bind(customer_id)
        .bind(lead_id)
        .bind(business_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE crm_deals SET customer_id = ? \
         WHERE business_id = ? AND lead_id = ? AND customer_id IS NULL",
    )
    .bind(customer_id)
    .bind(business_id)
    .bind(lead_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE crm_contracts SET customer_id = ? \
         WHERE business_id = ? AND customer_id IS NULL AND deal_id IN ( \
           SELECT d.id FROM crm_deals d WHERE d.business_id = ? AND d.lead_id = ? \
         )",
    )
    .bind(customer_id)
    .bind(business_id)
    .bind(business_id)
    .bind(lead_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub struct LinkedCustomerSubscriber {
    pool: MySqlPool,
    backplane: std::sync::Arc<onion_platform::backplane::Backplane>,
}

impl LinkedCustomerSubscriber {
    pub fn new(
        pool: MySqlPool,
        backplane: std::sync::Arc<onion_platform::backplane::Backplane>,
    ) -> Self {
        Self { pool, backplane }
    }
}

#[async_trait::async_trait]
impl onion_platform::eventbus::EventSubscriber for LinkedCustomerSubscriber {
    async fn dispatch_event(&self, event: &onion_platform::eventbus::Event) -> Result<(), String> {
        if event.event_type != "crm_customer_linked" {
            return Ok(());
        }
        let linked: CustomerLinkedEvent = serde_json::from_str(&event.payload)
            .map_err(|error| format!("decode crm customer link event: {error}"))?;
        if linked.source_type != "crm_lead" {
            return Ok(());
        }
        if event.business_id <= 0 || linked.source_id <= 0 || linked.customer_id <= 0 {
            return Err(
                "crm customer link event requires positive business, source, and customer ids"
                    .to_string(),
            );
        }
        link_lead_customer(
            &self.pool,
            event.business_id,
            linked.source_id,
            linked.customer_id,
        )
        .await
        .map_err(|error| error.to_string())?;
        self.backplane
            .invalidate(&[format!("cache:crm_sales:{}:*", event.business_id)])
            .await;
        Ok(())
    }
}
