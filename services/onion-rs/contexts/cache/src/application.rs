use std::sync::Arc;

use crate::domain::{resolve_group_patterns, InvalidationError};

use onion_platform::backplane::Backplane;

#[derive(Clone)]
pub struct CacheService {
    invalidator: Arc<Backplane>,
}

impl CacheService {
    pub fn new(invalidator: Arc<Backplane>) -> Self {
        Self { invalidator }
    }

    pub async fn invalidate_group(
        &self,
        raw_type: &str,
        ids: &[String],
    ) -> Result<(), InvalidationError> {
        let patterns = resolve_group_patterns(raw_type, ids)?;
        self.invalidator.invalidate(&patterns).await;
        Ok(())
    }
}
