package http

import (
	"net/http"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

func hrUser(owner, admin bool, permissions ...string) *authPkg.AuthUser {
	return &authPkg.AuthUser{
		UserID:     7,
		BusinessID: 9,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: 9,
			IsOwner:    owner,
			IsAdmin:    admin,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppHR,
				Licensed:    true,
				HasAccess:   true,
				Permissions: permissions,
			}},
		},
	}
}

// allowedByFeaturePolicy mirrors the middleware: an unmapped route falls
// through to its handler, a mapped one needs the mapped permission.
func allowedByFeaturePolicy(user *authPkg.AuthUser, method, path string) bool {
	appID, permission, mapped := featurePermissionForRequest(method, path)
	return !mapped || hasFeaturePermission(user, appID, permission)
}

func TestMyScheduleIsOpenToEveryHRRoleButRosterStaysManaged(t *testing.T) {
	callers := []struct {
		name        string
		user        *authPkg.AuthUser
		manageShift bool
	}{
		{"owner", hrUser(true, false), true},
		{"hr admin", hrUser(false, false, "hr:employees:view", "hr:employees:manage", "hr:schedules:manage", "hr:time_off:approve"), true},
		{"manager", hrUser(false, false, "hr:employees:view", "hr:schedules:manage", "hr:time_off:approve"), true},
		{"employee", hrUser(false, false, "hr:employees:view"), false},
	}
	managed := []struct{ method, path string }{
		{http.MethodGet, "/hr/shifts"},
		{http.MethodGet, "/hr/shifts/roster"},
		{http.MethodGet, "/hr/shift/v1/shifts"},
		{http.MethodPost, "/hr/shifts"},
		{http.MethodGet, "/hr/schedule"},
		{http.MethodPost, "/hr/shifts/my-schedule"},
		{http.MethodGet, "/hr/shifts/my-schedule/12"},
	}
	for _, caller := range callers {
		t.Run(caller.name, func(t *testing.T) {
			if !allowedByFeaturePolicy(caller.user, http.MethodGet, "/hr/shifts/my-schedule") {
				t.Fatalf("GET /hr/shifts/my-schedule refused")
			}
			for _, route := range managed {
				if got := allowedByFeaturePolicy(caller.user, route.method, route.path); got != caller.manageShift {
					t.Fatalf("%s %s allowed = %t, want %t", route.method, route.path, got, caller.manageShift)
				}
			}
		})
	}
}
