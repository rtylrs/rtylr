use chrono::{Local, Utc};
use croner::Cron;
use onion_caret::{
    buddy_enabled, run_buddy_schedule, BuddyEvents, BUDDY_DEFAULT_SCHEDULE, BUDDY_SCHEDULE_ENV,
    BUDDY_SCHEDULE_JOB_NAME,
};
use onion_follow_ups::backfill::{self, Backfill};
use onion_hr_leave::{application::LeaveService, infrastructure::SqlxLeaveRepository};
use onion_hr_overtime::{application::OvertimeService, infrastructure::SqlxOvertimeRepository};
use onion_hr_payroll::{application::PayrollService, infrastructure::SqlxPayrollRepository};
use onion_notifications::{
    application::clean_unsubscribe_links, infrastructure::SqlxUnsubscribeLinks,
};
use onion_organization_subscriptions::{
    application::SubscriptionService, infrastructure::SqlxSubscriptionRepository,
};
use onion_platform::eventbus::{Dispatcher, EventSubscriber, FactSource, OutboxSource};
use onion_platform::{
    backplane::Backplane,
    config::{self, env_trimmed},
    database::Database,
    email::Mailer,
};
use onion_websitelead::{application::sync_audience, infrastructure::SqlxLeadRepository};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{sleep, timeout};

mod probe;

#[derive(Clone, Copy)]
enum Job {
    Overdue,
    Recurring,
    Automations,
    EventDispatch,
    InstantMail,
    DailySummary,
    NotificationPush,
    PagerSweep,
    Newsletter,
    LeadAlerts,
    LeadsToCrm,
    CleanUnsubscribeLinks,
    LeaveAccrual,
    OvertimeDetection,
    ShiftOutcomes,
    CaretBuddy,
    WebhookDeliver,
    WebhookNotifyDead,
    SessionHistoryRepair,
    HistoryFlags,
    JournalReplay,
    SubscriptionsExpireTrials,
    SubscriptionsReconcile,
    CurrencyRefresh,
    UnsubmittedTimesheetReminder,
    TeamTerminatedAccessReconciliation,
    VoxhireProcessCvs,
    PayrollPeriodNotifications,
    FollowUpBackfill,
}

impl Job {
    const ALL: [Self; 29] = [
        Self::Overdue,
        Self::Recurring,
        Self::Automations,
        Self::EventDispatch,
        Self::InstantMail,
        Self::DailySummary,
        Self::NotificationPush,
        Self::PagerSweep,
        Self::Newsletter,
        Self::LeadAlerts,
        Self::LeadsToCrm,
        Self::CleanUnsubscribeLinks,
        Self::LeaveAccrual,
        Self::OvertimeDetection,
        Self::ShiftOutcomes,
        Self::CaretBuddy,
        Self::WebhookDeliver,
        Self::WebhookNotifyDead,
        Self::SessionHistoryRepair,
        Self::HistoryFlags,
        Self::JournalReplay,
        Self::SubscriptionsExpireTrials,
        Self::SubscriptionsReconcile,
        Self::CurrencyRefresh,
        Self::UnsubmittedTimesheetReminder,
        Self::TeamTerminatedAccessReconciliation,
        Self::VoxhireProcessCvs,
        Self::PayrollPeriodNotifications,
        Self::FollowUpBackfill,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Automations => "automations.process_due_runs",
            Self::Recurring => "recurring_invoices.generate_due",
            Self::Overdue => "finance.invoice_overdue_notices",
            Self::InstantMail => "notifications.send_due_emails",
            Self::DailySummary => "notifications.send_daily_summaries",
            Self::NotificationPush => "notifications.send_due_pushes",
            Self::PagerSweep => "pager.sweep",
            Self::Newsletter => "websitelead.sync_newsletter_audience",
            Self::LeadAlerts => onion_websitelead::alerts::JOB_NAME,
            Self::LeadsToCrm => onion_websitelead::crm::JOB_NAME,
            Self::CleanUnsubscribeLinks => "notifications.clean_unsubscribe_links",
            Self::LeaveAccrual => "hr_leave.monthly_accrual",
            Self::OvertimeDetection => "hr_overtime.daily_detection",
            Self::ShiftOutcomes => onion_hr_shifts::outcomes::JOB_NAME,
            Self::EventDispatch => onion_platform::eventbus::JOB_NAME,
            Self::CaretBuddy => BUDDY_SCHEDULE_JOB_NAME,
            Self::WebhookDeliver => onion_webhooks::DELIVER_JOB_NAME,
            Self::WebhookNotifyDead => onion_webhooks::NOTIFY_DEAD_JOB_NAME,
            Self::SessionHistoryRepair => "pos.sessions.repair_history",
            Self::HistoryFlags => onion_pos_audit::application::flags::JOB_NAME,
            Self::JournalReplay => "finance.journal.replay_held_register_facts",
            Self::SubscriptionsExpireTrials => "subscriptions.expire_trials",
            Self::SubscriptionsReconcile => "subscriptions.reconcile",
            Self::CurrencyRefresh => "currency.exchange_rate_refresh",
            Self::UnsubmittedTimesheetReminder => "hr_time.unsubmitted_timesheet_reminder",
            Self::TeamTerminatedAccessReconciliation => "team.terminated_access_reconciliation",
            Self::VoxhireProcessCvs => "voxhire.process_cvs",
            Self::PayrollPeriodNotifications => "hr_payroll.period_open_notifications",
            Self::FollowUpBackfill => backfill::JOB_NAME,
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
            Self::PagerSweep => ("PAGER_SWEEP_SCHEDULE", "*/15 * * * *"),
            Self::Newsletter => ("NEWSLETTER_AUDIENCE_SYNC_SCHEDULE", "*/5 * * * *"),
            Self::LeadAlerts => ("WEBSITE_LEAD_ALERT_SCHEDULE", "* * * * *"),
            Self::LeadsToCrm => ("WEBSITE_LEAD_CRM_SCHEDULE", "* * * * *"),
            Self::LeaveAccrual => ("HR_LEAVE_MONTHLY_ACCRUAL_SCHEDULE", "0 0 1 * *"),
            Self::OvertimeDetection => ("HR_OVERTIME_DAILY_DETECTION_SCHEDULE", "0 0 * * *"),
            Self::ShiftOutcomes => ("HR_SHIFT_OUTCOMES_SCHEDULE", "*/15 * * * *"),
            Self::CleanUnsubscribeLinks => {
                ("NOTIFICATIONS_UNSUBSCRIBE_CLEANUP_SCHEDULE", "17 3 * * *")
            }
            Self::EventDispatch => (
                onion_platform::eventbus::SCHEDULE_ENV,
                onion_platform::eventbus::DEFAULT_SCHEDULE,
            ),
            Self::CaretBuddy => (BUDDY_SCHEDULE_ENV, BUDDY_DEFAULT_SCHEDULE),
            Self::WebhookDeliver => (
                onion_webhooks::DELIVER_SCHEDULE_ENV,
                onion_webhooks::DELIVER_DEFAULT_SCHEDULE,
            ),
            Self::WebhookNotifyDead => (
                onion_webhooks::NOTIFY_DEAD_SCHEDULE_ENV,
                onion_webhooks::NOTIFY_DEAD_DEFAULT_SCHEDULE,
            ),
            Self::SessionHistoryRepair => ("POS_SESSION_HISTORY_REPAIR_SCHEDULE", "* * * * *"),
            Self::HistoryFlags => ("POS_HISTORY_FLAGS_SCHEDULE", "* * * * *"),
            Self::JournalReplay => ("JOURNAL_REPLAY_HELD_SCHEDULE", "*/10 * * * *"),
            Self::SubscriptionsExpireTrials => {
                ("SUBSCRIPTIONS_EXPIRE_TRIALS_SCHEDULE", "0 2 * * *")
            }
            Self::SubscriptionsReconcile => ("SUBSCRIPTIONS_RECONCILE_SCHEDULE", "0 */15 * * * *"),
            Self::CurrencyRefresh => ("CURRENCY_EXCHANGE_RATE_REFRESH_SCHEDULE", "30 1 * * *"),
            Self::UnsubmittedTimesheetReminder => (
                "HR_TIME_UNSUBMITTED_TIMESHEET_REMINDER_SCHEDULE",
                "0 9 * * MON",
            ),
            Self::TeamTerminatedAccessReconciliation => (
                "TEAM_TERMINATED_ACCESS_RECONCILIATION_SCHEDULE",
                "0 3 * * *",
            ),
            Self::VoxhireProcessCvs => ("VOXHIRE_PROCESS_CVS_SCHEDULE", "*/10 * * * *"),
            Self::PayrollPeriodNotifications => {
                ("HR_PAYROLL_PERIOD_OPEN_NOTIFICATIONS_SCHEDULE", "0 9 * * *")
            }
            Self::FollowUpBackfill => (backfill::SCHEDULE_ENV, backfill::DEFAULT_SCHEDULE),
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

    fn enabled(self, worker: &Worker) -> bool {
        match self {
            Self::CaretBuddy => buddy_enabled(),
            Self::FollowUpBackfill => worker.backfill.is_on(),
            _ => true,
        }
    }
}

fn enabled(key: &str, default: bool) -> bool {
    match env_trimmed(key).as_str() {
        "1" | "t" | "T" | "true" | "True" | "TRUE" => true,
        "0" | "f" | "F" | "false" | "False" | "FALSE" => false,
        _ => default,
    }
}

fn log(line: String) {
    eprintln!("{line}");
}

struct Worker {
    invoices: onion_finance_invoices::application::Invoices,
    identity: Arc<onion_identity::application::IdentityService>,
    database: Database,
    backplane: Arc<Backplane>,
    mailer: Mailer,
    delivery: std::sync::Arc<Mailer>,
    audience: String,
    timeout: Duration,
    journal_replay: tokio::sync::Mutex<Option<chrono::DateTime<Utc>>>,
    /// Apart from `journal_replay`: a stock use may wait long for an account
    /// code, and must not make the other facts be read again every time.
    stock_use_replay: tokio::sync::Mutex<Option<chrono::DateTime<Utc>>>,
    backfill: Backfill,
}

impl Worker {
    async fn dispatch_events(&self) -> Result<(), String> {
        let pool = self.database.pool().clone();
        let subscribers: Vec<Arc<dyn EventSubscriber>> = vec![
            Arc::new(BuddyEvents::new(pool.clone())),
            Arc::new(onion_automations::infrastructure::AutomationsSubscriber::new(pool.clone())),
            Arc::new(onion_webhooks::WebhooksSubscriber::new(pool.clone())),
            Arc::new(
                onion_crm_customers::capture::CustomerCaptureSubscriber::new(
                    pool.clone(),
                    self.backplane.clone(),
                ),
            ),
            Arc::new(
                onion_crm_sales::infrastructure::LinkedCustomerSubscriber::new(
                    pool.clone(),
                    self.backplane.clone(),
                ),
            ),
            Arc::new(
                onion_pos_gift_cards::infrastructure::GiftCardLinkSubscriber::new(pool.clone()),
            ),
            Arc::new(onion_erp_inventory::events::InventorySubscriber::new(
                pool.clone(),
                self.backplane.clone(),
            )),
            Arc::new(
                onion_finance_invoices::infrastructure::pos_charge::PosChargeSubscriber::new(
                    pool.clone(),
                    self.backplane.clone(),
                ),
            ),
            Arc::new(
                onion_finance_accounts::infrastructure::register::RegisterEntrySubscriber::new(
                    pool.clone(),
                    self.backplane.clone(),
                ),
            ),
            Arc::new(
                onion_finance_accounts::infrastructure::customer_money::CustomerMoneySubscriber::new(
                    pool.clone(),
                    self.backplane.clone(),
                ),
            ),
            Arc::new(
                onion_finance_accounts::infrastructure::stock_use::StockUseSubscriber::new(
                    pool.clone(),
                    self.backplane.clone(),
                ),
            ),
            Arc::new(
                onion_finance_expenses::infrastructure::register::ExpensesSubscriber::new(
                    pool.clone(),
                    self.backplane.clone(),
                ),
            ),
            // After ExpensesSubscriber: a review that waits for its entry to be
            // posted still reaches the till and its History.
            Arc::new(
                onion_finance_accounts::infrastructure::expense_review::ExpenseReviewSubscriber::new(
                    pool.clone(),
                    self.backplane.clone(),
                ),
            ),
            Arc::new(onion_activity::infrastructure::ActivitySubscriber::new(
                pool.clone(),
            )),
            // Last: a failure stops the subscribers after it until the next run.
            Arc::new(onion_crm_customers::spend::CustomerSpendSubscriber::new(
                pool.clone(),
                self.backplane.clone(),
            )),
        ];
        let sources: Vec<Arc<dyn FactSource>> = vec![
            Arc::new(OutboxSource::new(
                pool.clone(),
                "booking_outbox",
                "booking:",
            )),
            Arc::new(OutboxSource::new(pool.clone(), "crm_outbox", "crm:")),
            Arc::new(OutboxSource::new(pool.clone(), "erp_outbox", "erp:")),
            Arc::new(OutboxSource::new(
                pool.clone(),
                "finance_outbox",
                "finance:",
            )),
            Arc::new(OutboxSource::new(pool.clone(), "pos_outbox", "pos:")),
            Arc::new(OutboxSource::new(pool.clone(), "store_outbox", "store:")),
            Arc::new(OutboxSource::new(
                pool.clone(),
                "support_outbox",
                "support:",
            )),
            Arc::new(OutboxSource::new(pool.clone(), "team_outbox", "team:")),
            Arc::new(OutboxSource::new(pool.clone(), "flow_outbox", "flow:")),
        ];
        let outcome = Dispatcher::new(pool, subscribers)
            .with_sources(sources)
            .dispatch_batch()
            .await?;
        if outcome.dispatched > 0 {
            eprintln!("eventbus: expanded {} events", outcome.dispatched);
        }
        if !outcome.relay_errors.is_empty() {
            return Err(outcome.relay_errors.join("; "));
        }
        Ok(())
    }

    async fn copy_leads_to_crm(&self) -> Result<(), String> {
        let copied = onion_websitelead::crm::run(self.database.pool()).await?;
        let mut failed = copied.failed;
        if let Some(business) = copied.business {
            self.backplane
                .invalidate(&[format!("cache:crm_sales:{business}:*")])
                .await;
        }
        for lead in copied.announce {
            // The lead is saved either way, and the team email still goes out.
            if let Err(error) = onion_crm_sales::announce::captured(
                &self.invoices.inbox,
                &self.identity,
                lead.business,
                lead.id,
                lead.title,
                lead.source,
            )
            .await
            {
                failed += 1;
                eprintln!("crm lead_id={} saved but not announced: {error}", lead.id);
            }
        }
        if failed > 0 {
            return Err(format!("{failed} form(s) not copied or not announced"));
        }
        Ok(())
    }

    fn history_flags(&self) -> onion_pos_audit::application::flags::FlagCheck {
        use onion_pos_audit::infrastructure::{flags::FlagStore, people::Reviewers};
        use onion_pos_settings::{
            application::PosSettingsService, infrastructure::SqlxSettingsRepository,
        };
        let pool = self.database.pool().clone();
        onion_pos_audit::application::flags::FlagCheck {
            store: FlagStore(pool.clone()),
            settings: PosSettingsService::new(Arc::new(SqlxSettingsRepository::new(pool.clone()))),
            reviewers: Reviewers {
                pool,
                identity: self.identity.clone(),
            },
            inbox: self.invoices.inbox.clone(),
        }
    }

    async fn replay_register_facts(&self) -> Result<(), String> {
        let default_since = chrono::NaiveDate::from_ymd_opt(2026, 12, 15)
            .and_then(|date| date.and_hms_opt(0, 0, 0))
            .expect("valid replay start")
            .and_utc();
        let since = {
            let state = self.journal_replay.lock().await;
            state.clone().unwrap_or(default_since)
        };
        let started = Utc::now();
        let mut outcome =
            onion_finance_accounts::infrastructure::register::replay_held_register_facts(
                self.database.pool(),
                since.naive_utc(),
            )
            .await;
        if outcome.result.posted > 0 || outcome.result.failed > 0 {
            eprintln!(
                "finance: replayed held register facts posted={} failed={}",
                outcome.result.posted, outcome.result.failed
            );
        }
        let customer_money =
            onion_finance_accounts::infrastructure::customer_money::replay_held_customer_money_facts(
                self.database.pool(),
                since.naive_utc(),
            )
            .await;
        if customer_money.result.posted > 0 || customer_money.result.failed > 0 {
            eprintln!(
                "finance: replayed held store credit facts posted={} failed={}",
                customer_money.result.posted, customer_money.result.failed
            );
        }
        outcome
            .result
            .businesses
            .extend(customer_money.result.businesses);
        outcome.errors.extend(customer_money.errors);
        let reviews =
            onion_finance_accounts::infrastructure::expense_review::replay_held_expense_reviews(
                self.database.pool(),
                since.naive_utc(),
            )
            .await;
        if reviews.result.posted > 0 || reviews.result.failed > 0 {
            eprintln!(
                "finance: replayed held expense reviews posted={} failed={}",
                reviews.result.posted, reviews.result.failed
            );
        }
        outcome.result.businesses.extend(reviews.result.businesses);
        outcome.errors.extend(reviews.errors);
        if outcome.errors.is_empty() {
            *self.journal_replay.lock().await = Some(started - chrono::Duration::minutes(15));
        }

        let since = self.stock_use_replay.lock().await.unwrap_or(default_since);
        let started = Utc::now();
        let stock_use =
            onion_finance_accounts::infrastructure::stock_use::replay_held_stock_use_facts(
                self.database.pool(),
                since.naive_utc(),
            )
            .await;
        if stock_use.errors.is_empty() {
            *self.stock_use_replay.lock().await = Some(started - chrono::Duration::minutes(15));
        }
        if stock_use.result.posted > 0 || stock_use.result.failed > 0 {
            eprintln!(
                "finance: replayed held stock use facts posted={} failed={}",
                stock_use.result.posted, stock_use.result.failed
            );
        }
        outcome
            .result
            .businesses
            .extend(stock_use.result.businesses);
        outcome.errors.extend(stock_use.errors);
        if !outcome.result.businesses.is_empty() {
            let mut patterns = Vec::with_capacity(outcome.result.businesses.len() * 2);
            for business in &outcome.result.businesses {
                patterns.push(format!("cache:journal:{business}:*"));
                patterns.push(format!("cache:accounts:{business}:*"));
            }
            self.backplane.invalidate(&patterns).await;
        }
        if !outcome.errors.is_empty() {
            return Err(outcome.errors.join("; "));
        }
        Ok(())
    }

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
                Job::EventDispatch => self.dispatch_events().await,
                Job::CaretBuddy => run_buddy_schedule(pool).await.map(|_| ()),
                Job::WebhookDeliver => onion_webhooks::sender::process_due(pool).await,
                Job::WebhookNotifyDead => onion_webhooks::notifier::notify_failing(pool).await,
                Job::SessionHistoryRepair => {
                    onion_pos_sessions::infrastructure::repair_due_history(&mut conn).await
                }
                Job::HistoryFlags => self.history_flags().run().await,
                Job::JournalReplay => self.replay_register_facts().await,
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
                Job::LeadAlerts => {
                    onion_websitelead::alerts::run(
                        pool,
                        &onion_websitelead::alerts::recipients(&env_trimmed("LEAD_NOTIFY_EMAILS")),
                    )
                    .await
                }
                Job::LeadsToCrm => self.copy_leads_to_crm().await,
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
                Job::ShiftOutcomes => onion_hr_shifts::outcomes::run(pool, Utc::now())
                    .await
                    .map(|_| ())
                    .map_err(|err| err.to_string()),
                Job::SubscriptionsExpireTrials => SubscriptionService::new(Arc::new(
                    SqlxSubscriptionRepository::new(pool.clone()),
                ))
                .expire_trial_subscriptions()
                .await
                .map_err(|err| err.to_string()),
                Job::SubscriptionsReconcile => {
                    let service = SubscriptionService::new(Arc::new(
                        SqlxSubscriptionRepository::new(pool.clone()),
                    ));
                    match service.reconcile_all_subscriptions().await {
                        Ok(()) => {
                            onion_organization_subscriptions::whop::sync_seats(pool, &service).await
                        }
                        Err(err) => Err(err.to_string()),
                    }
                }
                Job::CurrencyRefresh => onion_organization_currency::run(pool)
                    .await
                    .map_err(|err| err.to_string()),
                Job::UnsubmittedTimesheetReminder => {
                    onion_hr_time::run_unsubmitted_timesheet_reminder(pool)
                        .await
                        .map_err(|err| format!("{err:?}"))
                }
                Job::TeamTerminatedAccessReconciliation => {
                    onion_hub_admin::team::run_terminated_access_reconciliation(pool).await
                }
                Job::VoxhireProcessCvs => onion_recruit_voxhire::process_cvs(pool)
                    .await
                    .map_err(|err| err.to_string()),
                Job::PayrollPeriodNotifications => PayrollService::new(
                    Arc::new(SqlxPayrollRepository::new(pool.clone())),
                    self.identity.clone(),
                    None,
                )
                .notify_payroll_period_open()
                .await
                .map_err(|err| err.to_string()),
                Job::FollowUpBackfill => self
                    .backfill
                    .run(pool, &log)
                    .await
                    .map_err(|err| err.to_string()),
            }
        })
        .await;
        // Repair uses the lock connection itself. RELEASE_LOCK would drain a stalled query.
        if matches!(job, Job::SessionHistoryRepair) && result.is_err() {
            return Err(format!("{name} timed out"));
        }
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
        for job in Job::ALL
            .into_iter()
            .filter(|job| scheduled && job.enabled(self))
        {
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

    async fn catch_up_exchange_rates(&self) {
        let job = Job::CurrencyRefresh;
        let result = match onion_organization_currency::overdue(self.database.pool()).await {
            Ok(true) => self.run(job).await,
            Ok(false) => Ok(()),
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = result {
            eprintln!("{} on start-up: {error}", job.name());
        }
    }

    async fn schedule_job(
        &self,
        job: Job,
        cron: Cron,
        mut stop: tokio::sync::watch::Receiver<bool>,
    ) -> Result<(), String> {
        if matches!(job, Job::CurrencyRefresh) {
            tokio::select! {
                biased;
                _=stop.changed()=>return Ok(()),
                _=self.catch_up_exchange_rates()=>{}
            }
        }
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
    let probe_stop = std::sync::Arc::new(tokio::sync::Notify::new());
    let _probe_handle = probe::start(database.clone(), probe_stop).await?;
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
            identity: identity.clone(),
            backplane: backplane.clone(),
        },
        identity,
        database,
        backplane,
        delivery: std::sync::Arc::new(Mailer::new(cfg.resend_key.clone())),
        mailer: Mailer::new(if key.is_empty() { cfg.resend_key } else { key }),
        audience: env_trimmed("RESEND_AUDIENCE_ID"),
        timeout: config::parse_duration(&duration)
            .ok()
            .or_else(|| duration.parse().ok().map(Duration::from_secs))
            .filter(|d| !d.is_zero())
            .unwrap_or(Duration::from_secs(1800)),
        journal_replay: tokio::sync::Mutex::new(None),
        stock_use_replay: tokio::sync::Mutex::new(None),
        backfill: Backfill::new(&env_trimmed(backfill::BUSINESSES_ENV), &log),
    });
    let result = match selected {
        Some(job) => worker.run(job).await,
        None => worker.schedule().await,
    };
    worker.database.pool().close().await;
    result
}
