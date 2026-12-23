use super::{
    AuthUser,
    PosLocationScope::{BusinessWide, Restricted},
};
use crate::authorization::{EffectiveAccess, EffectiveAppAccess, Scope, APP_POS};

const CASH: &str = "pos:cash:view";
const ORDERS: &str = "pos:orders:view";

fn location(id: &str) -> Scope {
    Scope {
        scope_type: "pos_location".into(),
        id: id.into(),
    }
}

fn member(scopes: Vec<Scope>) -> AuthUser {
    let app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        permissions: vec![CASH.into(), ORDERS.into()],
        permission_scopes: [(CASH.into(), scopes), (ORDERS.into(), vec![location("9")])].into(),
        ..Default::default()
    };
    AuthUser {
        effective_access: Some(EffectiveAccess {
            apps: vec![app],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn scope_only_includes_canonical_locations_for_the_requested_permission() {
    let user = member(vec![
        location("4"),
        location("0"),
        location("-1"),
        location("09"),
        location("+2"),
        location(" 3"),
        location("9223372036854775808"),
        Scope {
            scope_type: "department".into(),
            id: "5".into(),
        },
        location("7"),
    ]);
    assert_eq!(user.pos_location_scope(CASH), Some(Restricted(vec![4, 7])));
    assert_eq!(user.pos_location_scope(ORDERS), Some(Restricted(vec![9])));
}

#[test]
fn empty_restrictions_never_become_a_business_grant() {
    let mut user = member(vec![location("invalid")]);
    assert_eq!(user.pos_location_scope(CASH), Some(Restricted(vec![])));
    user.effective_access.as_mut().unwrap().apps[0]
        .permission_scopes
        .remove(CASH);
    assert_eq!(user.pos_location_scope(CASH), Some(Restricted(vec![])));
    user.effective_access.as_mut().unwrap().apps[0]
        .permissions
        .retain(|p| p != CASH);
    assert_eq!(user.pos_location_scope(CASH), None);
}

#[test]
fn business_access_requires_an_active_pos_grant() {
    assert_eq!(member(vec![]).pos_location_scope(CASH), Some(BusinessWide));
    for (owner, admin) in [(true, false), (false, true)] {
        let mut user = member(vec![location("4")]);
        let access = user.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        access.apps[0].permissions.clear();
        access.apps[0].permission_scopes.clear();
        assert_eq!(user.pos_location_scope(CASH), Some(BusinessWide));
        user.effective_access.as_mut().unwrap().apps[0].licensed = false;
        assert_eq!(user.pos_location_scope(CASH), None);
    }
}

#[test]
fn a_scope_without_its_permission_cannot_grant_access() {
    let mut user = member(vec![location("4")]);
    user.effective_access.as_mut().unwrap().apps[0].has_access = false;
    assert_eq!(user.pos_location_scope(CASH), None);
    let app = &mut user.effective_access.as_mut().unwrap().apps[0];
    app.has_access = true;
    app.permissions.clear();
    assert_eq!(user.pos_location_scope(CASH), None);
    assert_eq!(AuthUser::default().pos_location_scope(CASH), None);
}

#[test]
fn suspended_provisioning_blocks_even_business_access() {
    use crate::authorization::{ProvisioningState, ProvisioningStatus};
    let mut user = member(vec![]);
    user.provisioning_status = Some(ProvisioningStatus {
        mode: String::new(),
        state: ProvisioningState::Suspended,
        email_verified: true,
        password_change_required: false,
        mfa_required: false,
        mfa_enrolled: false,
        mfa_verified: false,
        recovery_available: false,
    });
    assert_eq!(user.pos_location_scope(CASH), None);
}

#[test]
fn revoking_the_pos_license_blocks_a_members_existing_location_grant() {
    let mut user = member(vec![location("4")]);
    assert_eq!(user.pos_location_scope(CASH), Some(Restricted(vec![4])));

    user.effective_access.as_mut().unwrap().apps[0].licensed = false;
    assert_eq!(user.pos_location_scope(CASH), None);
}

#[test]
fn only_owners_admins_and_staff_managers_run_every_till() {
    let cashier = member(vec![]);
    assert!(!cashier.runs_every_pos_location());
    let manager = |scopes: Vec<Scope>| {
        let mut user = member(vec![]);
        let app = &mut user.effective_access.as_mut().unwrap().apps[0];
        app.permissions.push("pos:employees:manage".into());
        app.permission_scopes
            .insert("pos:employees:manage".into(), scopes);
        user
    };
    assert!(manager(vec![]).runs_every_pos_location());
    assert!(!manager(vec![location("5")]).runs_every_pos_location());
    for (owner, admin) in [(true, false), (false, true)] {
        let mut user = member(vec![]);
        let access = user.effective_access.as_mut().unwrap();
        access.is_owner = owner;
        access.is_admin = admin;
        assert!(user.runs_every_pos_location());
        user.effective_access.as_mut().unwrap().apps[0].licensed = false;
        assert!(!user.runs_every_pos_location());
    }
    assert!(!AuthUser::default().runs_every_pos_location());
}
