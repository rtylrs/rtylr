use crate::domain::stats::{Period, Stats, TicketTimes};
use crate::domain::{PagerError, Settings, Venue};
use onion_platform::{auth::AuthUser, tenant::TenantResolver};
use std::sync::Arc;

#[async_trait::async_trait]
pub trait Venues: Send + Sync {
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
    venues: Arc<dyn Venues>,
    tenant: Arc<dyn TenantResolver>,
    pub(crate) push_key: String,
}

impl Pager {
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
        settings.apply(patch, chrono::Utc::now().naive_utc())?;
        self.venues.save_settings(business, &settings).await?;
        Ok(settings)
    }
    pub async fn busy(
        &self,
        user: &AuthUser,
        extra: i32,
        duration: Option<i32>,
    ) -> Result<Settings, PagerError> {
        use onion_platform::authorization::{APP_MENU, APP_POS};
        let business = self.business(user).await?;
        if !(user.has_app_permission(APP_POS, "pos:orders:create")
            && user.has_any_app_scope(APP_POS)
            || user.has_app_permission(APP_MENU, "menu:menus:edit"))
        {
            return Err(PagerError::Forbidden);
        }
        let mut settings = self.venues.settings(business).await?;
        settings.set_busy(extra, duration, chrono::Utc::now().naive_utc())?;
        self.venues.save_settings(business, &settings).await?;
        Ok(settings)
    }
    pub fn new(venues: Arc<dyn Venues>, tenant: Arc<dyn TenantResolver>, push_key: String) -> Self {
        Self {
            venues,
            tenant,
            push_key,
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
