package http

import (
	"net/http"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

func TestSelfServiceAttendanceAndMyProfileOpenToEveryHRRole(t *testing.T) {
	callers := []struct {
		name         string
		user         *authPkg.AuthUser
		hasHRApp     bool
		viewRoster   bool
		manageRoster bool
	}{
		{"owner", hrUser(true, false), true, true, true},
		{"dash admin", hrUser(false, true), true, true, true},
		{"hr admin", hrUser(false, false, "hr:employees:view", "hr:employees:manage"), true, true, true},
		{"employee with view", hrUser(false, false, "hr:employees:view"), true, true, false},
		{"hr member without employees view", hrUser(false, false, "hr:time_off:request"), true, false, false},
		{
			name: "non-hr member",
			user: &authPkg.AuthUser{
				UserID:     8,
				BusinessID: 9,
				EffectiveAccess: &authorization.EffectiveAccess{
					BusinessID: 9,
					Apps: []authorization.EffectiveAppAccess{{
						AppID:       authorization.AppERP,
						Licensed:    true,
						HasAccess:   true,
						Permissions: []string{"erp:inventory:view"},
					}},
				},
			},
			hasHRApp:     false,
			viewRoster:   false,
			manageRoster: false,
		},
	}

	selfService := []struct{ method, path string }{
		{http.MethodGet, "/hr/locations"},
		{http.MethodGet, "/hr/attendance"},
		{http.MethodGet, "/hr/attendance/v1/attendance"},
		{http.MethodPost, "/hr/attendance/v1/attendance/clock-in"},
		{http.MethodPost, "/hr/attendance/v1/attendance/clock-out"},
		{http.MethodGet, "/hr/employees/me"},
		{http.MethodPut, "/hr/employees/me/pin"},
	}

	rosterReads := []struct{ method, path string }{
		{http.MethodGet, "/hr/employees"},
		{http.MethodGet, "/hr/employees/12"},
		{http.MethodGet, "/hr/employees/me/extra"},
		{http.MethodGet, "/hr/attendance/v1/attendance/12"},
	}

	rosterWrites := []struct{ method, path string }{
		{http.MethodPost, "/hr/employees"},
		{http.MethodDelete, "/hr/employees/me"},
		{http.MethodPost, "/hr/attendance/v1/attendance"},
	}

	allowed := func(user *authPkg.AuthUser, method, path string) bool {
		if appID, isApp := appForPath(path); isApp && !authPkg.HasAppAccess(user, appID) {
			return false
		}
		return allowedByFeaturePolicy(user, method, path)
	}

	for _, caller := range callers {
		t.Run(caller.name, func(t *testing.T) {
			for _, route := range selfService {
				if got := allowed(caller.user, route.method, route.path); got != caller.hasHRApp {
					t.Fatalf("%s %s allowed = %t, want %t", route.method, route.path, got, caller.hasHRApp)
				}
			}
			for _, route := range rosterReads {
				if got := allowed(caller.user, route.method, route.path); got != caller.viewRoster {
					t.Fatalf("%s %s allowed = %t, want %t", route.method, route.path, got, caller.viewRoster)
				}
			}
			for _, route := range rosterWrites {
				if got := allowed(caller.user, route.method, route.path); got != caller.manageRoster {
					t.Fatalf("%s %s allowed = %t, want %t", route.method, route.path, got, caller.manageRoster)
				}
			}
		})
	}
}
