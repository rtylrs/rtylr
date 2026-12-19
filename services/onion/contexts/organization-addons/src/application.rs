use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Addon, AddonError, BusinessAddon};

const HIDDEN_CATALOG_ADDONS: &[&str] = &["ai_chat"];

#[async_trait]
pub trait AddonRepository: Send + Sync {
    async fn list_all(&self) -> Result<Vec<Addon>, AddonError>;
    async fn list_for_business(&self, business_id: i64) -> Result<Vec<BusinessAddon>, AddonError>;
    async fn has_active_grant(&self, business_id: i64, addon_id: &str) -> Result<bool, AddonError>;
    async fn enable(&self, business_id: i64, addon_id: &str) -> Result<(), AddonError>;
    async fn disable(&self, business_id: i64, addon_id: &str) -> Result<(), AddonError>;
}

pub struct AddonsService {
    repository: Arc<dyn AddonRepository>,
}

impl AddonsService {
    pub fn new(repository: Arc<dyn AddonRepository>) -> Self {
        Self { repository }
    }

    fn is_visible_catalog_addon(addon_id: &str) -> bool {
        !HIDDEN_CATALOG_ADDONS.contains(&addon_id)
    }

    pub async fn list_all(&self) -> Result<Vec<Addon>, AddonError> {
        let addons = self.repository.list_all().await?;
        Ok(addons
            .into_iter()
            .filter(|addon| Self::is_visible_catalog_addon(&addon.id))
            .collect())
    }

    pub async fn list_for_business(
        &self,
        business_id: i64,
    ) -> Result<Vec<BusinessAddon>, AddonError> {
        let all = self.repository.list_all().await?;
        let enabled = self.repository.list_for_business(business_id).await?;
        let enabled_map: HashMap<String, BusinessAddon> = enabled
            .into_iter()
            .map(|addon| (addon.addon_id.clone(), addon))
            .collect();
        let mut result = Vec::with_capacity(all.len());
        for addon in all {
            if let Some(existing) = enabled_map.get(&addon.id) {
                result.push(existing.clone());
            } else {
                result.push(BusinessAddon {
                    addon_id: addon.id,
                    name: addon.name,
                    description: addon.description,
                    icon: addon.icon,
                    price_cents: addon.price_cents,
                    is_free: addon.is_free,
                    is_enabled: false,
                    enabled_at: None,
                    disabled_at: None,
                });
            }
        }
        Ok(result
            .into_iter()
            .filter(|addon| Self::is_visible_catalog_addon(&addon.addon_id))
            .collect())
    }

    pub async fn enable(&self, business_id: i64, addon_id: &str) -> Result<(), AddonError> {
        let addons = self.repository.list_all().await?;
        let requested = addons
            .iter()
            .find(|addon| addon.id == addon_id && Self::is_visible_catalog_addon(&addon.id));
        let Some(requested) = requested else {
            return Err(AddonError::NotFound);
        };
        if !requested.is_free || requested.price_cents > 0 {
            if !self
                .repository
                .has_active_grant(business_id, addon_id)
                .await?
            {
                return Err(AddonError::NotEntitled);
            }
        }
        self.repository.enable(business_id, addon_id).await
    }

    pub async fn disable(&self, business_id: i64, addon_id: &str) -> Result<(), AddonError> {
        self.repository.disable(business_id, addon_id).await
    }

    pub async fn is_enabled(&self, business_id: i64, addon_id: &str) -> bool {
        let Ok(addons) = self.list_for_business(business_id).await else {
            return false;
        };
        addons
            .iter()
            .any(|addon| addon.addon_id == addon_id && addon.is_enabled)
    }
}
