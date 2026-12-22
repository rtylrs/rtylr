use std::collections::{HashMap, HashSet};

use onion_platform::auth::AuthUser;
use onion_platform::authorization::{resolve, EffectiveAccess};

use super::IdentityService;

impl IdentityService {
    /// `effective_access` for many people of one business in a fixed number of
    /// statements, read fresh every time. People it would refuse are missing.
    pub async fn effective_access_for(
        &self,
        business_id: i64,
        user_ids: &[i64],
    ) -> Result<HashMap<i64, EffectiveAccess>, String> {
        let snapshots = self
            .repository
            .get_authorization_snapshots(business_id, user_ids)
            .await?;
        Ok(snapshots
            .into_iter()
            .map(|(user_id, snapshot)| (user_id, resolve(snapshot)))
            .collect())
    }

    /// The candidates `allowed` accepts, once each and in the order given. If
    /// their access cannot be read, nobody is returned.
    pub async fn allowed_users(
        &self,
        business_id: i64,
        candidates: &[i64],
        allowed: impl Fn(&AuthUser) -> bool,
    ) -> Result<Vec<i64>, String> {
        let mut access = self.effective_access_for(business_id, candidates).await?;
        let mut seen = HashSet::new();
        Ok(candidates
            .iter()
            .copied()
            .filter(|user_id| {
                seen.insert(*user_id)
                    && access.remove(user_id).is_some_and(|access| {
                        allowed(&AuthUser {
                            user_id: *user_id,
                            business_id,
                            effective_access: Some(access),
                            ..Default::default()
                        })
                    })
            })
            .collect())
    }
}
