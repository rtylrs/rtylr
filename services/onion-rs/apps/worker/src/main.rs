use chrono::{Local, Utc};
use croner::Cron;
use onion_hr_leave::{application::LeaveService, infrastructure::SqlxLeaveRepository};
use onion_hr_overtime::{application::OvertimeService, infrastructure::SqlxOvertimeRepository};
use onion_notifications::{
    application::clean_unsubscribe_links, infrastructure::SqlxUnsubscribeLinks,
};
use onion_platform::{
    config::{self, env_trimmed},
    database::Database,
    email::Mailer,
};
use onion_websitelead::{application::sync_audience, infrastructure::SqlxLeadRepository};
use std::time::Duration;
use tokio::time::{sleep, timeout};

#[derive(Clone, Copy)]
enum Job {
    Overdue,
    Recurring,
    Automations,
    InstantMail,
    DailySummary,
    NotificationPush,
    PosSettlement,
    PagerSweep,
    Newsletter,
    CleanUnsubscribeLinks,
    LeaveAccrual,
    OvertimeDetection,
}

impl Job {
    const ALL: [Self; 12] = [
        Self::Overdue,
        Self::Recurring,
        Self::Automations,
        Self::InstantMail,
        Self::DailySummary,
        Self::NotificationPush,
        Self::PosSettlement,
        Self::PagerSweep,
        Self::Newsletter,
        Self::CleanUnsubscribeLinks,
        Self::LeaveAccrual,
        Self::OvertimeDetection,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Automations => "automations.process_due_runs",
            Self::Recurring => "recurring_invoices.generate_due",
            Self::Overdue => "finance.invoice_overdue_notices",
            Self::InstantMail => "notifications.send_due_emails",
            Self::DailySummary => "notifications.send_daily_summaries",
            Self::NotificationPush => "notifications.send_due_pushes",
            Self::PosSettlement => "pos.deliver_settlements",
            Self::PagerSweep => "pager.sweep",
            Self::Newsletter => "websitelead.sync_newsletter_audience",
            Self::CleanUnsubscribeLinks => "notifications.clean_unsubscribe_links",
            Self::LeaveAccrual => "hr_leave.monthly_accrual",
            Self::OvertimeDetection => "hr_overtime.daily_detection",
        }
    }

    fn schedule(self) -> Result<Cron, String> {
        let (key, default) = match self {
            Self::Automations => ("AUTOMATIONS_PROCESS_DUE_RUNS_SCHEDULE", "* * * * *"),
            Self::Recurring => ("RECURRING_INVOICES_GENERATE_DUE_SCHEDULE", "0 * * * *"),
            Self::Overdue => ("FINANCE_OVERDUE_NOTICE_SCHEDULE", "7 6 * * *"),
            Self::InstantMail => ("NOTIFICATIONS_EMAIL_SCHEDULE", "* * * * *"),
            Self::DailySummary => ("NOTIFICATIONS_DIGEST_SCHEDULE", "*/5 * * * *"),
            Self::NotificationPush => ("NOTIFICATIONS_PUSH_SCHEDULE", "* * * * *"),
            Self::PosSettlement => ("POS_SETTLEMENT_SCHEDULE", "* * * * *"),
            Self::PagerSweep => ("PAGER_SWEEP_SCHEDULE", "*/15 * * * *"),
            Self::Newsletter => ("NEWSLETTER_AUDIENCE_SYNC_SCHEDULE", "*/5 * * * *"),
            Self::LeaveAccrual => ("HR_LEAVE_MONTHLY_ACCRUAL_SCHEDULE", "0 0 1 * *"),
            Self::OvertimeDetection => ("HR_OVERTIME_DAILY_DETECTION_SCHEDULE", "0 0 * * *"),
            Self::CleanUnsubscribeLinks => {
                ("NOTIFICATIONS_UNSUBSCRIBE_CLEANUP_SCHEDULE", "17 3 * * *")
            }
        };
        let raw = env_trimmed(key);
        let expression = if raw.is_empty() {
            default
        } else {
            raw.as_str()
        };
        expression
            .parse::<Cron>()
            .map_err(|e| format!("{key}: {e}"))
    }
}

fn enabled(key: &str, default: bool) -> bool {
    match env_trimmed(key).as_str() {
        "1" | "t" | "T" | "true" | "True" | "TRUE" => true,
        "0" | "f" | "F" | "false" | "False" | "FALSE" => false,
        _ => default,
    }
}

struct Worker {
    invoices: onion_finance_invoices::application::Invoices,
    database: Database,
    mailer: Mailer,
    delivery: std::sync::Arc<Mailer>,
    audience: String,
    timeout: Duration,
}

impl Worker {
    async fn run(&self, job: Job) -> Result<(), String> {
        let name = job.name();
        let pool = self.database.pool();
        let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
        // Named locks belong to a MySQL session. Never pool a cancelled lock holder.
        conn.close_on_drop();
        let lock = format!("onion.job.{name}");
        let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, 0)")
            .bind(&lock)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| e.to_string())?;
        if acquired != Some(1) {
            return Err(format!("job lock not acquired: {name}"));
        }
        let result = timeout(self.timeout, async {
            match job {
                Job::InstantMail => {
                    onion_notifications::application::email::instant(
                        &onion_notifications::infrastructure::SqlxInbox(pool.clone()),
                        Utc::now(),
                    )
                    .await
                }
                Job::DailySummary => {
                    onion_notifications::application::email::summaries(
                        &onion_notifications::infrastructure::SqlxInbox(pool.clone()),
                        Utc::now(),
                    )
                    .await
                }
                Job::NotificationPush => {
                    onion_notifications::application::push::send_due(
                        &onion_notifications::infrastructure::SqlxInbox(pool.clone()),
                        Utc::now(),
                    )
                    .await
                }
                Job::PosSettlement => onion_pos_orders::infrastructure::delivery::retry(pool).await,
                Job::Overdue => self
                    .invoices
                    .overdue(Utc::now().date_naive())
                    .await
                    .map_err(|e| e.to_string()),
                Job::Recurring => onion_finance_recurring::application::generate(
                    pool,
                    &self.invoices.backplane,
                    Utc::now().date_naive(),
                )
                .await
                .map_err(|e| e.to_string()),
                Job::Automations => onion_automations::infrastructure::runs::process(pool)
                    .await
                    .map_err(|e| e.to_string()),
                Job::PagerSweep => {
                    onion_pager::application::sweep(
                        &onion_pager::infrastructure::SqlxVenues(pool.clone()),
                        Utc::now().naive_utc(),
                    )
                    .await
                }
                Job::Newsletter => {
                    sync_audience(
                        &SqlxLeadRepository::new(pool.clone()),
                        &self.mailer,
                        &self.audience,
                    )
                    .await
                }
                Job::CleanUnsubscribeLinks => {
                    clean_unsubscribe_links(&SqlxUnsubscribeLinks(pool.clone()), Utc::now()).await
                }
                Job::LeaveAccrual => {
                    LeaveService::run_monthly_accrual(&SqlxLeaveRepository::new(pool.clone()))
                        .await
                        .map_err(|err| err.to_string())
                }
                Job::OvertimeDetection => {
                    OvertimeService::run_daily_detection(&SqlxOvertimeRepository::new(pool.clone()))
                        .await
                        .map_err(|err| format!("{err:?}"))
                }
            }
        })
        .await;
        let released: Option<i64> = sqlx::query_scalar("SELECT RELEASE_LOCK(?)")
            .bind(&lock)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| e.to_string())?;
        if released != Some(1) {
            return Err(format!("lost job lock: {name}"));
        }
        result.map_err(|_| format!("{name} timed out"))?
    }

    async fn schedule(self: &std::sync::Arc<Self>) -> Result<(), String> {
        let scheduled = !enabled("SCHEDULER_DISABLED", false) && enabled("SCHEDULER_ENABLED", true);
        let mut tasks = tokio::task::JoinSet::new();
        let (stop, receiver) = tokio::sync::watch::channel(false);
        tasks.spawn(onion_platform::email::queue::run(
            self.database.pool().clone(),
            self.delivery.clone(),
            receiver.clone(),
        ));
        for job in Job::ALL.into_iter().filter(|_| scheduled) {
            let cron = job.schedule()?;
            let worker = self.clone();
            let watch = receiver.clone();
            tasks.spawn(async move { worker.schedule_job(job, cron, watch).await });
        }
        let result = tokio::select! {
            result=shutdown()=>result,
            result=tasks.join_next()=>result.ok_or("worker has no jobs")?.map_err(|e|e.to_string())?,
        };
        stop.send_replace(true);
        timeout(Duration::from_secs(10), async {
            while let Some(task) = tasks.join_next().await {
                task.map_err(|e| e.to_string())??;
            }
            result
        })
        .await
        .map_err(|_| "worker shutdown timed out".to_string())?
    }

    async fn schedule_job(
        &self,
        job: Job,
        cron: Cron,
        mut stop: tokio::sync::watch::Receiver<bool>,
    ) -> Result<(), String> {
        loop {
            let now = Local::now();
            let next = cron
                .find_next_occurrence(&now, false)
                .map_err(|e| e.to_string())?;
            tokio::select! {
                biased;
                _=stop.changed()=>return Ok(()),
                _=sleep((next-now).to_std().map_err(|e|e.to_string())?)=>{}
            }
            if let Err(error) = self.run(job).await {
                eprintln!("{}: {error}", job.name());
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
    let selected = if job.is_empty() {
        None
    } else {
        Some(
            Job::ALL
                .into_iter()
                .find(|item| item.name() == job)
                .ok_or_else(|| format!("unknown job: {job}"))?,
        )
    };
    let key = env_trimmed("RESEND_AUDIENCE_KEY");
    let duration = env_trimmed("JOB_TIMEOUT");
    let database = Database::connect(&cfg).await?;
    let backplane = std::sync::Arc::new(onion_platform::backplane::Backplane::from_env()?);
    let pool = database.pool().clone();
    let identity = std::sync::Arc::new(onion_identity::application::IdentityService::new(
        onion_identity::infrastructure::IdentityRepository::new(pool.clone()),
        cfg.jwt_secret.clone(),
        cfg.jwt_duration,
    ));
    let inbox = onion_notifications::application::Inbox::new(
        std::sync::Arc::new(onion_notifications::infrastructure::SqlxInbox(pool.clone())),
        identity.clone(),
        backplane.clone(),
    );
    let worker = std::sync::Arc::new(Worker {
        invoices: onion_finance_invoices::application::Invoices {
            store: onion_finance_invoices::infrastructure::Store(pool),
            inbox,
            tenant: identity.clone(),
            identity,
            backplane,
        },
        database,
        delivery: std::sync::Arc::new(Mailer::new(cfg.resend_key.clone())),
        mailer: Mailer::new(if key.is_empty() { cfg.resend_key } else { key }),
        audience: env_trimmed("RESEND_AUDIENCE_ID"),
        timeout: config::parse_duration(&duration)
            .ok()
            .or_else(|| duration.parse().ok().map(Duration::from_secs))
            .filter(|d| !d.is_zero())
            .unwrap_or(Duration::from_secs(1800)),
    });
    let result = match selected {
        Some(job) => worker.run(job).await,
        None => worker.schedule().await,
    };
    worker.database.pool().close().await;
    result
}
