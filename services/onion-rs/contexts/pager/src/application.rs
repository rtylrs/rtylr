use crate::domain::stats::{Period, Stats, TicketTimes};
use crate::domain::ticket::Ticket;
use crate::domain::{PagerError, Scan, Settings, Venue};
use chrono::NaiveDateTime;
use onion_platform::{auth::AuthUser, tenant::TenantResolver};
use std::sync::Arc;
mod orders;
mod push;

pub struct View {
    pub ticket: Ticket,
    pub name: String,
    pub logo: String,
    pub ahead: i32,
    pub settings: Settings,
    pub now: NaiveDateTime,
}

pub use onion_pos_orders::application::can_manage_orders;

#[async_trait::async_trait]
pub trait Venues: Send + Sync {
    async fn businesses(&self) -> Result<Vec<i64>, PagerError>;
    async fn cleanup_subscriptions(&self, now: NaiveDateTime) -> Result<(), PagerError>;
    async fn transition(
        &self,
        t: &Ticket,
        action: crate::domain::ticket::Action,
        now: NaiveDateTime,
    ) -> Result<(), PagerError>;
    async fn order_ticket(&self, business: i64, id: i64) -> Result<Option<Ticket>, PagerError>;
    async fn create_order(&self, t: &Ticket, fulfillment: &str) -> Result<Option<i64>, PagerError>;
    async fn save_step(&self, t: &Ticket) -> Result<(), PagerError>;
    async fn forget(&self, t: &Ticket) -> Result<(), PagerError>;
    async fn prep(&self, business: i64, location: i64, items: &[i64]) -> Result<i64, PagerError>;
    async fn load(&self, business: i64, now: NaiveDateTime, slot: i64) -> Result<i64, PagerError>;
    async fn remind(&self, t: &Ticket, now: NaiveDateTime) -> Result<(), PagerError>;
    async fn browsers(
        &self,
        t: &Ticket,
    ) -> Result<Vec<(i64, onion_platform::webpush::Subscription)>, PagerError>;
    async fn delete_browser(&self, business: i64, id: i64) -> Result<(), PagerError>;
    async fn staff_ticket(&self, business: i64, id: i64) -> Result<Ticket, PagerError>;
    async fn label(
        &self,
        t: &Ticket,
        label: &str,
        kind: &str,
        minutes: i32,
        now: NaiveDateTime,
    ) -> Result<(), PagerError>;
    async fn eta(&self, t: &Ticket, minutes: i32, now: NaiveDateTime) -> Result<(), PagerError>;
    async fn subscribe(
        &self,
        ticket: &Ticket,
        sub: &onion_platform::webpush::Subscription,
        now: NaiveDateTime,
    ) -> Result<(), PagerError>;
    async fn board(&self, business: i64, now: NaiveDateTime) -> Result<Vec<Ticket>, PagerError>;
    async fn by_token(&self, token: &str) -> Result<Ticket, PagerError>;
    async fn profile(&self, business: i64) -> Result<(String, String), PagerError>;
    async fn touch(&self, ticket: &Ticket, now: NaiveDateTime) -> Result<(), PagerError>;
    async fn ahead(&self, ticket: &Ticket, now: NaiveDateTime) -> Result<i32, PagerError>;
    async fn acknowledge(&self, ticket: &Ticket, now: NaiveDateTime) -> Result<(), PagerError>;
    async fn join(
        &self,
        business: i64,
        ticket: &Scan,
        now: chrono::NaiveDateTime,
        prep: i16,
    ) -> Result<(), PagerError>;
    async fn expire_stale(
        &self,
        business: i64,
        kind: Lifetime,
        since: chrono::NaiveDateTime,
    ) -> Result<(), PagerError>;
    async fn open_codes(
        &self,
        business: i64,
        since: chrono::NaiveDateTime,
    ) -> Result<Vec<String>, PagerError>;
    async fn insert_scan(
        &self,
        business: i64,
        scan: &Scan,
        now: chrono::NaiveDateTime,
    ) -> Result<bool, PagerError>;
    async fn save_settings(&self, business: i64, settings: &Settings) -> Result<(), PagerError>;
    async fn timezone(&self, business: i64) -> Result<String, PagerError>;
    async fn tickets_since(
        &self,
        business: i64,
        since: chrono::NaiveDateTime,
    ) -> Result<Vec<TicketTimes>, PagerError>;
    async fn active_by_slug(&self, slug: &str) -> Result<Option<Venue>, PagerError>;
    async fn settings(&self, business: i64) -> Result<Settings, PagerError>;
}

#[derive(Clone)]
pub struct Pager {
    activation: Option<Arc<dyn Activation>>,
    orders: onion_pos_orders::application::Orders,
    sender: Option<Arc<onion_platform::webpush::Sender>>,
    rounds: push::Rounds,
    venues: Arc<dyn Venues>,
    tenant: Arc<dyn TenantResolver>,
    pub(crate) push_key: String,
}

#[async_trait::async_trait]
pub trait Activation: Send + Sync {
    async fn enabled(&self, business: i64) -> Result<(), String>;
}
impl Pager {
    pub fn with_activation(mut self, activation: Arc<dyn Activation>) -> Self {
        self.activation = Some(activation);
        self
    }
    pub async fn transition(
        &self,
        user: &AuthUser,
        id: i64,
        action: crate::domain::ticket::Action,
    ) -> Result<Ticket, PagerError> {
        use crate::domain::ticket::Action;
        let business = self.business(user).await?;
        let now = chrono::Utc::now().naive_utc();
        let t = self.staff_ticket(business, id, now).await?;
        if t.order.is_some() {
            return self.order_status(user, id, action.order_status(), "").await;
        }
        if !action.allows(&t) {
            return Err(PagerError::InvalidTransition);
        }
        self.venues.transition(&t, action, now).await?;
        let updated = self.staff_ticket(business, id, now).await?;
        if updated.status != action.target() {
            return Err(PagerError::InvalidTransition);
        }
        match action {
            Action::Ready => self.notify(&updated, "ready", true),
            Action::Collect => {
                if self.venues.forget(&updated).await.is_err() {
                    eprintln!("Pager subscription cleanup failed")
                }
            }
            Action::Undo => {}
        }
        Ok(updated)
    }
    pub async fn remind(&self, user: &AuthUser, id: i64) -> Result<Ticket, PagerError> {
        let business = self.business(user).await?;
        let now = chrono::Utc::now().naive_utc();
        let t = self.staff_ticket(business, id, now).await?;
        if t.order.is_some() && !can_manage_orders(user) {
            return Err(PagerError::Forbidden);
        }
        if t.status != "ready" || t.kind.is_empty() {
            return Err(PagerError::InvalidTransition);
        }
        self.venues.remind(&t, now).await?;
        let updated = self.staff_ticket(business, id, now).await?;
        if updated.status != "ready" {
            return Err(PagerError::InvalidTransition);
        }
        self.notify(&updated, "remind", true);
        Ok(updated)
    }
    async fn staff_ticket(
        &self,
        business: i64,
        id: i64,
        now: NaiveDateTime,
    ) -> Result<Ticket, PagerError> {
        let mut ticket = self.venues.staff_ticket(business, id).await?;
        ticket.expire(now);
        Ok(ticket)
    }
    pub async fn label(
        &self,
        user: &AuthUser,
        id: i64,
        raw: &str,
        prep: Option<i32>,
    ) -> Result<Ticket, PagerError> {
        let business = self.business(user).await?;
        let settings = self.venues.settings(business).await?;
        let (label, kind) = crate::domain::label(raw, &settings.label_mode)?;
        let minutes = prep.unwrap_or(settings.prep_minutes.into());
        if !(0..=120).contains(&minutes) {
            return Err(PagerError::InvalidPrep);
        }
        let now = chrono::Utc::now().naive_utc();
        let ticket = self.staff_ticket(business, id, now).await?;
        if ticket.status != "waiting" {
            return Err(PagerError::InvalidTransition);
        }
        if ticket.label == label && ticket.kind == kind && prep.is_none() {
            return Ok(ticket);
        }
        self.venues
            .label(&ticket, &label, kind, minutes, now)
            .await?;
        let updated = self.staff_ticket(business, id, now).await?;
        if updated.status != "waiting" || updated.label != label || updated.kind != kind {
            return Err(PagerError::InvalidTransition);
        }
        Ok(updated)
    }
    pub async fn eta(&self, user: &AuthUser, id: i64, minutes: i32) -> Result<Ticket, PagerError> {
        let business = self.business(user).await?;
        let now = chrono::Utc::now().naive_utc();
        let t = self.staff_ticket(business, id, now).await?;
        if t.order.is_some() && !can_manage_orders(user) {
            return Err(PagerError::Forbidden);
        }
        if t.status != "waiting" || t.kind.is_empty() {
            return Err(PagerError::InvalidTransition);
        }
        self.venues.eta(&t, minutes, now).await?;
        let updated = self.staff_ticket(business, id, now).await?;
        self.notify(&updated, "eta", false);
        Ok(updated)
    }
    pub async fn subscribe(
        &self,
        token: &str,
        sub: onion_platform::webpush::Subscription,
    ) -> Result<(), PagerError> {
        let now = chrono::Utc::now().naive_utc();
        let (ticket, _) = self.ticket(token, now).await?;
        if !matches!(ticket.status.as_str(), "waiting" | "ready") {
            return Err(PagerError::TicketNotFound);
        }
        if !sub.valid() {
            return Err(PagerError::InvalidPush);
        }
        if self.push_key.is_empty() {
            return Ok(());
        }
        self.venues.subscribe(&ticket, &sub, now).await
    }
    pub async fn board(
        &self,
        user: &AuthUser,
    ) -> Result<(Vec<Ticket>, Settings, NaiveDateTime), PagerError> {
        let business = self.business(user).await?;
        let now = chrono::Utc::now().naive_utc();
        let tickets = self.venues.board(business, now).await?;
        let mut settings = self.venues.settings(business).await?;
        settings.clear_inactive_busy_mode(now);
        Ok((tickets, settings, now))
    }
    async fn ticket(
        &self,
        token: &str,
        now: NaiveDateTime,
    ) -> Result<(Ticket, Settings), PagerError> {
        if token.len() != 32
            || !token
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(PagerError::TicketNotFound);
        }
        let mut ticket = self.venues.by_token(token).await?;
        let settings = self.venues.settings(ticket.business).await?;
        if !settings.enabled {
            return Err(PagerError::TicketNotFound);
        }
        ticket.expire(now);
        Ok((ticket, settings))
    }
    pub async fn acknowledge(&self, token: &str) -> Result<(), PagerError> {
        let now = chrono::Utc::now().naive_utc();
        let (ticket, _) = self.ticket(token, now).await?;
        if ticket.ringing() && ticket.acknowledged.is_none() {
            self.venues.acknowledge(&ticket, now).await?;
        }
        Ok(())
    }
    pub async fn view(&self, token: &str) -> Result<View, PagerError> {
        let now = chrono::Utc::now().naive_utc();
        let (ticket, settings) = self.ticket(token, now).await?;
        let (name, logo) = self.venues.profile(ticket.business).await?;
        if ticket.needs_touch(now) && self.venues.touch(&ticket, now).await.is_err() {
            eprintln!("Pager phone seen update failed")
        }
        let ahead = if ticket.status == "waiting" && !ticket.kind.is_empty() {
            self.venues.ahead(&ticket, now).await?
        } else {
            0
        };
        Ok(View {
            ticket,
            settings,
            name,
            logo,
            ahead,
            now,
        })
    }
    pub async fn join(&self, slug: &str, number: &str) -> Result<Scan, PagerError> {
        let venue = self.public_venue(slug).await?;
        if !venue.customer_numbers {
            return Err(PagerError::JoinOff);
        }
        let ticket = Scan::numbered(number)?;
        let prep = self.venues.settings(venue.business).await?.prep_minutes;
        self.venues
            .join(
                venue.business,
                &ticket,
                chrono::Utc::now().naive_utc(),
                prep,
            )
            .await?;
        Ok(ticket)
    }
    pub async fn scan(&self, slug: &str) -> Result<Scan, PagerError> {
        let venue = self.public_venue(slug).await?;
        if venue.customer_numbers {
            return Err(PagerError::TypeNumber);
        }
        let now = chrono::Utc::now().naive_utc();
        let since = now - chrono::Duration::minutes(15);
        self.venues
            .expire_stale(venue.business, Lifetime::Unlabelled, since)
            .await?;
        for _ in 0..10 {
            let scan = Scan::draw(self.venues.open_codes(venue.business, since).await?)?;
            if self.venues.insert_scan(venue.business, &scan, now).await? {
                return Ok(scan);
            }
        }
        Err(PagerError::TooManyOpen)
    }
    pub async fn update(
        &self,
        user: &AuthUser,
        patch: voxie_contracts::contracts::pager::v1::types::UpdateSettingsRequest,
    ) -> Result<Settings, PagerError> {
        let business = self.business(user).await?;
        if !user.is_business_admin()
            && !user.has_app_permission(onion_platform::authorization::APP_POS, "pos:pager:manage")
        {
            return Err(PagerError::Forbidden);
        }
        let mut settings = self.venues.settings(business).await?;
        let was_enabled = settings.enabled;
        settings.apply(patch, chrono::Utc::now().naive_utc())?;
        self.venues.save_settings(business, &settings).await?;
        if !was_enabled && settings.enabled {
            if let Some(hook) = self.activation.clone() {
                tokio::spawn(async move {
                    if !matches!(
                        tokio::time::timeout(
                            std::time::Duration::from_secs(15),
                            hook.enabled(business)
                        )
                        .await,
                        Ok(Ok(()))
                    ) {
                        eprintln!("Rennili lead capture failed for business {business}");
                    }
                });
            }
        }
        Ok(settings)
    }
    pub async fn busy(
        &self,
        user: &AuthUser,
        extra: i32,
        duration: Option<i32>,
    ) -> Result<Settings, PagerError> {
        let business = self.business(user).await?;
        if !can_manage_orders(user) {
            return Err(PagerError::Forbidden);
        }
        let mut settings = self.venues.settings(business).await?;
        settings.set_busy(extra, duration, chrono::Utc::now().naive_utc())?;
        self.venues.save_settings(business, &settings).await?;
        Ok(settings)
    }
    pub fn new(
        orders: onion_pos_orders::application::Orders,
        venues: Arc<dyn Venues>,
        tenant: Arc<dyn TenantResolver>,
        push_key: String,
    ) -> Self {
        Self {
            orders,
            activation: None,
            venues,
            tenant,
            push_key,
            sender: onion_platform::webpush::Sender::from_env().map(Arc::new),
            rounds: Default::default(),
        }
    }
    async fn business(&self, user: &AuthUser) -> Result<i64, PagerError> {
        self.tenant
            .resolve_business_id(user.business_id, user.user_id)
            .await
            .map_err(|_| PagerError::Forbidden)
    }
    pub async fn stats(&self, user: &AuthUser, days: i32) -> Result<Stats, PagerError> {
        let business = self.business(user).await?;
        let zone = self.venues.timezone(business).await?;
        let period = Period::new(&zone, days, chrono::Utc::now());
        let rows = self
            .venues
            .tickets_since(business, period.since().ok_or(PagerError::Internal)?)
            .await?;
        Ok(period.count(rows))
    }
    pub async fn settings(&self, user: &AuthUser) -> Result<Settings, PagerError> {
        let business = self.business(user).await?;
        let mut settings = self.venues.settings(business).await?;
        settings.clear_inactive_busy_mode(chrono::Utc::now().naive_utc());
        Ok(settings)
    }
    pub async fn public_venue(&self, slug: &str) -> Result<Venue, PagerError> {
        let slug = slug.trim().to_lowercase();
        if slug.is_empty() {
            return Err(PagerError::VenueNotFound);
        }
        self.venues
            .active_by_slug(&slug)
            .await?
            .filter(|v| v.enabled)
            .ok_or(PagerError::VenueNotFound)
    }
}

#[derive(Clone, Copy)]
pub enum Lifetime {
    Unlabelled,
    Labelled,
    Order,
}

pub async fn sweep(venues: &dyn Venues, now: NaiveDateTime) -> Result<(), String> {
    let mut errors = Vec::new();
    for business in venues
        .businesses()
        .await
        .map_err(|_| "listing Pager businesses failed")?
    {
        for (kind, minutes) in [
            (Lifetime::Unlabelled, 15),
            (Lifetime::Labelled, 60),
            (Lifetime::Order, 360),
        ] {
            if venues
                .expire_stale(business, kind, now - chrono::Duration::minutes(minutes))
                .await
                .is_err()
            {
                errors.push(format!("business {business}: ticket expiration failed"));
                break;
            }
        }
    }
    if venues.cleanup_subscriptions(now).await.is_err() {
        errors.push("Pager subscription cleanup failed".into())
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}
