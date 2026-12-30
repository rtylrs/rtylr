pub mod flags;

use crate::{
    domain::{Filter, Visibility},
    infrastructure::Logs,
};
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
    use voxie_contracts::contracts::pos::audit::v1::types::ListAuditRequest;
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
        let mut f = Filter::parse(ListAuditRequest {
            from: "2026-01-01T00:00:00Z".into(),
            to: "2026-02-01T00:00:00Z".into(),
            employee_id: 29,
            ..Default::default()
        })
        .unwrap();
        // Without a location: every location they may read all of, and only those.
        assert_eq!(scope(&actor, &mut f), Some(Visibility::Locations(vec![2])));
        f.req.location_id = 1;
        assert_eq!(scope(&actor, &mut f), None);
        f.req.location_id = 2;
        assert_eq!(scope(&actor, &mut f), Some(Visibility::Locations(vec![2])));
        assert_eq!(f.req.employee_id, 29);
        f.req.location_id = 3;
        assert_eq!(
            scope(&actor, &mut f),
            Some(Visibility::Own {
                location: 3,
                employee: 17
            })
        );
        assert_eq!(f.req.employee_id, 17);
    }

    #[test]
    fn leaving_the_location_out_never_widens_what_a_person_reads() {
        let view = "pos:history:view";
        let place = |kind: &str, id: &str| Scope {
            scope_type: kind.into(),
            id: id.into(),
        };
        let person = |permission: &str, scopes: Option<Vec<Scope>>| {
            let mut app = EffectiveAppAccess {
                app_id: APP_POS.into(),
                licensed: true,
                has_access: true,
                permissions: vec![permission.into()],
                ..Default::default()
            };
            if let Some(scopes) = scopes {
                app.permission_scopes.insert(permission.into(), scopes);
            }
            AuthUser {
                user_id: 17,
                effective_access: Some(EffectiveAccess {
                    apps: vec![app],
                    ..Default::default()
                }),
                ..Default::default()
            }
        };
        let reads = |actor: &AuthUser| {
            let mut f = Filter::parse(ListAuditRequest {
                from: "2026-01-01T00:00:00Z".into(),
                to: "2026-02-01T00:00:00Z".into(),
                ..Default::default()
            })
            .unwrap();
            scope(actor, &mut f)
        };
        assert_eq!(
            reads(&person(view, Some(vec![]))),
            Some(Visibility::Business)
        );
        assert_eq!(
            reads(&person(
                view,
                Some(vec![place("pos_location", "2"), place("pos_location", "4")])
            )),
            Some(Visibility::Locations(vec![2, 4]))
        );
        for scopes in [
            None,
            Some(vec![place("flow_project", "2")]),
            Some(vec![place("pos_location", "all")]),
            Some(vec![place("pos_location", "0")]),
        ] {
            assert_eq!(reads(&person(view, scopes)), None);
        }
        assert_eq!(reads(&person("pos:register:use", Some(vec![]))), None);
        let mut unlicensed = person(view, Some(vec![]));
        unlicensed.effective_access.as_mut().unwrap().apps[0].licensed = false;
        assert_eq!(reads(&unlicensed), None);
        unlicensed.effective_access.as_mut().unwrap().is_owner = true;
        assert_eq!(reads(&unlicensed), None);
    }
}
/// What the caller may read, or `None` when they may not read at all.
pub fn scope(actor: &AuthUser, f: &mut Filter) -> Option<Visibility> {
    let location = f.req.location_id;
    let permission = "pos:history:view";
    if location <= 0 {
        return every_readable_location(actor, permission);
    }
    let allowed =
        |p| has_scoped_app_permission(actor, APP_POS, p, "pos_location", &location.to_string());
    if allowed(permission) {
        return Some(Visibility::Locations(vec![location]));
    }
    if actor.user_id > 0 && allowed("pos:register:use") {
        f.own(actor.user_id, chrono::Utc::now().naive_utc());
        return Some(Visibility::Own {
            location,
            employee: actor.user_id,
        });
    }
    None
}

/// Everywhere the caller holds the permission. Nowhere is a refusal, never the
/// whole business.
fn every_readable_location(actor: &AuthUser, permission: &str) -> Option<Visibility> {
    if !actor.has_app_permission(APP_POS, permission) {
        return None;
    }
    let access = actor.effective_access.as_ref()?;
    if access.is_owner || access.is_admin {
        return Some(Visibility::Business);
    }
    let scopes = access
        .apps
        .iter()
        .find(|a| a.app_id == APP_POS && a.licensed && a.has_access)?
        .permission_scopes
        .get(permission)?;
    if scopes.is_empty() {
        return Some(Visibility::Business);
    }
    let locations: Vec<i64> = scopes
        .iter()
        .filter(|scope| scope.scope_type == "pos_location")
        .filter_map(|scope| scope.id.parse().ok())
        .filter(|id| *id > 0)
        .collect();
    (!locations.is_empty()).then_some(Visibility::Locations(locations))
}
