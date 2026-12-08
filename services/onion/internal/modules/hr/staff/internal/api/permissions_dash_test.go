package api

import (
	"context"
	"errors"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

type stubStaffPermProvider struct {
	directoryEnabled bool
	employeeErr      error
	allowed          bool
}

func (s stubStaffPermProvider) GetEmployeeIDByUserID(context.Context, int64, int64) (int64, error) {
	if s.employeeErr != nil {
		return 0, s.employeeErr
	}
	return 0, errors.New("not found")
}

func (s stubStaffPermProvider) HasPermission(context.Context, int64, int64, string) (bool, error) {
	return s.allowed, nil
}

func (s stubStaffPermProvider) IsDirectoryEnabled(context.Context, int64) (bool, error) {
	return s.directoryEnabled, nil
}

func dashStaffCtx(userID int64, perms ...string) context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:     userID,
		BusinessID: 1,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID:       authorization.AppHR,
			Licensed:    true,
			HasAccess:   true,
			Permissions: perms,
		}}},
	})
}

func TestDashPermissions_StaffDirectoryAndSensitiveDetails(t *testing.T) {
	disabled := stubStaffPermProvider{directoryEnabled: false}
	enabled := stubStaffPermProvider{directoryEnabled: true}

	// Directory stays off by default even for Dash HR Admin.
	if err := checkDirectoryAccess(dashStaffCtx(10, "hr:employees:view", "hr:employees:manage"), disabled, 1, 10); err != errDirectoryDisabled {
		t.Fatalf("expected errDirectoryDisabled when directory off, got %v", err)
	}

	// Once enabled, Dash HR viewer/admin without an hr_employees row is allowed.
	if err := checkDirectoryAccess(dashStaffCtx(10, "hr:employees:view"), enabled, 1, 10); err != nil {
		t.Fatalf("expected directory access for Dash hr:employees:view, got %v", err)
	}

	// Caller without HR permissions and without an hr_employees row is refused.
	if err := checkDirectoryAccess(dashStaffCtx(10), enabled, 1, 10); err != errDirectoryPermissionMissing {
		t.Fatalf("expected errDirectoryPermissionMissing without hr:employees:view, got %v", err)
	}

	// Sensitive details require hr:employees:sensitive_view or hr:payroll:manage.
	if !canViewSensitiveDetails(dashStaffCtx(10, "hr:employees:sensitive_view"), enabled, 1, 10) {
		t.Fatal("expected Dash hr:employees:sensitive_view holder to see sensitive details")
	}
	if canViewSensitiveDetails(dashStaffCtx(10, "hr:employees:view", "hr:employees:manage"), enabled, 1, 10) {
		t.Fatal("expected non-sensitive Dash permissions not to expose salary/address")
	}
}
