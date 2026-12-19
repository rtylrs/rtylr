use super::IdentityService;
use onion_notifications::{application::Inbox, domain::Event};
use onion_platform::{auth::AuthUser, authorization::APP_CRM};
use std::sync::Arc;

pub struct Activation(pub Arc<onion_crm_sales::application::Sales>);
#[async_trait::async_trait]
impl onion_pager::application::Activation for Activation {
    async fn enabled(&self, business: i64) -> Result<(), String> {
        self.0.activate(business).await
    }
}
pub struct Notices {
    pub inbox: Inbox,
    pub identity: Arc<IdentityService>,
}
impl Notices {
    async fn deliver(&self, user: i64, event: Event) -> Result<(), String> {
        let access = self.identity.effective_access(event.business, user).await?;
        let account = AuthUser {
            user_id: user,
            business_id: event.business,
            effective_access: Some(access),
            ..Default::default()
        };
        if account.has_app_access(APP_CRM) {
            self.inbox.notify(&event, vec![user]).await?;
        }
        Ok(())
    }
}
#[async_trait::async_trait]
impl onion_crm_sales::application::Notices for Notices {
    async fn imported(
        &self,
        business: i64,
        actor: i64,
        user: i64,
        id: i64,
        file: &str,
        count: i64,
    ) -> Result<(), String> {
        self.deliver(
            user,
            Event {
                business,
                actor,
                app: "crm".into(),
                event: "crm.lead.imported".into(),
                subject_type: "crm_lead_import".into(),
                subject_id: id,
                subject_title: file.into(),
                title: "Leads imported for you".into(),
                body: count.to_string(),
                link: format!("/crm/sales/leads?import={id}"),
                dedupe: format!("crm-import:{id}"),
                ..Default::default()
            },
        )
        .await
    }
    async fn moved(
        &self,
        business: i64,
        actor: i64,
        user: i64,
        m: &onion_crm_sales::domain::deals::Moved,
    ) -> Result<(), String> {
        self.deliver(
            user,
            Event {
                business,
                actor,
                app: "crm".into(),
                event: "crm.deal.stage_changed".into(),
                subject_type: "crm_deal".into(),
                subject_id: m.deal.id,
                subject_title: m.deal.title.clone(),
                title: "Deal moved".into(),
                context: m.pipeline.clone(),
                body: m.stage.clone(),
                link: format!("/crm/sales/deals/{}", m.deal.id),
                ..Default::default()
            },
        )
        .await
    }
    async fn assigned(
        &self,
        business: i64,
        actor: i64,
        id: i64,
        user: i64,
        title: String,
        pipeline: Option<String>,
    ) -> Result<(), String> {
        let subject = if pipeline.is_some() { "deal" } else { "lead" };
        self.deliver(
            user,
            Event {
                business,
                actor,
                app: "crm".into(),
                event: format!("crm.{subject}.assigned"),
                subject_type: format!("crm_{subject}"),
                subject_id: id,
                subject_title: title,
                title: if pipeline.is_some() {
                    "Deal assigned to you"
                } else {
                    "Lead assigned to you"
                }
                .into(),
                context: pipeline.unwrap_or_default(),
                needs_action: true,
                link: format!("/crm/sales/{subject}s/{id}"),
                ..Default::default()
            },
        )
        .await
    }
    async fn resolve(
        &self,
        business: i64,
        id: i64,
        user: Option<i64>,
        deal: bool,
    ) -> Result<(), String> {
        self.inbox
            .resolve(onion_notifications::domain::Resolution {
                business,
                app: "crm",
                subject_type: if deal { "crm_deal" } else { "crm_lead" },
                id,
                user,
                event: user.map(|_| {
                    if deal {
                        "crm.deal.assigned"
                    } else {
                        "crm.lead.assigned"
                    }
                }),
            })
            .await
    }
    async fn captured(
        &self,
        business: i64,
        id: i64,
        title: String,
        source: String,
    ) -> Result<(), String> {
        let mut managers = Vec::new();
        for user in self
            .inbox
            .audience(business)
            .await
            .map_err(|e| e.to_string())?
        {
            let Ok(access) = self.identity.effective_access(business, user).await else {
                continue;
            };
            let account = AuthUser {
                user_id: user,
                business_id: business,
                effective_access: Some(access),
                ..Default::default()
            };
            if account.has_app_access(APP_CRM)
                && account.has_app_permission(APP_CRM, "crm:customers:edit")
            {
                managers.push(user)
            }
        }
        self.inbox
            .notify(
                &Event {
                    business,
                    app: "crm".into(),
                    event: "crm.lead.captured".into(),
                    subject_type: "crm_lead".into(),
                    subject_id: id,
                    subject_title: title,
                    title: "New lead to assign".into(),
                    body: source,
                    needs_action: true,
                    link: format!("/crm/sales/leads/{id}"),
                    ..Default::default()
                },
                managers,
            )
            .await?;
        Ok(())
    }
}
