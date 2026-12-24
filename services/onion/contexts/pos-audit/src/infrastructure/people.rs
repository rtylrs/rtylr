use onion_identity::application::IdentityService;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::{APP_FINANCE, APP_POS};
use onion_platform::tenant::active_users;
use onion_pos_settings::{
    application::ReviewerDirectory,
    domain::{can_review, Reviewer},
};
use sqlx::MySqlPool;
use std::sync::Arc;

pub struct Reviewers {
    pub pool: MySqlPool,
    pub identity: Arc<IdentityService>,
}

/// Holds cash approval through a role given for this location by name.
fn manages(user: &AuthUser, location: i64) -> bool {
    let id = location.to_string();
    let named = |access: &onion_platform::authorization::EffectiveAccess| {
        access.apps.iter().any(|app| {
            app.app_id == APP_POS
                && app
                    .permission_scopes
                    .get("pos:cash:approve")
                    .is_some_and(|scopes| {
                        scopes
                            .iter()
                            .any(|scope| scope.scope_type == "pos_location" && scope.id == id)
                    })
        })
    };
    user.has_app_permission(APP_POS, "pos:cash:approve")
        && user.effective_access.as_ref().is_some_and(named)
}

impl Reviewers {
    /// Who is told about a flag at `location`: the chosen reviewers who may
    /// still review it, otherwise the location's manager, otherwise whoever
    /// can approve expenses. Nobody reviews their own flag.
    pub async fn for_flag(
        &self,
        business: i64,
        location: i64,
        about: i64,
        chosen: &[i64],
    ) -> Result<Vec<i64>, String> {
        let chosen: Vec<i64> = chosen.iter().copied().filter(|id| *id != about).collect();
        let still = self
            .identity
            .allowed_users(business, &chosen, |user| can_review(user, Some(location)))
            .await?;
        if !still.is_empty() {
            return Ok(still);
        }
        let everyone: Vec<i64> = active_users(&self.pool, business)
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|(id, _, _)| id)
            .filter(|id| *id != about)
            .collect();
        let managers = self
            .identity
            .allowed_users(business, &everyone, |user| manages(user, location))
            .await?;
        if !managers.is_empty() {
            return Ok(managers);
        }
        self.identity
            .allowed_users(business, &everyone, |user| {
                user.is_business_admin()
                    || user.has_app_permission(APP_FINANCE, "finance:expenses:approve")
            })
            .await
    }
}

#[async_trait::async_trait]
impl ReviewerDirectory for Reviewers {
    async fn approvers(&self, business_id: i64) -> Result<Vec<Reviewer>, String> {
        let people = active_users(&self.pool, business_id)
            .await
            .map_err(|error| error.to_string())?;
        let ids: Vec<i64> = people.iter().map(|(id, _, _)| *id).collect();
        let allowed: std::collections::HashSet<i64> = self
            .identity
            .allowed_users(business_id, &ids, |user| can_review(user, None))
            .await?
            .into_iter()
            .collect();
        Ok(people
            .into_iter()
            .filter(|(id, _, _)| allowed.contains(id))
            .map(|(user_id, name, email)| Reviewer {
                user_id,
                name: if name.trim().is_empty() { email } else { name },
            })
            .collect())
    }
}
