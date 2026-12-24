pub mod flags;

use crate::{domain::Filter, infrastructure::Logs};
use onion_platform::{
    auth::{has_scoped_app_permission, AuthUser},
    authorization::APP_POS,
    tenant::TenantResolver,
};
use onion_pos_orders::application::{resume::Gate, Orders};
use std::sync::Arc;

pub struct History {
    pub tenant: Arc<dyn TenantResolver>,
    pub orders: Orders,
    pub gate: Arc<Gate>,
    pub logs: Logs,
}
#[cfg(test)]
mod tests {
    use super::*;
    use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
    #[test]
    fn location_history_does_not_grant_business_or_other_location_reads() {
        let mut app = EffectiveAppAccess {
            app_id: APP_POS.into(),
            licensed: true,
            has_access: true,
            ..Default::default()
        };
        for (permission, id) in [("pos:history:view", "2"), ("pos:register:use", "3")] {
            app.permissions.push(permission.into());
            app.permission_scopes.insert(
                permission.into(),
                vec![Scope {
                    scope_type: "pos_location".into(),
                    id: id.into(),
                }],
            );
        }
        let actor = AuthUser {
            user_id: 17,
            effective_access: Some(EffectiveAccess {
                apps: vec![app],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut f = Filter::parse(
            voxie_contracts::contracts::pos::audit::v1::types::ListAuditRequest {
                from: "2026-01-01T00:00:00Z".into(),
                to: "2026-02-01T00:00:00Z".into(),
                employee_id: 29,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(scope(&actor, &mut f), None);
        f.req.location_id = 1;
        assert_eq!(scope(&actor, &mut f), None);
        f.req.location_id = 2;
        assert_eq!(scope(&actor, &mut f), Some("location"));
        assert_eq!(f.req.employee_id, 29);
        f.req.location_id = 3;
        assert_eq!(scope(&actor, &mut f), Some("own"));
        assert_eq!(f.req.employee_id, 17);
    }
}
pub fn scope(actor: &AuthUser, f: &mut Filter) -> Option<&'static str> {
    let location = f.req.location_id;
    let permission = "pos:history:view";
    if location <= 0 {
        let access = actor.effective_access.as_ref()?;
        let wide = access.is_owner
            || access.is_admin
            || access.apps.iter().any(|a| {
                a.app_id == APP_POS
                    && a.licensed
                    && a.has_access
                    && a.permission_scopes
                        .get(permission)
                        .is_some_and(|s| s.is_empty())
            });
        return (wide && actor.has_app_permission(APP_POS, permission)).then_some("business");
    }
    let allowed =
        |p| has_scoped_app_permission(actor, APP_POS, p, "pos_location", &location.to_string());
    if allowed(permission) {
        return Some("location");
    }
    if actor.user_id > 0 && allowed("pos:register:use") {
        f.own(actor.user_id, chrono::Utc::now().naive_utc());
        return Some("own");
    }
    None
}
