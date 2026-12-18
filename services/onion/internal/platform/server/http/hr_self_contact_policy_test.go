package http

import (
	"context"
	"net/http"
	"net/http/httptest"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

func TestHRSelfContactRouteAllowsAnyBusinessMemberWithoutHRRole(t *testing.T) {
	// A member with no HR app access at all (e.g. POS-only or Work-only member)
	// must be able to reach GET/PUT /hr/staff/v1/staff/me/contact from Settings > Account,
	// while other /hr/staff/v1/* endpoints remain strictly gated behind AppHR + permissions.
	memberWithoutHR := &authPkg.AuthUser{
		UserID:     11,
		BusinessID: 42,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: 42,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppPOS,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"pos:orders:view"},
			}},
		},
	}

	for _, tc := range []struct {
		method string
		path   string
		allow  bool
	}{
		{http.MethodGet, "/hr/staff/v1/staff/me/contact", true},
		{http.MethodPut, "/hr/staff/v1/staff/me/contact", true},
		{http.MethodDelete, "/hr/staff/v1/staff/me/contact", false},
		{http.MethodGet, "/hr/staff/v1/staff/7", false},
		{http.MethodPut, "/hr/staff/v1/staff/7", false},
	} {
		t.Run(tc.method+" "+tc.path, func(t *testing.T) {
			allowed := isSelfServiceAccountPath(tc.method, tc.path)
			if allowed != tc.allow {
				t.Fatalf("isSelfServiceAccountPath(%s, %s) = %v, want %v", tc.method, tc.path, allowed, tc.allow)
			}
			// Mirror the auth middleware gate check directly.
			blocked := false
			if !hasCrossAppReadAccess(tc.method, tc.path, memberWithoutHR) && !isSelfServiceAccountPath(tc.method, tc.path) {
				if appID, isApp := appForPath(tc.path); isApp && !authPkg.HasAppAccess(memberWithoutHR, appID) {
					blocked = true
				} else if appID, perm, isFeat := featurePermissionForRequest(tc.method, tc.path); isFeat && !hasFeaturePermission(memberWithoutHR, appID, perm) {
					blocked = true
				}
			}
			if tc.allow && blocked {
				t.Fatalf("%s %s blocked for non-HR member, want allowed", tc.method, tc.path)
			}
			if !tc.allow && !blocked {
				t.Fatalf("%s %s allowed for non-HR member, want blocked", tc.method, tc.path)
			}
		})
	}

	// Verify anonymous requests are still rejected with 401 by the auth middleware.
	policy := NewRouteAccessPolicy()
	gate := GetAuthMiddlewareFunc(policy, nil)(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		w.WriteHeader(http.StatusOK)
	}))
	for _, method := range []string{http.MethodGet, http.MethodPut} {
		req := httptest.NewRequest(method, "/hr/staff/v1/staff/me/contact", nil).WithContext(context.Background())
		rec := httptest.NewRecorder()
		gate.ServeHTTP(rec, req)
		if rec.Code != http.StatusUnauthorized {
			t.Fatalf("anonymous %s /hr/staff/v1/staff/me/contact = %d, want 401", method, rec.Code)
		}
	}
}
