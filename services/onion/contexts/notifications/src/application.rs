use crate::domain::{supported_language, ProfileError, UNSUBSCRIBE_LINK_LIFETIME};
use crate::domain::{Change, InboxError, Recipient};
use chrono::{DateTime, Utc};
use onion_platform::backplane::Backplane;
use onion_platform::{auth::AuthUser, tenant::TenantResolver};
use std::sync::Arc;
pub mod email;
pub mod push;
use voxie_contracts::contracts::hub::notification::v1::types::{
    ListMutesResponse, NotificationLevel, RemoveMuteRequest,
};

pub struct Route {
    pub user: i64,
    pub owner: i64,
    pub visible: bool,
    pub email: bool,
    pub push: bool,
    pub breakthrough: bool,
    pub settings: DeliverySettings,
}

#[async_trait::async_trait]
pub trait InboxStore: Send + Sync {
    async fn resolve(&self, res: &crate::domain::Resolution<'_>) -> sqlx::Result<Vec<i64>>;
    async fn resolve_many(&self, res: &crate::domain::Resolutions<'_>) -> sqlx::Result<Vec<i64>>;
    /// How each user should be told about the event. Users outside the business,
    /// and those who muted the subject or turned every channel off, are left out.
    async fn routes(
        &self,
        event: &crate::domain::Event,
        users: &[i64],
        push: bool,
    ) -> sqlx::Result<Vec<Route>>;
    async fn create_event(&self, event: &crate::domain::Event, route: &Route)
        -> sqlx::Result<bool>;
    /// Tells everyone about one event, saving all of the notifications or none.
    async fn create_for_all(
        &self,
        event: &crate::domain::Event,
        routes: &[Route],
    ) -> sqlx::Result<()>;
    /// Which of these subjects the user muted.
    async fn muted_subjects(
        &self,
        user: i64,
        event: &crate::domain::Event,
        subjects: &[i64],
    ) -> sqlx::Result<Vec<i64>>;
    /// Saves all of them or none.
    async fn create_events(
        &self,
        events: &[&crate::domain::Event],
        route: &Route,
    ) -> sqlx::Result<()>;
    async fn link(
        &self,
        token: &str,
        after: chrono::NaiveDateTime,
    ) -> sqlx::Result<Option<(Recipient, String, String)>>;
    async fn settings(&self, r: Recipient) -> sqlx::Result<(Choices, Choices, DeliverySettings)>;
    async fn save_settings(
        &self,
        r: Recipient,
        workspace: bool,
        choices: Vec<PreferenceChoice>,
        delivery: Option<DeliverySettings>,
    ) -> sqlx::Result<()>;
    async fn reset(&self, r: Recipient) -> sqlx::Result<()>;
    async fn list(
        &self,
        r: Recipient,
        filter: crate::domain::Filter,
        cursor: Option<(chrono::NaiveDateTime, i64)>,
    ) -> sqlx::Result<
        voxie_contracts::contracts::hub::notification::v1::types::ListNotificationsResponse,
    >;
    async fn levels(&self, r: Recipient) -> sqlx::Result<Vec<NotificationLevel>>;
    async fn save_level(&self, r: Recipient, level: &NotificationLevel) -> sqlx::Result<bool>;
    async fn mutes(&self, r: Recipient) -> sqlx::Result<ListMutesResponse>;
    async fn mute(&self, r: Recipient, id: i64) -> sqlx::Result<bool>;
    async fn unmute(&self, r: Recipient, record: RemoveMuteRequest) -> sqlx::Result<()>;
    async fn keywords(
        &self,
        r: Recipient,
        replace: Option<Vec<String>>,
    ) -> sqlx::Result<Vec<String>>;
    async fn people(
        &self,
        r: Recipient,
        replace: Option<Vec<i64>>,
    ) -> sqlx::Result<Option<Vec<i64>>>;
    async fn directory(&self, business: i64) -> sqlx::Result<Vec<(i64, String)>>;
    async fn apply(&self, recipient: Recipient, change: Change) -> Result<u64, InboxError>;
}

#[derive(Clone)]
pub struct Inbox {
    pub(crate) store: Arc<dyn InboxStore>,
    tenant: Arc<dyn TenantResolver>,
    backplane: Arc<Backplane>,
}

impl Inbox {
    pub async fn resolve(&self, res: crate::domain::Resolution<'_>) -> Result<(), String> {
        if res.business <= 0 || res.app.is_empty() || res.subject_type.is_empty() || res.id <= 0 {
            return Err("notifications: business, app and subject are required to resolve".into());
        }
        for user in self.store.resolve(&res).await.map_err(|e| e.to_string())? {
            self.invalidate(res.business, user).await;
            self.backplane.notification_updated(user).await;
        }
        Ok(())
    }
    /// Like `resolve` for many subjects, telling each affected user once.
    pub async fn resolve_many(&self, res: crate::domain::Resolutions<'_>) -> Result<(), String> {
        if res.business <= 0 || res.app.is_empty() || res.subject_type.is_empty() {
            return Err("notifications: business, app and subject are required to resolve".into());
        }
        if res.subjects.is_empty() {
            return Ok(());
        }
        let users = self.store.resolve_many(&res).await;
        for user in users.map_err(|e| e.to_string())? {
            self.invalidate(res.business, user).await;
            self.backplane.notification_updated(user).await;
        }
        Ok(())
    }
    /// Tells one user about several subjects at once. The events may only differ in
    /// their subject, title and link, and all of them are saved or none.
    pub async fn notify_each(
        &self,
        events: &[crate::domain::Event],
        user: i64,
    ) -> Result<(), String> {
        let Some(first) = events.first() else {
            return Ok(());
        };
        if events.iter().any(|event| {
            event.business <= 0
                || event.app.is_empty()
                || event.event.is_empty()
                || event.title.is_empty()
                || event.subject_id <= 0
                || (event.business, event.actor) != (first.business, first.actor)
                || (&event.app, &event.event, &event.subject_type)
                    != (&first.app, &first.event, &first.subject_type)
        }) {
            return Err("notifications: only subjects of one kind can be sent together".into());
        }
        if user <= 0 || user == first.actor {
            return Ok(());
        }
        let push = !onion_platform::webpush::public_key().is_empty();
        // Without a subject this leaves out nobody for muting one of them.
        let any = crate::domain::Event {
            subject_id: 0,
            ..first.clone()
        };
        let routes = self.store.routes(&any, &[user], push).await;
        let Some(route) = routes.map_err(|e| e.to_string())?.pop() else {
            return Ok(());
        };
        let subjects: Vec<i64> = events.iter().map(|event| event.subject_id).collect();
        let muted = self.store.muted_subjects(user, first, &subjects).await;
        let muted = muted.map_err(|e| e.to_string())?;
        let events: Vec<_> = events
            .iter()
            .filter(|event| !muted.contains(&event.subject_id))
            .collect();
        if events.is_empty() {
            return Ok(());
        }
        self.store
            .create_events(&events, &route)
            .await
            .map_err(|e| e.to_string())?;
        if route.visible {
            self.invalidate(first.business, user).await;
            self.backplane
                .publish(&format!("user:{user}"), "notification.created", user)
                .await;
        }
        Ok(())
    }
    pub async fn audience(&self, business: i64) -> sqlx::Result<Vec<i64>> {
        Ok(self
            .store
            .directory(business)
            .await?
            .into_iter()
            .take(500)
            .map(|p| p.0)
            .collect())
    }
    /// Returns who has a new notification in their inbox.
    pub async fn notify(
        &self,
        event: &crate::domain::Event,
        recipients: Vec<i64>,
    ) -> Result<Vec<i64>, String> {
        if event.business <= 0
            || event.app.is_empty()
            || event.event.is_empty()
            || event.title.is_empty()
        {
            return Err("notifications: business, app, event type and title are required".into());
        }
        let mut seen = std::collections::HashSet::new();
        let push = !onion_platform::webpush::public_key().is_empty();
        let recipients: Vec<i64> = recipients
            .into_iter()
            .filter(|user| *user > 0 && *user != event.actor && seen.insert(*user))
            .collect();
        let routes = self
            .store
            .routes(event, &recipients, push)
            .await
            .map_err(|e| e.to_string())?;
        // An event with a dedupe key may already have reached some of them, which only
        // separate inserts can tell. They also keep one refused row from stopping the rest.
        let together = routes.len() > 1
            && event.dedupe.is_empty()
            && match self.store.create_for_all(event, &routes).await {
                Ok(()) => true,
                Err(error) => {
                    eprintln!("notifications: batch failed, sending one by one: {error}");
                    false
                }
            };
        let mut reached = Vec::new();
        let mut failed = None;
        for route in routes {
            let user = route.user;
            let created = if together {
                Ok(route.visible)
            } else {
                self.store.create_event(event, &route).await
            };
            match created {
                Ok(true) => {}
                Ok(false) => continue,
                // The dedupe key makes it safe for the caller to try again.
                Err(error) if !event.dedupe.is_empty() => return Err(error.to_string()),
                Err(error) => {
                    failed.get_or_insert(error);
                    continue;
                }
            }
            reached.push(user);
            self.invalidate(event.business, user).await;
            self.backplane
                .publish(&format!("user:{user}"), "notification.created", user)
                .await;
        }
        match failed {
            Some(error) if reached.is_empty() => Err(error.to_string()),
            Some(error) => {
                eprintln!("notifications: some people were not told: {error}");
                Ok(reached)
            }
            None => Ok(reached),
        }
    }
    async fn invalidate(&self, business: i64, user: i64) {
        self.backplane
            .invalidate(&[
                format!("cache:user:{user}:*"),
                format!("cache:notifications:{business}:user:{user}*"),
            ])
            .await;
    }
    pub async fn unsubscribe_link(
        &self,
        token: &str,
        confirm: bool,
    ) -> Result<Option<(String, String)>, String> {
        if token.is_empty() || token.len() > 128 {
            return Ok(None);
        }
        let cutoff = (Utc::now() - UNSUBSCRIBE_LINK_LIFETIME).naive_utc();
        let Some((recipient, event, language)) = self
            .store
            .link(token, cutoff)
            .await
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        if confirm {
            let choice = PreferenceChoice {
                event_type: event.clone(),
                channel: "email".into(),
                enabled: false,
            };
            crate::domain::preferences::validate(std::slice::from_ref(&choice), None)?;
            self.store
                .save_settings(recipient, false, vec![choice], None)
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok(Some((language, event)))
    }
    pub async fn set_level(
        &self,
        r: Recipient,
        l: &NotificationLevel,
    ) -> Result<(), PreferenceError> {
        if r.business <= 0
            || r.user <= 0
            || l.app.is_empty()
            || l.app.len() > 32
            || l.scope_type.is_empty()
            || l.scope_type.len() > 32
            || l.scope_id <= 0
        {
            return Err(PreferenceError::Invalid("app and container are required"));
        }
        if !matches!(l.level.as_str(), "all" | "default" | "mentions" | "mute") {
            return Err(PreferenceError::Invalid(
                "level must be all, default, mentions or mute",
            ));
        }
        if !self
            .store
            .save_level(r, l)
            .await
            .map_err(|_| PreferenceError::Storage)?
        {
            return Err(PreferenceError::Invalid("at most 500 levels"));
        }
        Ok(())
    }
    pub async fn keywords(
        &self,
        r: Recipient,
        replace: Option<Vec<String>>,
    ) -> Result<Vec<String>, PreferenceError> {
        let values = replace
            .map(crate::domain::keywords)
            .transpose()
            .map_err(PreferenceError::Invalid)?;
        self.store
            .keywords(r, values)
            .await
            .map_err(|_| PreferenceError::Storage)
    }
    pub async fn people(
        &self,
        r: Recipient,
        replace: Option<Vec<i64>>,
    ) -> Result<Vec<i64>, PreferenceError> {
        let values = replace
            .map(|ids| crate::domain::important(r.user, ids))
            .transpose()
            .map_err(PreferenceError::Invalid)?;
        self.store
            .people(r, values)
            .await
            .map_err(|_| PreferenceError::Storage)?
            .ok_or(PreferenceError::Invalid("choose people in this workspace"))
    }
    pub async fn choices(&self, r: Recipient) -> sqlx::Result<Vec<(i64, String)>> {
        let mut choices = self.store.directory(r.business).await?;
        choices.retain(|(id, name)| *id > 0 && *id != r.user && !name.trim().is_empty());
        choices.sort_by_cached_key(|(_, name)| name.to_lowercase());
        choices.truncate(500);
        Ok(choices)
    }
    pub fn new(
        store: Arc<dyn InboxStore>,
        tenant: Arc<dyn TenantResolver>,
        backplane: Arc<Backplane>,
    ) -> Self {
        Self {
            store,
            tenant,
            backplane,
        }
    }
    pub async fn recipient(&self, user: &AuthUser) -> Result<Recipient, String> {
        let business = self
            .tenant
            .resolve_business_id(user.business_id, user.user_id)
            .await?;
        Ok(Recipient {
            business,
            user: user.user_id,
        })
    }
    pub async fn apply(&self, recipient: Recipient, change: Change) -> Result<u64, InboxError> {
        let publish = match change {
            Change::Pause { .. } => return self.store.apply(recipient, change).await,
            Change::Read(_) | Change::ReadAll | Change::ReadAllForApp(_) => false,
            Change::Bulk(..) | Change::Snooze(..) | Change::Done(_) => true,
        };
        let changed = self.store.apply(recipient, change).await?;
        let Recipient { business, user } = recipient;
        self.invalidate(business, user).await;
        if publish {
            self.backplane.notification_updated(user).await;
        }
        Ok(changed)
    }
}
pub enum PreferenceError {
    Invalid(&'static str),
    Storage,
}
use crate::domain::preferences::Choices;
use voxie_contracts::contracts::hub::notification::v1::types::{
    DeliverySettings, PreferenceChoice,
};

#[async_trait::async_trait]
pub trait ProfileStore: Send + Sync {
    async fn subscribe(
        &self,
        user: i64,
        sub: onion_platform::webpush::Subscription,
    ) -> sqlx::Result<()>;
    async fn unsubscribe(&self, user: i64, endpoint: &str) -> sqlx::Result<()>;
    /// The saved language, and whether the person picked it themselves.
    async fn language(&self, user: i64) -> Result<Option<(String, bool)>, ProfileError>;
    /// A language that was not picked never replaces one that was.
    async fn save(&self, user: i64, language: &str, chosen: bool) -> Result<(), ProfileError>;
}

#[derive(Clone)]
pub struct Profiles {
    store: Arc<dyn ProfileStore>,
    pub(crate) push_key: String,
}

impl Profiles {
    pub async fn subscribe(
        &self,
        user: i64,
        sub: onion_platform::webpush::Subscription,
    ) -> Result<(), PushError> {
        if self.push_key.is_empty() {
            return Err(PushError::Disabled);
        }
        if !sub.valid() {
            return Err(PushError::Invalid);
        }
        self.store
            .subscribe(user, sub)
            .await
            .map_err(|_| PushError::Storage)
    }
    pub async fn unsubscribe(&self, user: i64, endpoint: &str) -> Result<(), PreferenceError> {
        if endpoint.is_empty() || endpoint.len() > 1024 {
            return Err(PreferenceError::Invalid("endpoint"));
        }
        self.store
            .unsubscribe(user, endpoint)
            .await
            .map_err(|_| PreferenceError::Storage)
    }
    pub fn new(store: Arc<dyn ProfileStore>, push_key: String) -> Self {
        Self { store, push_key }
    }
    pub async fn language(&self, user: i64) -> Result<(String, bool), ProfileError> {
        Ok(self
            .store
            .language(user)
            .await?
            .filter(|(language, _)| supported_language(language))
            .unwrap_or_else(|| ("en".into(), false)))
    }
    pub async fn set_language(
        &self,
        user: i64,
        language: &str,
        chosen: bool,
    ) -> Result<(), ProfileError> {
        if !supported_language(language) {
            return Err(ProfileError::UnknownLanguage);
        }
        self.store.save(user, language, chosen).await
    }
}
pub enum PushError {
    Disabled,
    Invalid,
    Storage,
}

#[async_trait::async_trait]
pub trait UnsubscribeLinks: Send + Sync {
    async fn delete_before(&self, cutoff: DateTime<Utc>) -> Result<(), String>;
}

pub async fn clean_unsubscribe_links(
    store: &dyn UnsubscribeLinks,
    now: DateTime<Utc>,
) -> Result<(), String> {
    store.delete_before(now - UNSUBSCRIBE_LINK_LIFETIME).await
}
