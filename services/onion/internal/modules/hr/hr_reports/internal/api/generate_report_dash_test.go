package api

import (
	"bytes"
	"context"
	"errors"
	"net/http"
	"net/http/httptest"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/tenant"
)

type stubReportScopeResolver struct{}

func (stubReportScopeResolver) ActiveBusinessOwner(context.Context, int64) (int64, error) {
	return 1, nil
}

func (stubReportScopeResolver) UserBusiness(_ context.Context, businessID, _ int64) (int64, error) {
	return businessID, nil
}

type denyingReportPerms struct{}

func (denyingReportPerms) GetEmployeeIDByUserID(context.Context, int64, int64) (int64, error) {
	return 0, errors.New("no employee row")
}

func (denyingReportPerms) HasPermission(context.Context, int64, int64, string) (bool, error) {
	return false, nil
}

func TestGenerateReportHandler_DashHRAdminBypassesInternalRoleGate(t *testing.T) {
	restore := tenant.SetScopeResolver(stubReportScopeResolver{})
	t.Cleanup(restore)
	h := &GenerateReportHandler{Permissions: denyingReportPerms{}}

	makeReq := func(perms ...string) *httptest.ResponseRecorder {
		req := httptest.NewRequest(http.MethodPost, "/hr/reports/generate", bytes.NewBufferString(`{}`))
		device := &authPkg.Device{User: &authPkg.AuthUser{
			UserID:     42,
			BusinessID: 1,
			EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppHR,
				Licensed:    true,
				HasAccess:   true,
				Permissions: perms,
			}}},
		}}
		rr := httptest.NewRecorder()
		h.ServeHTTP(rr, req.WithContext(device.Ctx(req.Context())))
		return rr
	}

	// Plain employee with only hr:employees:view is still refused (403).
	if rr := makeReq("hr:employees:view"); rr.Code != http.StatusForbidden {
		t.Fatalf("plain employee status = %d, want 403", rr.Code)
	}

	// Dash HR Admin / Manager reaches body validation (400) instead of 403.
	if rr := makeReq("hr:employees:manage"); rr.Code != http.StatusBadRequest {
		t.Fatalf("Dash HR Admin status = %d, want 400 (past auth gate)", rr.Code)
	}
}
