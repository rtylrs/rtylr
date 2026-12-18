use crate::domain::{PagerError, Venue};
use std::sync::Arc;

#[async_trait::async_trait]
pub trait Venues: Send + Sync {
    async fn active_by_slug(&self, slug: &str) -> Result<Option<Venue>, PagerError>;
}

#[derive(Clone)]
pub struct Pager {
    venues: Arc<dyn Venues>,
}

impl Pager {
    pub fn new(venues: Arc<dyn Venues>) -> Self {
        Self { venues }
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
