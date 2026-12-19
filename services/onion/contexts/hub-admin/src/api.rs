use std::sync::Arc;

use axum::Router;
use onion_platform::backplane::Backplane;
use onion_platform::tenant::TenantResolver;
use sqlx::mysql::MySqlPool;

use crate::config::{ConfigRepository, ConfigService};
use crate::developer::{DeveloperRepository, DeveloperService};
use crate::feature::{FeatureRepository, FeatureService};
use crate::memory::{MemoryRepository, MemoryService};
use crate::permission::{PermissionRepository, PermissionService};
use crate::security::{SecurityRepository, SecurityService};
use crate::team::{TeamRepository, TeamService};

pub struct HubAdmin {
    pub team: Arc<TeamService>,
    pub permission: Arc<PermissionService>,
    pub feature: Arc<FeatureService>,
    pub memory: Arc<MemoryService>,
    pub config: Arc<ConfigService>,
    pub developer: Arc<DeveloperService>,
    pub security: Arc<SecurityService>,
}

impl HubAdmin {
    pub fn new(
        pool: MySqlPool,
        backplane: Arc<Backplane>,
        tenant: Arc<dyn TenantResolver>,
        auth_app_url: String,
    ) -> Self {
        Self {
            team: Arc::new(TeamService::new(
                TeamRepository::new(pool.clone()),
                backplane.clone(),
                tenant.clone(),
                auth_app_url,
            )),
            permission: Arc::new(PermissionService::new(
                PermissionRepository::new(pool.clone()),
                backplane.clone(),
                tenant.clone(),
            )),
            feature: Arc::new(FeatureService::new(
                FeatureRepository::new(pool.clone()),
                backplane.clone(),
                tenant.clone(),
            )),
            memory: Arc::new(MemoryService::new(
                MemoryRepository::new(pool.clone()),
                backplane.clone(),
            )),
            config: Arc::new(ConfigService::new(
                ConfigRepository::new(pool.clone()),
                backplane.clone(),
                tenant.clone(),
            )),
            developer: Arc::new(DeveloperService::new(
                DeveloperRepository::new(pool.clone()),
                backplane.clone(),
                tenant.clone(),
            )),
            security: Arc::new(SecurityService::new(
                SecurityRepository::new(pool),
                backplane,
                tenant,
            )),
        }
    }

    pub fn router(&self) -> Router {
        Router::new()
            .merge(crate::team::router(self.team.clone()))
            .merge(crate::permission::router(self.permission.clone()))
            .merge(crate::feature::router(self.feature.clone()))
            .merge(crate::memory::router(self.memory.clone()))
            .merge(crate::config::router(self.config.clone()))
            .merge(crate::developer::router(self.developer.clone()))
            .merge(crate::security::router(self.security.clone()))
    }
}
