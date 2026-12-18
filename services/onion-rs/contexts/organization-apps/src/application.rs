use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::authorization::EffectiveAccess;

use crate::domain::{available_apps, App};

#[async_trait]
pub trait AppRepository: Send + Sync {
    async fn get_enabled_addons(&self, business_id: i64) -> Result<HashMap<String, bool>, String>;
}

#[async_trait]
pub trait AppsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct AppsService {
    repository: Arc<dyn AppRepository>,
    tenant: Arc<dyn AppsTenantResolver>,
}

impl AppsService {
    pub fn new(repository: Arc<dyn AppRepository>, tenant: Arc<dyn AppsTenantResolver>) -> Self {
        Self { repository, tenant }
    }

    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        if business_id > 0 {
            return Ok(business_id);
        }
        match self.tenant.resolve_business_id(0, user_id).await {
            Ok(id) => Ok(id),
            Err(error) if error == "no business scope" => Ok(0),
            Err(error) => Err(error),
        }
    }

    async fn get_visible_apps(
        &self,
        business_id: i64,
        user_id: i64,
        allowed_apps: Option<&[String]>,
    ) -> Vec<App> {
        let all = available_apps();
        if user_id == 0 {
            return all
                .into_iter()
                .filter(|app| app.addon_gated.is_empty())
                .collect();
        }
        let enabled_addons = self
            .repository
            .get_enabled_addons(business_id)
            .await
            .unwrap_or_default();
        let allowed: HashSet<&str> = allowed_apps
            .map(|apps| apps.iter().map(String::as_str).collect())
            .unwrap_or_default();
        all.into_iter()
            .filter(|app| allowed.contains(app.id.as_str()))
            .map(|mut app| {
                if !app.addon_gated.is_empty() {
                    app.is_enabled = enabled_addons
                        .get(&app.addon_gated)
                        .copied()
                        .unwrap_or(false);
                }
                app
            })
            .collect()
    }

    pub async fn get_visible_apps_for_user(
        &self,
        mut business_id: i64,
        user_id: i64,
        access: Option<&EffectiveAccess>,
    ) -> Result<Vec<App>, String> {
        if user_id == 0 {
            return Ok(self.get_visible_apps(business_id, user_id, None).await);
        }
        if business_id <= 0 {
            if let Some(access) = access {
                business_id = access.business_id;
            }
        }
        let resolved_business_id = self.resolve_business_id(business_id, user_id).await?;
        let allowed_apps: Vec<String> = access
            .map(|access| {
                access
                    .apps
                    .iter()
                    .filter(|app| app.licensed && app.has_access)
                    .map(|app| app.app_id.clone())
                    .collect()
            })
            .unwrap_or_default();
        Ok(self
            .get_visible_apps(resolved_business_id, user_id, Some(&allowed_apps))
            .await)
    }
}
