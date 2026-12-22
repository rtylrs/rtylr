use crate::domain::Definition;
use onion_platform::email::{
    escape,
    queue::{self, Message},
};
use serde_json::Value;
use sqlx::MySqlPool;
#[cfg(test)]
#[tokio::test]
#[ignore = "requires isolated MySQL fixture"]
async fn replay_and_invalid_plans_do_not_queue_extra_mail() -> sqlx::Result<()> {
    use crate::{application::Repository, infrastructure::SqlAutomations};
    let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/automations").await?;
    sqlx::raw_sql("CREATE TABLE crm_automations(id BIGINT AUTO_INCREMENT PRIMARY KEY,business_id BIGINT,owner_id BIGINT,name TEXT,trigger_type TEXT,trigger_config JSON,actions JSON,is_active BOOLEAN,run_count INT DEFAULT 0,last_run_at TIMESTAMP NULL,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,updated_at TIMESTAMP NULL);
    CREATE TABLE automation_runs(id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY,business_id BIGINT,automation_id BIGINT,event_id BIGINT UNSIGNED,status VARCHAR(20) DEFAULT 'pending',attempts TINYINT UNSIGNED DEFAULT 0,max_attempts TINYINT UNSIGNED DEFAULT 3,next_attempt_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,completed_at TIMESTAMP NULL,last_error TEXT,UNIQUE(business_id,automation_id,event_id));
    CREATE TABLE platform_events(id BIGINT UNSIGNED PRIMARY KEY,business_id BIGINT,payload JSON);
    CREATE TABLE crm_customers(id BIGINT PRIMARY KEY,business_id BIGINT,email TEXT);
    INSERT INTO crm_customers VALUES(7,1,'customer@example.invalid'),(8,2,'other@example.invalid');
    INSERT INTO platform_events VALUES(5,1,JSON_OBJECT('customer_id','7')),(6,1,JSON_OBJECT('customer_id',8));
    CREATE TABLE email_jobs(id BIGINT UNSIGNED PRIMARY KEY AUTO_INCREMENT,priority TINYINT,to_email TEXT,subject TEXT,html TEXT,text_body TEXT,from_email TEXT,reply_to TEXT,dedupe_key VARCHAR(191) UNIQUE)").execute(&pool).await?;
    let repo = SqlAutomations(pool.clone());
    let definition = |actions| Definition {
        name: "Order".into(),
        trigger_type: "order_created".into(),
        trigger_config: serde_json::json!({}),
        actions,
        is_active: true,
    };
    let id = repo
        .create(
            1,
            10,
            definition(serde_json::json!([{"type":"send_email","body":"A & B"}])),
        )
        .await?;
    assert!(!repo.delete(2, id).await?);
    repo.create(
        1,
        10,
        definition(serde_json::json!(["send_email", "award_points"])),
    )
    .await?;
    assert_eq!(repo.list(1).await?.len(), 2);
    for event in [5, 5, 6] {
        dispatch(&pool, 1, event, "order_created").await?
    }
    process(&pool).await?;
    let dead =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM automation_runs WHERE status='dead'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(dead, 3);
    sqlx::query("UPDATE automation_runs SET status='running',updated_at=NOW()-INTERVAL 20 MINUTE WHERE status='succeeded'").execute(&pool).await?;
    process(&pool).await?;
    let queued = sqlx::query_as::<_, (String, String)>("SELECT to_email,html FROM email_jobs")
        .fetch_all(&pool)
        .await?;
    assert_eq!(
        queued,
        [("customer@example.invalid".into(), "<p>A &amp; B</p>".into())]
    );
    Ok(())
}

pub async fn dispatch(pool: &MySqlPool, b: i64, event: u64, kind: &str) -> sqlx::Result<()> {
    let ids = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM crm_automations WHERE business_id=? AND trigger_type=? AND is_active=TRUE",
    )
    .bind(b)
    .bind(kind)
    .fetch_all(pool)
    .await?;
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO automation_runs(business_id,automation_id,event_id) ",
    )
    .push_values(ids, |mut row, id| {
        row.push_bind(b).push_bind(id).push_bind(event);
    })
    .push(" ON DUPLICATE KEY UPDATE id=id")
    .build()
    .execute(pool)
    .await?;
    Ok(())
}

enum Failure {
    Permanent(String),
    Retry(&'static str),
}
async fn execute(pool: &MySqlPool, run: u64, b: i64, id: i64, event: u64) -> Result<(), Failure> {
    use Failure::*;
    let (active, actions) = sqlx::query_as::<_, (Option<bool>, Option<Value>)>(
        "SELECT is_active,actions FROM crm_automations WHERE business_id=? AND id=?",
    )
    .bind(b)
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|_| Retry("loading automation"))?
    .ok_or_else(|| Permanent(format!("automation {id} no longer exists in business {b}")))?;
    if active != Some(true) {
        return Err(Permanent(format!("automation {id} is not active")));
    }
    let payload = sqlx::query_scalar::<_, Value>(
        "SELECT payload FROM platform_events WHERE id=? AND business_id=?",
    )
    .bind(event)
    .bind(b)
    .fetch_optional(pool)
    .await
    .map_err(|_| Retry("loading event"))?
    .ok_or_else(|| Permanent(format!("event {event} no longer exists in business {b}")))?;
    let mut f = Definition {
        actions: actions.unwrap_or_default(),
        ..Default::default()
    };
    f.normalize_actions()
        .map_err(|e| Permanent(format!("stored actions are invalid: {e}")))?;
    let actions = f
        .actions
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or_else(|| Permanent("automation has no actions".into()))?;
    // Validate the complete plan before queueing even the first message.
    for a in actions {
        if a["type"] != "send_email" {
            return Err(Permanent(format!(
                "action {} is declared but not implemented by this build",
                a["type"]
            )));
        }
    }
    let customer = &payload["customer_id"];
    let customer = customer
        .as_i64()
        .or_else(|| customer.as_str()?.trim().parse().ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| {
            Permanent(format!(
                "send_email needs a customer and event {event} has none"
            ))
        })?;
    let to = sqlx::query_scalar::<_, Option<String>>(
        "SELECT email FROM crm_customers WHERE business_id=? AND id=?",
    )
    .bind(b)
    .bind(customer)
    .fetch_optional(pool)
    .await
    .map_err(|_| Retry("loading customer"))?
    .ok_or_else(|| Permanent(format!("customer {customer} is not in business {b}")))?
    .filter(|s| !s.is_empty())
    .ok_or_else(|| Permanent(format!("customer {customer} has no email address")))?;
    for (index, a) in actions.iter().enumerate() {
        let subject = a["subject"]
            .as_str()
            .filter(|v| !v.is_empty())
            .unwrap_or("Thank you for your order");
        let body = a["body"]
            .as_str()
            .filter(|v| !v.is_empty())
            .unwrap_or("Thank you for your order.");
        queue::enqueue(
            pool,
            &Message {
                to: to.clone(),
                subject: subject.into(),
                html: format!("<p>{}</p>", escape(body)),
                text: body.into(),
                priority: 1,
                dedupe_key: format!("automation_run:{run}:action:{index}"),
                ..Default::default()
            },
        )
        .await
        .map_err(|_| Retry("queueing automation email"))?;
    }
    if sqlx::query("UPDATE crm_automations SET run_count=run_count+1,last_run_at=NOW() WHERE business_id=? AND id=?").bind(b).bind(id).execute(pool).await.is_err(){
        eprintln!("automations: failed to record execution for run {run}");
    }
    Ok(())
}
pub async fn process(pool: &MySqlPool) -> sqlx::Result<()> {
    if sqlx::query("UPDATE automation_runs SET status=IF(attempts>=max_attempts,'dead','failed'),next_attempt_at=NOW(),last_error='run was abandoned while executing and has been requeued',updated_at=NOW() WHERE status='running' AND updated_at<DATE_SUB(NOW(),INTERVAL 900 SECOND)").execute(pool).await.is_err(){
        eprintln!("automations: failed to recover abandoned runs");
    }
    let rows=sqlx::query_as::<_,(u64,i64,i64,u64,u8)>("SELECT id,business_id,automation_id,event_id,attempts FROM automation_runs WHERE status IN ('pending','failed') AND next_attempt_at<=NOW() ORDER BY next_attempt_at,id LIMIT 50").fetch_all(pool).await?;
    for (run, b, id, event, attempts) in rows {
        match sqlx::query("UPDATE automation_runs SET status='running',attempts=attempts+1,updated_at=NOW() WHERE id=? AND status IN ('pending','failed')").bind(run).execute(pool).await{
            Ok(result) if result.rows_affected()==1=>{},
            Ok(_)=>continue,
            Err(_)=>{eprintln!("automations: failed to claim run {run}");continue}
        }
        let result=match execute(pool,run,b,id,event).await{
            Ok(())=>sqlx::query("UPDATE automation_runs SET status='succeeded',completed_at=NOW(),last_error=NULL,updated_at=NOW() WHERE id=?").bind(run).execute(pool).await,
            Err(Failure::Permanent(reason))=>sqlx::query("UPDATE automation_runs SET status='dead',last_error=?,updated_at=NOW() WHERE id=?").bind(reason).bind(run).execute(pool).await,
            Err(Failure::Retry(reason))=>{
                let delay=(60i64<<attempts.saturating_sub(1).min(6)).min(3600);
                sqlx::query("UPDATE automation_runs SET status=IF(attempts>=max_attempts,'dead','failed'),next_attempt_at=DATE_ADD(NOW(),INTERVAL ? SECOND),last_error=?,updated_at=NOW() WHERE id=?").bind(delay).bind(reason).bind(run).execute(pool).await
            }
        };
        if result.is_err() {
            eprintln!("automations: failed to record outcome for run {run}")
        }
    }
    Ok(())
}
