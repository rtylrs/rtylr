package auth

import (
	"testing"

	"github.com/voxire/onion/internal/platform/authorization"
)

func TestIsBusinessAdminRequiresResolvedBusinessAccess(t *testing.T) {
	for _, tc := range []struct {
		name   string
		access *authorization.EffectiveAccess
		want   bool
	}{
		{name: "owner", access: &authorization.EffectiveAccess{IsOwner: true}, want: true},
		{name: "admin", access: &authorization.EffectiveAccess{IsAdmin: true}, want: true},
		{name: "member", access: &authorization.EffectiveAccess{}, want: false},
		{name: "token role alone", access: nil, want: false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			got := IsBusinessAdmin(&AuthUser{EffectiveAccess: tc.access})
			if got != tc.want {
				t.Fatalf("IsBusinessAdmin() = %t, want %t", got, tc.want)
			}
		})
	}
}

func TestIsConsoleAdminIsSeparateFromBusinessAdmin(t *testing.T) {
	user := &AuthUser{IsConsoleAdmin: true, EffectiveAccess: &authorization.EffectiveAccess{}}
	if !IsConsoleAdmin(user) {
		t.Fatal("console admin token was not recognized")
	}
	if IsBusinessAdmin(user) {
		t.Fatal("console admin must not become a business admin")
	}
}

func TestAppPermissionRequiresLicenseAccessAndPermission(t *testing.T) {
	for _, tc := range []struct {
		name        string
		licensed    bool
		hasAccess   bool
		permissions []string
		want        bool
	}{
		{name: "allowed", licensed: true, hasAccess: true, permissions: []string{"hr:employees:view"}, want: true},
		{name: "missing license", hasAccess: true, permissions: []string{"hr:employees:view"}},
		{name: "missing profile", licensed: true, hasAccess: true},
		{name: "inactive access", licensed: true, permissions: []string{"hr:employees:view"}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			user := &AuthUser{EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
				AppID: authorization.AppHR, Licensed: tc.licensed, HasAccess: tc.hasAccess, Permissions: tc.permissions,
			}}}}
			if got := HasAppPermission(user, authorization.AppHR, "hr:employees:view"); got != tc.want {
				t.Fatalf("HasAppPermission() = %t, want %t", got, tc.want)
			}
		})
	}
}

func TestHasAnyAppScopeAllowsScopedAndBusinessWidePermissionGrants(t *testing.T) {
	user := &AuthUser{EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppFlow, Licensed: true, HasAccess: true,
		PermissionScopes: map[string][]authorization.Scope{
			"flow:tasks:view": {{Type: "flow_project", ID: "1"}},
		},
	}}}}
	if !HasAnyAppScope(user, authorization.AppFlow) {
		t.Fatal("expected a scoped Flow assignment")
	}
	user.EffectiveAccess.Apps[0].PermissionScopes["flow:tasks:view"] = []authorization.Scope{}
	if !HasAnyAppScope(user, authorization.AppFlow) {
		t.Fatal("an empty scope list is a business-wide permission grant")
	}
	user.EffectiveAccess.Apps[0].PermissionScopes = map[string][]authorization.Scope{}
	if HasAnyAppScope(user, authorization.AppFlow) {
		t.Fatal("an app with no permission grants must fail closed")
	}
}

func TestOwnerAndAdminReceiveBusinessWideResourceAccess(t *testing.T) {
	for _, tc := range []struct {
		name         string
		owner, admin bool
	}{
		{name: "owner", owner: true}, {name: "admin", admin: true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			user := &AuthUser{EffectiveAccess: &authorization.EffectiveAccess{
				IsOwner: tc.owner, IsAdmin: tc.admin,
				Apps: []authorization.EffectiveAppAccess{{AppID: authorization.AppFlow, Licensed: true, HasAccess: true}},
			}}
			if !HasAnyAppScope(user, authorization.AppFlow) {
				t.Fatal("privileged member should have business-wide access")
			}
		})
	}
}

func TestHasAnyAppScopeRequiresActiveAppAccess(t *testing.T) {
	user := &AuthUser{EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppHR, Licensed: true, HasAccess: false,
	}}}}
	if HasAnyAppScope(user, authorization.AppHR) {
		t.Fatal("inactive app access must be denied")
	}
}

// A permission scoped to branches allows only those branches. A business-wide
// assignment (an empty list) and owners and admins allow every branch.
func TestHasScopedAppPermissionChecksTheResource(t *testing.T) {
	cashier := func(scopes []authorization.Scope) *AuthUser {
		return &AuthUser{EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppPOS, Licensed: true, HasAccess: true,
			Permissions:      []string{"pos:orders:create"},
			PermissionScopes: map[string][]authorization.Scope{"pos:orders:create": scopes},
		}}}}
	}
	branchA := cashier([]authorization.Scope{{Type: "pos_location", ID: "1"}})
	if !HasScopedAppPermission(branchA, authorization.AppPOS, "pos:orders:create", "pos_location", "1") {
		t.Fatal("a cashier scoped to branch 1 must open at branch 1")
	}
	if HasScopedAppPermission(branchA, authorization.AppPOS, "pos:orders:create", "pos_location", "2") {
		t.Fatal("a cashier scoped to branch 1 must not open at branch 2")
	}
	if HasScopedAppPermission(branchA, authorization.AppPOS, "pos:orders:create", "flow_project", "1") {
		t.Fatal("a scope of another type must not match")
	}
	if !HasScopedAppPermission(cashier([]authorization.Scope{}), authorization.AppPOS, "pos:orders:create", "pos_location", "2") {
		t.Fatal("a business-wide cashier must open at any branch")
	}
	if HasScopedAppPermission(branchA, authorization.AppPOS, "pos:orders:void", "pos_location", "1") {
		t.Fatal("a permission the user lacks must not pass")
	}
	owner := cashier([]authorization.Scope{{Type: "pos_location", ID: "1"}})
	owner.EffectiveAccess.IsOwner = true
	if !HasScopedAppPermission(owner, authorization.AppPOS, "pos:orders:create", "pos_location", "2") {
		t.Fatal("an owner holds every branch")
	}
}

// An account reaches a location through any of its permissions there. It needs
// no particular one, only an active assignment covering the location.
func TestHasAppScopeForChecksTheResourceNotThePermission(t *testing.T) {
	account := func(scopes map[string][]authorization.Scope) *AuthUser {
		return &AuthUser{EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppPOS, Licensed: true, HasAccess: true, PermissionScopes: scopes,
		}}}}
	}
	at := func(id string) []authorization.Scope { return []authorization.Scope{{Type: "pos_location", ID: id}} }
	with := func(change func(*AuthUser)) *AuthUser {
		user := account(map[string][]authorization.Scope{"pos:orders:view": at("1")})
		change(user)
		return user
	}
	for _, tc := range []struct {
		name string
		user *AuthUser
		want bool
	}{
		{"scoped to this location", account(map[string][]authorization.Scope{"pos:orders:view": at("1")}), true},
		{"scoped to another location", account(map[string][]authorization.Scope{"pos:orders:view": at("2")}), false},
		{"one of several permissions reaches it", account(map[string][]authorization.Scope{"pos:orders:view": at("2"), "pos:cash:view": at("1")}), true},
		{"business wide", account(map[string][]authorization.Scope{"pos:orders:view": {}}), true},
		{"a scope of another type", account(map[string][]authorization.Scope{"pos:orders:view": {{Type: "flow_project", ID: "1"}}}), false},
		{"no permission at all", account(nil), false},
		{"owner", &AuthUser{EffectiveAccess: &authorization.EffectiveAccess{IsOwner: true, Apps: account(nil).EffectiveAccess.Apps}}, true},
		{"admin", &AuthUser{EffectiveAccess: &authorization.EffectiveAccess{IsAdmin: true, Apps: account(nil).EffectiveAccess.Apps}}, true},
		{"suspended account", with(func(u *AuthUser) {
			u.ProvisioningStatus = &authorization.ProvisioningStatus{State: authorization.ProvisioningState("suspended")}
		}), false},
		{"app not licensed", with(func(u *AuthUser) { u.EffectiveAccess.Apps[0].Licensed = false }), false},
		{"another app", with(func(u *AuthUser) { u.EffectiveAccess.Apps[0].AppID = authorization.AppFlow }), false},
		{"no resolved access", &AuthUser{}, false},
		{"no user", nil, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if got := HasAppScopeFor(tc.user, authorization.AppPOS, "pos_location", "1"); got != tc.want {
				t.Fatalf("HasAppScopeFor = %t, want %t", got, tc.want)
			}
		})
	}
}

func TestHasBusinessWideAppPermissionRefusesAGrantLimitedToSomeLocations(t *testing.T) {
	user := func(scopes map[string][]authorization.Scope) *AuthUser {
		return &AuthUser{EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID:            authorization.AppPOS,
			Licensed:         true,
			HasAccess:        true,
			Permissions:      []string{"pos:cash:approve"},
			PermissionScopes: scopes,
		}}}}
	}
	if !HasBusinessWideAppPermission(user(map[string][]authorization.Scope{"pos:cash:approve": {}}), authorization.AppPOS, "pos:cash:approve") {
		t.Fatal("a business-wide grant was refused")
	}
	limited := user(map[string][]authorization.Scope{"pos:cash:approve": {{Type: "pos_location", ID: "3"}}})
	if HasBusinessWideAppPermission(limited, authorization.AppPOS, "pos:cash:approve") {
		t.Fatal("a grant for one location was taken as business wide")
	}
	if !HasAppPermission(limited, authorization.AppPOS, "pos:cash:approve") {
		t.Fatal("the limited grant still holds the permission at its location")
	}
	if HasBusinessWideAppPermission(user(map[string][]authorization.Scope{}), authorization.AppPOS, "pos:cash:approve") {
		t.Fatal("a grant with no recorded scope was taken as business wide")
	}
	owner := user(map[string][]authorization.Scope{"pos:cash:approve": {{Type: "pos_location", ID: "3"}}})
	owner.EffectiveAccess.IsOwner = true
	if !HasBusinessWideAppPermission(owner, authorization.AppPOS, "pos:cash:approve") {
		t.Fatal("an owner was refused")
	}
}
