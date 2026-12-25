use onion_identity::application::IdentityService;
use onion_notifications::{application::Inbox, domain::Event};
use onion_platform::authorization::APP_CRM;

/// Tells everyone who can edit CRM records that a lead arrived with nobody on it.
pub async fn captured(
    inbox: &Inbox,
    identity: &IdentityService,
    business: i64,
    id: i64,
    title: String,
    source: String,
) -> Result<(), String> {
    let audience = inbox.audience(business).await.map_err(|e| e.to_string())?;
    let managers = identity
        .allowed_users(business, &audience, |account| {
            account.has_app_access(APP_CRM)
                && account.has_app_permission(APP_CRM, "crm:customers:edit")
        })
        .await?;
    inbox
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
