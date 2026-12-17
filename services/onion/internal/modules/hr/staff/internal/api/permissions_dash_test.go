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

func TestStaffListAccessWhileDirectoryIsOff(t *testing.T) {
	inBusiness := func(access authorization.EffectiveAccess) context.Context {
		return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{UserID: 10, BusinessID: 1, EffectiveAccess: &access})
	}
	hr := func(permissions ...string) []authorization.EffectiveAppAccess {
		return []authorization.EffectiveAppAccess{{AppID: authorization.AppHR, Licensed: true, HasAccess: true, Permissions: permissions}}
	}
	off := fakeStaffPermissionProvider{employeeID: 4101, permissions: map[string]bool{"view_directory": true, "manage_employees": true}}

	for name, tc := range map[string]struct {
		access authorization.EffectiveAccess
		want   error
	}{
		"manages employees":         {authorization.EffectiveAccess{BusinessID: 1, Apps: hr("hr:employees:view", "hr:employees:manage")}, nil},
		"owner":                     {authorization.EffectiveAccess{BusinessID: 1, IsOwner: true, Apps: hr()}, nil},
		"only views employees":      {authorization.EffectiveAccess{BusinessID: 1, Apps: hr("hr:employees:view")}, errDirectoryDisabled},
		"only plans shifts":         {authorization.EffectiveAccess{BusinessID: 1, Apps: hr("hr:schedules:manage")}, errDirectoryDisabled},
		"only HR-internal roles":    {authorization.EffectiveAccess{BusinessID: 1, Apps: hr()}, errDirectoryDisabled},
		"manages another business":  {authorization.EffectiveAccess{BusinessID: 2, Apps: hr("hr:employees:manage")}, errDirectoryDisabled},
		"owner without HR":          {authorization.EffectiveAccess{BusinessID: 1, IsOwner: true}, errDirectoryDisabled},
		"the permission in Finance": {authorization.EffectiveAccess{BusinessID: 1, Apps: []authorization.EffectiveAppAccess{{AppID: authorization.AppFinance, Licensed: true, HasAccess: true, Permissions: []string{"hr:employees:manage"}}}}, errDirectoryDisabled},
	} {
		t.Run(name, func(t *testing.T) {
			ctx := inBusiness(tc.access)
			if err := checkStaffListAccess(ctx, off, 1, 10); !errors.Is(err, tc.want) {
				t.Fatalf("staff list = %v, want %v", err, tc.want)
			}
			if err := checkDirectoryAccess(ctx, off, 1, 10); !errors.Is(err, errDirectoryDisabled) {
				t.Fatalf("directory = %v, want it off for everyone", err)
			}
		})
	}

	t.Run("a store error is never a pass", func(t *testing.T) {
		manager := inBusiness(authorization.EffectiveAccess{BusinessID: 1, Apps: hr("hr:employees:manage")})
		err := checkStaffListAccess(manager, fakeStaffPermissionProvider{directoryErr: errors.New("store unavailable")}, 1, 10)
		if err == nil || directoryAccessCode(err) != "" {
			t.Fatalf("got %v, want a server error", err)
		}
	})
}
