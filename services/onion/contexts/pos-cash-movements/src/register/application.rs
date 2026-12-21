use super::{domain, infrastructure, CurrencyAmount, Failure, Input, Register};
use onion_platform::{
    auth::{AuthUser, PosLocationScope},
    authorization::APP_POS,
};
use onion_pos_orders::application::resume::Actor;

pub(super) const CASH_VIEW: &str = "pos:cash:view";

pub(super) fn movement_scope(user: &AuthUser) -> Option<PosLocationScope> {
    match user.pos_location_scope(CASH_VIEW)? {
        PosLocationScope::Restricted(ids) if ids.is_empty() => None,
        scope => Some(scope),
    }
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
        b: i64,
        device: i64,
        input: Input,
        amount: CurrencyAmount,
        policy: SessionLocation,
    ) -> Result<i64, Failure> {
        let mut draft = domain::draft(
            input,
            b,
            device,
            Actor {
                employee: device,
                roster: None,
            },
            amount,
            None,
        )?;
        draft.review_status = "none".into();
        if draft.r#type == "cash_in" {
            draft.approved_by = Some(device)
        }
        let (entry, _) =
            infrastructure::record_with_session_policy(&self.ledger.0, draft, amount, None, policy)
                .await?;
        self.orders
            .backplane
            .invalidate(&[format!("cache:pos_cash_movements:{b}:*")])
            .await;
        Ok(entry.id)
    }
}
