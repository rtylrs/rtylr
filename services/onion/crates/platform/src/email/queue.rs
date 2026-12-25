use super::{crypto::Keys, Mailer, SendError};
use sha2::{Digest, Sha256};
use sqlx::MySqlPool;
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::watch,
    task::JoinSet,
    time::{interval, timeout},
};

#[derive(Default)]
pub struct Message {
    pub to: String,
    pub subject: String,
    pub html: String,
    pub text: String,
    pub from: String,
    pub reply_to: String,
    pub priority: i8,
    pub dedupe_key: String,
}

pub async fn enqueue(pool: &MySqlPool, msg: &Message) -> sqlx::Result<()> {
    let keys = Keys::load();
    let mut sql=String::from("INSERT INTO email_jobs(priority,to_email,subject,html,text_body,from_email,reply_to,dedupe_key) VALUES(?,?,?,?,NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''))");
    if !msg.dedupe_key.is_empty() {
        sql.push_str(" ON DUPLICATE KEY UPDATE id=id")
    }
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(msg.priority.max(1))
        .bind(&msg.to)
        .bind(&msg.subject)
        .bind(keys.seal(&msg.html))
        .bind(keys.seal(&msg.text))
        .bind(&msg.from)
        .bind(&msg.reply_to)
        .bind(&msg.dedupe_key)
        .execute(pool)
        .await?;
    Ok(())
}

/// Queues all of the messages in one statement, or none of them if it fails.
/// Messages whose `dedupe_key` is already queued are left as they are. Pass a
/// transaction to queue them together with the change they announce.
pub async fn enqueue_all<'e, E>(executor: E, messages: &[Message]) -> sqlx::Result<()>
where
    E: sqlx::Executor<'e, Database = sqlx::MySql>,
{
    if messages.is_empty() {
        return Ok(());
    }
    let keys = Keys::load();
    let filled = |value: &str| (!value.is_empty()).then(|| value.to_owned());
    let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new("INSERT INTO email_jobs(priority,to_email,subject,html,text_body,from_email,reply_to,dedupe_key) ");
    query.push_values(messages, |mut row, msg| {
        row.push_bind(msg.priority.max(1))
            .push_bind(&msg.to)
            .push_bind(&msg.subject)
            .push_bind(keys.seal(&msg.html))
            .push_bind(filled(&keys.seal(&msg.text)))
            .push_bind(filled(&msg.from))
            .push_bind(filled(&msg.reply_to))
            .push_bind(filled(&msg.dedupe_key));
    });
    // Not id=id: MySQL refuses that when one insert mixes new and queued rows.
    query.push(" ON DUPLICATE KEY UPDATE dedupe_key=email_jobs.dedupe_key");
    query.build().execute(executor).await?;
    Ok(())
}

async fn release(pool: &MySqlPool, token: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE email_jobs SET status='pending',job_id=NULL,scheduled_at=NOW() WHERE status='processing' AND job_id=?").bind(token).execute(pool).await?;
    Ok(())
}
async fn recover(pool: &MySqlPool) -> sqlx::Result<()> {
    sqlx::query("UPDATE email_jobs SET status=IF(attempts+1>=max_attempts,'failed','pending'),attempts=attempts+1,job_id=NULL,last_error=COALESCE(last_error,'worker claim expired during delivery') WHERE status='processing' AND updated_at<DATE_SUB(NOW(),INTERVAL 300 SECOND)").execute(pool).await?;
    Ok(())
}
async fn claim(pool: &MySqlPool, token: &str) -> sqlx::Result<bool> {
    Ok(sqlx::query("UPDATE email_jobs SET job_id=?,status='processing' WHERE status='pending' AND job_id IS NULL AND scheduled_at<=NOW() ORDER BY (priority+LEAST(TIMESTAMPDIFF(MINUTE,created_at,NOW()) DIV 60,10)) DESC, scheduled_at ASC LIMIT 1").bind(token).execute(pool).await?.rows_affected()==1)
}

/// Jobs created before 1 January 2027 keep the key without the content part, so
/// a worker from before this change and its replacement agree on it. Drop this
/// check once those jobs are gone.
const CONTENT_KEYS_FROM: i64 = 1_798_761_600;

/// The same for every attempt of a job, so a retry after a timeout or a lost
/// worker cannot send twice. The stored content keeps two databases that share
/// one Resend account apart, even when a job has the same id and second in both.
fn idempotency_key(id: u64, created: i64, to: &str, subject: &str, html: &str) -> String {
    if created < CONTENT_KEYS_FROM {
        return format!("email-job/{id}/{created}");
    }
    let mut content = Sha256::new();
    for part in [to, subject, html] {
        content.update((part.len() as u64).to_be_bytes());
        content.update(part);
    }
    let content = hex::encode(&content.finalize()[..16]);
    format!("email-job/{id}/{created}/{content}")
}

async fn process(
    pool: &MySqlPool,
    mailer: &Mailer,
    stop: &mut watch::Receiver<bool>,
) -> sqlx::Result<bool> {
    let token = uuid::Uuid::new_v4().to_string();
    if !claim(pool, &token).await? {
        return Ok(false);
    }
    let row=sqlx::query_as::<_,(u64,String,String,String,Option<String>,Option<String>,Option<String>,u8,u8,i64)>("SELECT id,to_email,subject,html,text_body,from_email,reply_to,attempts,max_attempts,CAST(UNIX_TIMESTAMP(created_at) AS SIGNED) FROM email_jobs WHERE job_id=? AND status='processing'").bind(&token).fetch_one(pool).await;
    let (id, to, subject, html, text, from, reply_to, attempts, max, created) = match row {
        Ok(row) => row,
        Err(e) => {
            release(pool, &token).await?;
            return Err(e);
        }
    };
    let idempotency_key = idempotency_key(id, created, &to, &subject, &html);
    let keys = Keys::load();
    let mut attempt = attempts.saturating_add(1);
    let result = match (keys.open(&html), keys.open(&text.unwrap_or_default())) {
        (Some(html), Some(text)) => {
            let msg = Message {
                to,
                subject,
                html,
                text,
                from: from.unwrap_or_default(),
                reply_to: reply_to.unwrap_or_default(),
                ..Default::default()
            };
            tokio::select! {
                biased;
                _=stop.changed()=>{release(pool,&token).await?;return Ok(false)},
                sent=timeout(Duration::from_secs(120),mailer.deliver(&msg,&idempotency_key))=>sent.unwrap_or_else(|_|Err(SendError::new("email delivery timed out"))),
            }
        }
        _ => {
            attempt = max;
            Err(SendError {
                message: "body undecryptable (EMAIL_ENCRYPTION_KEY missing or changed)".into(),
                retry: Some(0),
            })
        }
    };
    let saved=match result{
        Ok(provider_id)=>sqlx::query("UPDATE email_jobs SET status='sent',sent_at=NOW(),provider_message_id=LEFT(?,100),attempts=?,job_id=NULL WHERE id=? AND status='processing' AND job_id=?")
            .bind(provider_id).bind(attempt).bind(id).bind(&token).execute(pool).await?,
        Err(error)=>{
            let delay=error.retry.unwrap_or(match attempt{1=>30,2=>120,_=>300});
            sqlx::query("UPDATE email_jobs SET status=?,attempts=?,last_error=?,job_id=NULL,scheduled_at=DATE_ADD(NOW(),INTERVAL ? SECOND) WHERE id=? AND status='processing' AND job_id=?")
                .bind(if attempt>=max{"failed"}else{"pending"}).bind(attempt).bind(error.message).bind(delay).bind(id).bind(&token).execute(pool).await?
        }
    };
    if saved.rows_affected() != 1 {
        eprintln!("email job {id}: claim lost")
    }
    Ok(true)
}

pub async fn run(
    pool: MySqlPool,
    mailer: Arc<Mailer>,
    mut stop: watch::Receiver<bool>,
) -> Result<(), String> {
    let mut workers = JoinSet::new();
    let mut check = interval(Duration::from_secs(3));
    let mut recovery = interval(Duration::from_secs(60));
    let mut cleanup = interval(Duration::from_secs(3600));
    recovery.reset();
    cleanup.reset();
    loop {
        tokio::select! {
            biased;
            _=stop.changed()=>break,
            Some(result)=workers.join_next(),if !workers.is_empty()=>{
                if !matches!(result,Ok(Ok(()))){eprintln!("email queue worker failed")}
            }
            _=recovery.tick()=>if let Err(e)=recover(&pool).await{eprintln!("email claim recovery: {e}")},
            _=cleanup.tick()=>if let Err(e)=sqlx::query("DELETE FROM email_jobs WHERE status IN ('sent','failed') AND created_at<DATE_SUB(UTC_TIMESTAMP(),INTERVAL 7 DAY)").execute(&pool).await{eprintln!("email cleanup: {e}")},
            _=check.tick()=>{
                let count=sqlx::query_scalar::<_,i64>("SELECT COUNT(*) FROM email_jobs WHERE status='pending' AND job_id IS NULL AND scheduled_at<=NOW()").fetch_one(&pool).await;
                let Ok(count)=count else{eprintln!("email queue count failed");continue};
                for _ in workers.len()..count.min(50) as usize{
                    let (db,sender,mut rx)=(pool.clone(),mailer.clone(),stop.clone());
                    workers.spawn(async move{
                        loop{
                            if *rx.borrow(){break}
                            if !process(&db,&sender,&mut rx).await?{break}
                        }
                        Ok::<_,sqlx::Error>(())
                    });
                }
            }
        }
    }
    while workers.join_next().await.is_some() {}
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idempotency_keys_differ_between_databases_and_not_between_attempts() {
        let key = |to, subject, html| idempotency_key(7, CONTENT_KEYS_FROM, to, subject, html);
        let first = key("a@example.invalid", "Hello", "body");
        assert_eq!(first, key("a@example.invalid", "Hello", "body"));
        assert_ne!(first, key("b@example.invalid", "Hello", "body"));
        assert_ne!(first, key("a@example.invalid", "Hello", "other"));
        assert_ne!(first, key("a@example.invalid", "Hellob", "ody"));
        assert_eq!(
            idempotency_key(
                7,
                CONTENT_KEYS_FROM - 1,
                "a@example.invalid",
                "Hello",
                "body"
            ),
            format!("email-job/7/{}", CONTENT_KEYS_FROM - 1)
        );
    }
    #[tokio::test]
    #[ignore = "requires isolated MySQL"]
    async fn claims_are_exclusive_and_recovery_fences_stale_workers() -> sqlx::Result<()> {
        let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/mailqueue").await?;
        sqlx::query("CREATE TABLE email_jobs(id BIGINT UNSIGNED PRIMARY KEY AUTO_INCREMENT, priority TINYINT, to_email TEXT,subject TEXT,html TEXT,text_body TEXT,from_email TEXT,reply_to TEXT,dedupe_key VARCHAR(191) UNIQUE,attempts TINYINT UNSIGNED DEFAULT 0,max_attempts TINYINT UNSIGNED DEFAULT 3,status VARCHAR(16) DEFAULT 'pending',job_id VARCHAR(36),last_error TEXT,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,scheduled_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,sent_at TIMESTAMP NULL,provider_message_id VARCHAR(100))").execute(&pool).await?;
        let msg = Message {
            to: "fixture@example.invalid".into(),
            html: "body".into(),
            dedupe_key: "key".into(),
            ..Default::default()
        };
        enqueue(&pool, &msg).await?;
        enqueue(&pool, &msg).await?;
        let (a, b) = tokio::try_join!(claim(&pool, "a"), claim(&pool, "b"))?;
        assert_ne!(a, b);
        sqlx::query("UPDATE email_jobs SET updated_at=NOW()-INTERVAL 6 MINUTE")
            .execute(&pool)
            .await?;
        recover(&pool).await?;
        assert!(claim(&pool, "next").await?);
        release(&pool, if a { "a" } else { "b" }).await?;
        assert!(!claim(&pool, "other").await?);
        release(&pool, "next").await?;
        let (_tx, mut stop) = watch::channel(false);
        let disabled = Mailer::new(String::new());
        assert!(process(&pool, &disabled, &mut stop).await?);
        let state = sqlx::query_as::<_, (String, u8)>("SELECT status,attempts FROM email_jobs")
            .fetch_one(&pool)
            .await?;
        assert_eq!(state, ("pending".into(), 2));
        sqlx::query("UPDATE email_jobs SET scheduled_at=NOW(),text_body='enc:v1:invalid-key'")
            .execute(&pool)
            .await?;
        assert!(process(&pool, &disabled, &mut stop).await?);
        let state = sqlx::query_as::<_, (String, u8)>("SELECT status,attempts FROM email_jobs")
            .fetch_one(&pool)
            .await?;
        assert_eq!(state, ("failed".into(), 3));
        Ok(())
    }
}
