use std::sync::Arc;

use crate::domain::{resolve_group_patterns, InvalidationError};

/// Outbound port for applying cache invalidations across local and shared
/// caches. The no-op implementation keeps response behavior available before a
/// backing store is attached.
pub trait CacheInvalidator: Send + Sync {
    fn invalidate(&self, patterns: &[String]);
}

#[derive(Debug, Default)]
pub struct NoopCacheInvalidator;

impl CacheInvalidator for NoopCacheInvalidator {
    fn invalidate(&self, _patterns: &[String]) {}
}

#[derive(Clone)]
pub struct CacheService {
    invalidator: Arc<dyn CacheInvalidator>,
}

impl CacheService {
    pub fn new(invalidator: Arc<dyn CacheInvalidator>) -> Self {
        Self { invalidator }
    }

    pub fn invalidate_group(
        &self,
        raw_type: &str,
        ids: &[String],
    ) -> Result<(), InvalidationError> {
        let patterns = resolve_group_patterns(raw_type, ids)?;
        self.invalidator.invalidate(&patterns);
        Ok(())
    }
}
