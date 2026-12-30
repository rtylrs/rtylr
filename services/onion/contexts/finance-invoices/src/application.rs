use crate::infrastructure::Store;
use onion_platform::{auth::AuthUser, authorization::APP_FINANCE, tenant::TenantResolver};
use std::sync::Arc;
pub struct Invoices {
    pub identity: Arc<onion_identity::application::IdentityService>,
    pub inbox: onion_notifications::application::Inbox,
    pub backplane: Arc<onion_platform::backplane::Backplane>,
    pub tenant: Arc<dyn TenantResolver>,
    pub store: Store,
}
impl Invoices {
    pub async fn announce(
        &self,
        b: i64,
        actor: i64,
        p: &crate::wire::RecordPaymentResponsePayload,
    ) -> Result<(), String> {
        let (creator, number, client, settled) = self
            .store
            .notice(b, p.invoice_id)
            .await
            .map_err(|e| e.to_string())?;
        if settled {
            self.resolve(b, p.invoice_id).await;
        }
        let recipients = self.recipients(b, creator).await?;
        self.inbox
            .notify(
                &onion_notifications::domain::Event {
                    business: b,
                    actor,
                    app: "finance".into(),
                    event: "finance.invoice.payment_received".into(),
                    subject_type: "finance_invoice".into(),
                    subject_id: p.invoice_id,
                    subject_title: number,
                    title: "Payment recorded".into(),
                    body: format!("{:.2} {}", p.amount, p.currency).trim().into(),
                    context: client,
                    link: format!("/finance/invoices/{}", p.invoice_id),
                    dedupe: format!("finance.invoice.payment_received:{}", p.id),
                    ..Default::default()
                },
                recipients,
            )
            .await?;
        Ok(())
    }
    /// Announces each invoice a customer's payment at the till went to. A repeat tells nobody
    /// twice, and the payment stands when a notice cannot be sent.
    pub async fn announce_till_payment(&self, b: i64, actor: i64, entry: i64) {
        let payments = match self.store.till_payments(b, entry).await {
            Ok(payments) => payments,
            Err(error) => {
                eprintln!("Failed to read what till payment {entry} paid: {error}");
                return;
            }
        };
        for payment in &payments {
            if let Err(error) = self.announce(b, actor, payment).await {
                eprintln!("Failed to announce invoice payment {}: {error}", payment.id);
            }
        }
    }
    async fn recipients(&self, b: i64, creator: Option<i64>) -> Result<Vec<i64>, String> {
        let mut audience = self.inbox.audience(b).await.map_err(|e| e.to_string())?;
        if let Some(id) = creator {
            audience.push(id)
        }
        self.identity
            .allowed_users(b, &audience, |u| {
                u.has_app_access(APP_FINANCE)
                    && (u.has_app_permission(APP_FINANCE, "finance:invoices:create")
                        || (creator == Some(u.user_id)
                            && u.has_app_permission(APP_FINANCE, "finance:invoices:view")))
            })
            .await
    }
    pub async fn overdue(&self, today: chrono::NaiveDate) -> sqlx::Result<()> {
        // Paid or cancelled where nobody cleared the notice, or where clearing it failed.
        match self.store.settled_overdue().await {
            Ok(settled) => {
                for (b, id) in settled {
                    self.resolve(b, id).await;
                }
            }
            Err(error) => eprintln!("Failed to find overdue notices of closed invoices: {error}"),
        }
        for candidate in self.store.candidates(today).await? {
            let Some(stage) = candidate.stage(today) else {
                continue;
            };
            let b = candidate.business;
            let id = candidate.id;
            if !self.store.claim(b, id, stage).await? {
                continue;
            }
            self.resolve(b, id).await;
            let result = async {
                let recipients = self.recipients(b, candidate.creator).await?;
                self.inbox
                    .notify(
                        &onion_notifications::domain::Event {
                            business: b,
                            app: "finance".into(),
                            event: "finance.invoice.overdue".into(),
                            subject_type: "finance_invoice".into(),
                            subject_id: id,
                            subject_title: candidate.number,
                            title: "Invoice overdue".into(),
                            body: format!("{:.2} {}", candidate.amount, candidate.currency)
                                .trim()
                                .into(),
                            context: candidate.client,
                            link: format!("/finance/invoices/{id}"),
                            needs_action: true,
                            dedupe: format!("finance.invoice.overdue:{id}:{stage}"),
                            ..Default::default()
                        },
                        recipients,
                    )
                    .await
            }
            .await;
            if result.is_err() {
                eprintln!("Failed to notify about overdue invoice {id}")
            }
        }
        Ok(())
    }
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[format!("cache:invoices:{b}:*")])
            .await;
    }
    pub async fn resolve(&self, b: i64, id: i64) {
        if self
            .inbox
            .resolve(onion_notifications::domain::Resolution {
                business: b,
                app: "finance",
                subject_type: "finance_invoice",
                id,
                user: None,
                event: Some("finance.invoice.overdue"),
            })
            .await
            .is_err()
        {
            eprintln!("Failed to clear overdue notice for invoice {id}");
        }
    }
    pub async fn business(&self, user: &AuthUser, permission: &str) -> Option<i64> {
        if !user.has_app_permission(APP_FINANCE, permission) {
            return None;
        }
        self.tenant
            .resolve_business_id(user.business_id, user.user_id)
            .await
            .ok()
    }
}
