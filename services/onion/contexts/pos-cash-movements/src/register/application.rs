use super::{domain, infrastructure, CurrencyAmount, Failure, Input, Register};
use onion_platform::{auth::AuthUser, authorization::APP_POS};
use onion_pos_orders::application::resume::Actor;

pub(super) const CASH_VIEW: &str = "pos:cash:view";

pub(super) enum MovementScope {
    Business,
    Locations(Vec<i64>),
}

pub(super) fn movement_scope(user: &AuthUser) -> Option<MovementScope> {
    if user.has_business_wide_app_permission(APP_POS, CASH_VIEW) {
        return Some(MovementScope::Business);
    }
    if !user.has_app_permission(APP_POS, CASH_VIEW) {
        return None;
    }
    let locations = user
        .effective_access
        .as_ref()?
        .apps
        .iter()
        .filter(|app| app.app_id == APP_POS && app.licensed && app.has_access)
        .filter_map(|app| app.permission_scopes.get(CASH_VIEW))
        .flatten()
        .filter(|scope| scope.scope_type == "pos_location")
        .filter_map(|scope| {
            let id = scope.id.parse::<i64>().ok()?;
            (id > 0 && id.to_string() == scope.id).then_some(id)
        })
        .collect::<Vec<_>>();
    (!locations.is_empty()).then_some(MovementScope::Locations(locations))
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
        let (entry, _) = infrastructure::record(&self.ledger.0, draft, amount, None).await?;
        self.orders
            .backplane
            .invalidate(&[format!("cache:pos_cash_movements:{b}:*")])
            .await;
        Ok(entry.id)
    }
}
