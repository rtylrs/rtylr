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
#[async_trait::async_trait]
impl onion_crm_sales::application::Notices for Notices {
    async fn assigned(
        &self,
        business: i64,
        actor: i64,
        id: i64,
        user: i64,
        title: String,
    ) -> Result<(), String> {
        let access = self.identity.effective_access(business, user).await?;
        let account = AuthUser {
            user_id: user,
            business_id: business,
            effective_access: Some(access),
            ..Default::default()
        };
        if account.has_app_access(APP_CRM) {
            self.inbox
                .notify(
                    &Event {
                        business,
                        actor,
                        app: "crm".into(),
                        event: "crm.lead.assigned".into(),
                        subject_type: "crm_lead".into(),
                        subject_id: id,
                        subject_title: title,
                        title: "Lead assigned to you".into(),
                        needs_action: true,
                        link: format!("/crm/sales/leads/{id}"),
                        ..Default::default()
                    },
                    vec![user],
                )
                .await?;
        }
        Ok(())
    }
    async fn resolve_lead(&self, business: i64, id: i64, user: Option<i64>) -> Result<(), String> {
        self.inbox
            .resolve(onion_notifications::domain::Resolution {
                business,
                app: "crm",
                subject_type: "crm_lead",
                id,
                user,
                event: user.map(|_| "crm.lead.assigned"),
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
