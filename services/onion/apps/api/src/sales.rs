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
    pub work: Arc<onion_flow_workspaces::application::Workspaces>,
}
impl Notices {
    async fn can_open(&self, business: i64, user: i64) -> Result<bool, String> {
        let access = self.identity.effective_access(business, user).await?;
        let account = AuthUser {
            user_id: user,
            business_id: business,
            effective_access: Some(access),
            ..Default::default()
        };
        Ok(account.has_app_access(APP_CRM))
    }
    async fn deliver(&self, user: i64, event: Event) -> Result<(), String> {
        let personal: Result<(), String> = async {
            if user != event.actor && self.can_open(event.business, user).await? {
                self.inbox.notify(&event, vec![user]).await?;
            }
            Ok(())
        }
        .await;
        let team = self.team(user, std::slice::from_ref(&event)).await;
        personal.and(team)
    }
    async fn team(&self, owner: i64, events: &[Event]) -> Result<(), String> {
        let Some(first) = events.first() else {
            return Ok(());
        };
        let (kind, title) = match first.event.as_str() {
            "crm.lead.assigned" => ("crm.lead.team_assigned", "Team lead assigned"),
            "crm.deal.assigned" => ("crm.deal.team_assigned", "Team deal assigned"),
            "crm.deal.stage_changed" => ("crm.deal.team_stage_changed", "Team deal moved"),
            _ => return Ok(()),
        };
        let mut candidates = self
            .inbox
            .audience(first.business)
            .await
            .map_err(|e| e.to_string())?;
        candidates.retain(|id| *id != owner && *id != first.actor);
        let managers = self
            .identity
            .allowed_users(first.business, &candidates, |u| {
                u.has_app_access(APP_CRM)
                    && u.has_business_wide_app_permission(APP_CRM, "crm:customers:view")
                    && u.has_business_wide_app_permission(APP_CRM, "crm:customers:edit")
            })
            .await?;
        let copies: Vec<_> = events
            .iter()
            .map(|e| Event {
                event: kind.into(),
                title: title.into(),
                needs_action: false,
                ..e.clone()
            })
            .collect();
        if copies.len() == 1 {
            self.inbox.notify(&copies[0], managers).await?;
            return Ok(());
        }
        let mut result = Ok(());
        for user in managers {
            for batch in copies.chunks(200) {
                if let Err(e) = self.inbox.notify_each(batch, user).await {
                    result = Err(e);
                }
            }
        }
        result
    }
    async fn personal_batch(
        &self,
        business: i64,
        user: i64,
        events: Vec<Event>,
    ) -> Result<(), String> {
        if events.first().is_some_and(|e| e.actor == user) || !self.can_open(business, user).await?
        {
            return Ok(());
        }
        if self.inbox.notify_each(&events, user).await.is_ok() {
            return Ok(());
        }
        let mut result = Ok(());
        for event in events {
            if let Err(e) = self.inbox.notify(&event, vec![user]).await {
                result = Err(e);
            }
        }
        result
    }
}
/// A lead given to a rep, or a deal when `pipeline` is set.
fn assignment(
    business: i64,
    actor: i64,
    id: i64,
    subject_title: String,
    pipeline: Option<String>,
) -> Event {
    let (subject, title) = match pipeline {
        Some(_) => ("deal", "Deal assigned to you"),
        None => ("lead", "Lead assigned to you"),
    };
    Event {
        business,
        actor,
        app: "crm".into(),
        event: format!("crm.{subject}.assigned"),
        subject_type: format!("crm_{subject}"),
        subject_id: id,
        subject_title,
        title: title.into(),
        context: pipeline.unwrap_or_default(),
        needs_action: true,
        link: format!("/crm/sales/{subject}s/{id}"),
        ..Default::default()
    }
}
#[async_trait::async_trait]
impl onion_crm_sales::application::Notices for Notices {
    async fn follow_up_created(&self, business: i64, actor: i64, id: i64) -> Result<(), String> {
        self.work.follow_up_created(business, actor, id).await
    }
    async fn follow_ups_closed(&self, business: i64, work: &[i64]) -> Result<(), String> {
        self.work.follow_ups_closed(business, work).await
    }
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
    async fn leads_assigned(
        &self,
        business: i64,
        actor: i64,
        user: i64,
        leads: Vec<(i64, String)>,
    ) -> Result<(), String> {
        let mut events: Vec<Event> = leads
            .into_iter()
            .map(|(id, title)| assignment(business, actor, id, title, None))
            .collect();
        let team = self.team(user, &events).await;
        // Preserve the existing limit on personal assignment notices.
        events.truncate(200);
        self.personal_batch(business, user, events).await.and(team)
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
        self.deliver(user, assignment(business, actor, id, title, pipeline))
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
    async fn resolve_leads(
        &self,
        business: i64,
        leads: &[(i64, Option<i64>)],
    ) -> Result<(), String> {
        self.inbox
            .resolve_many(onion_notifications::domain::Resolutions {
                business,
                app: "crm",
                subject_type: "crm_lead",
                subjects: leads,
                event: "crm.lead.assigned",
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
        onion_crm_sales::announce::captured(
            &self.inbox,
            &self.identity,
            business,
            id,
            title,
            source,
        )
        .await
    }
}
