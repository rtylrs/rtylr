use super::{domain, infrastructure, CurrencyAmount, Failure, Input, Register};
use onion_platform::{
    auth::{AuthUser, PosLocationScope},
    authorization::APP_POS,
};
use onion_pos_orders::{application::resume::Actor, domain::resume::Refusal};

pub(super) const CASH_VIEW: &str = "pos:cash:view";

pub(super) fn movement_scope(user: &AuthUser) -> Option<PosLocationScope> {
    match user.pos_location_scope(CASH_VIEW)? {
        PosLocationScope::Restricted(ids) if ids.is_empty() => None,
        scope => Some(scope),
    }
}

/// Whether a manager who may approve cash works at the location. A role can
/// cover every location and a PIN outlives a removed Team assignment, so
/// neither says where they work: Team does, each time. Owners, admins and
/// business-wide staff managers approve everywhere.
pub(super) async fn approves_at(
    pool: &sqlx::MySqlPool,
    manager: &AuthUser,
    location: i64,
) -> sqlx::Result<bool> {
    Ok(manager.runs_every_pos_location()
        || onion_pos_access::infrastructure::assigned_at(
            pool,
            manager.business_id,
            manager.user_id,
            location,
        )
        .await?)
}

/// Who a drawer action is recorded under, and which registers they may use.
pub(super) struct Acting {
    pub business: i64,
    pub actor: Actor,
    pub approved_by: Option<i64>,
    pub policy: SessionLocation,
}

pub(super) enum SessionLocation {
    Optional,
    Required,
}

pub(super) fn legacy_access(
    user: &AuthUser,
    branch: i64,
    permissions: &[&str],
) -> Option<SessionLocation> {
    permissions.first()?;
    let mut policy = SessionLocation::Optional;
    for permission in permissions {
        match user.pos_location_scope(permission)? {
            PosLocationScope::BusinessWide => (),
            PosLocationScope::Restricted(ids) if ids.contains(&branch) => {
                policy = SessionLocation::Required
            }
            PosLocationScope::Restricted(_) => return None,
        }
    }
    Some(policy)
}

impl Register {
    pub(super) async fn cash_business(&self, user: &AuthUser, permission: &str) -> Option<i64> {
        if !user.has_app_permission(APP_POS, permission) || !user.has_any_app_scope(APP_POS) {
            return None;
        }
        self.tenant
            .resolve_business_id(user.business_id, user.user_id)
            .await
            .ok()
    }
    pub(super) async fn legacy(
        &self,
        device: i64,
        input: Input,
        amount: CurrencyAmount,
        acting: Acting,
    ) -> Result<i64, Failure> {
        let b = acting.business;
        let mut draft = domain::draft(input, b, device, acting.actor, amount, None)?;
        draft.review_status = "none".into();
        draft.approved_by = acting.approved_by;
        let (entry, _) = infrastructure::record_with_session_policy(
            &self.ledger.0,
            draft,
            amount,
            None,
            acting.policy,
        )
        .await?;
        self.orders
            .backplane
            .invalidate(&[format!("cache:pos_cash_movements:{b}:*")])
            .await;
        Ok(entry.id)
    }

    pub(super) async fn cash_manager(
        &self,
        user: &AuthUser,
        business: i64,
        branch: i64,
        token: &str,
    ) -> Result<(Actor, SessionLocation), Refusal> {
        if token.trim().is_empty() || token.len() > 4096 {
            return Err(Refusal::Invalid);
        }
        let change = super::Change {
            business,
            user,
            id: 0,
            edit: (),
            gate: &self.gate,
            token,
        };
        let (actor, manager) = change
            .identify_when(self.orders.repository.as_ref(), branch, None)
            .await?;
        if actor.roster.is_none()
            || actor.employee != manager.user_id
            || manager.business_id != business
        {
            return Err(Refusal::Denied);
        }
        let policy = legacy_access(&manager, branch, &["pos:cash:approve", CASH_VIEW])
            .ok_or(Refusal::Denied)?;
        match approves_at(&self.ledger.0, &manager, branch).await {
            Ok(true) => Ok((actor, policy)),
            Ok(false) => Err(Refusal::Roster),
            Err(error) => {
                eprintln!("could not read the manager's locations: {error}");
                Err(Refusal::Unchecked)
            }
        }
    }
}
