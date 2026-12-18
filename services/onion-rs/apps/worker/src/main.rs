use chrono::Local;
use croner::Cron;
use onion_platform::{
    config::{self, env_trimmed},
    database::Database,
    email::Mailer,
};
use onion_websitelead::{application::sync_audience, infrastructure::SqlxLeadRepository};
use std::time::Duration;
use tokio::time::{sleep, timeout};

const NEWSLETTER: &str = "websitelead.sync_newsletter_audience";

fn enabled(key: &str, default: bool) -> bool {
    match env_trimmed(key).as_str() {
        "1" | "t" | "T" | "true" | "True" | "TRUE" => true,
        "0" | "f" | "F" | "false" | "False" | "FALSE" => false,
        _ => default,
    }
}

struct Worker {
    database: Database,
    mailer: Mailer,
    audience: String,
    timeout: Duration,
}

impl Worker {
    async fn newsletter(&self) -> Result<(), String> {
        let pool = self.database.pool();
        let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
        // Named locks belong to a MySQL session. Never pool a cancelled lock holder.
        conn.close_on_drop();
        let lock = format!("onion.job.{NEWSLETTER}");
        let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, 0)")
            .bind(&lock)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| e.to_string())?;
        if acquired != Some(1) {
            return Err(format!("job lock not acquired: {NEWSLETTER}"));
        }
        let repo = SqlxLeadRepository::new(pool.clone());
        let result = timeout(
            self.timeout,
            sync_audience(&repo, &self.mailer, &self.audience),
        )
        .await;
        let released: Option<i64> = sqlx::query_scalar("SELECT RELEASE_LOCK(?)")
            .bind(&lock)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| e.to_string())?;
        if released != Some(1) {
            return Err(format!("lost job lock: {NEWSLETTER}"));
        }
        result.map_err(|_| format!("{NEWSLETTER} timed out"))?
    }

    async fn schedule(&self) -> Result<(), String> {
        if enabled("SCHEDULER_DISABLED", false) || !enabled("SCHEDULER_ENABLED", true) {
            return shutdown().await;
        }
        let schedule = env_trimmed("NEWSLETTER_AUDIENCE_SYNC_SCHEDULE");
        let cron = if schedule.is_empty() {
            "*/5 * * * *"
        } else {
            &schedule
        }
        .parse::<Cron>()
        .map_err(|e| e.to_string())?;
        let stop = shutdown();
        tokio::pin!(stop);
        loop {
            let now = Local::now();
            let next = cron
                .find_next_occurrence(&now, false)
                .map_err(|e| e.to_string())?;
            tokio::select! {
                biased;
                result=&mut stop=>return result,
                _=sleep((next-now).to_std().map_err(|e|e.to_string())?)=>{}
            }
            let job = self.newsletter();
            tokio::pin!(job);
            tokio::select! {
                result=&mut stop=>{
                    result?;
                    return timeout(Duration::from_secs(10),job).await.map_err(|_|"worker shutdown timed out".to_string())?;
                }
                result=&mut job=>if let Err(error)=result {eprintln!("{NEWSLETTER}: {error}");}
            }
        }
    }
}

async fn shutdown() -> Result<(), String> {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = signal(SignalKind::terminate()).map_err(|e| e.to_string())?;
    tokio::select! {
        _=term.recv()=>Ok(()),
        result=tokio::signal::ctrl_c()=>result.map_err(|e|e.to_string()),
    }
}

#[tokio::main]
async fn main() -> Result<(), String> {
    config::load_dotenv();
    let cfg = config::load_and_validate()?;
    let job = env_trimmed("RUN_JOB");
    if !job.is_empty() && job != NEWSLETTER {
        return Err(format!("unknown job: {job}"));
    }
    let key = env_trimmed("RESEND_AUDIENCE_KEY");
    let duration = env_trimmed("JOB_TIMEOUT");
    let worker = Worker {
        database: Database::connect(&cfg).await?,
        mailer: Mailer::new(if key.is_empty() { cfg.resend_key } else { key }),
        audience: env_trimmed("RESEND_AUDIENCE_ID"),
        timeout: config::parse_duration(&duration)
            .ok()
            .or_else(|| duration.parse().ok().map(Duration::from_secs))
            .filter(|d| !d.is_zero())
            .unwrap_or(Duration::from_secs(1800)),
    };
    let result = if job.is_empty() {
        worker.schedule().await
    } else {
        worker.newsletter().await
    };
    worker.database.pool().close().await;
    result
}
