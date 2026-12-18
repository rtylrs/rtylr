package application

import (
	"context"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

func TestCallerHasManageSchedules_DashPermissionDecides(t *testing.T) {
	svc := &Service{}

	adminCtx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:     10,
		BusinessID: 1,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID:       authorization.AppHR,
			Licensed:    true,
			HasAccess:   true,
			Permissions: []string{"hr:schedules:manage"},
		}}},
	})
	allowed, err := svc.callerHasManageSchedules(adminCtx, 1, 10)
	if err != nil || !allowed {
		t.Fatalf("expected Dash hr:schedules:manage to be allowed without employee row, got allowed=%v err=%v", allowed, err)
	}

	employeeCtx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:     11,
		BusinessID: 1,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID:       authorization.AppHR,
			Licensed:    true,
			HasAccess:   true,
			Permissions: []string{"hr:employees:view"},
		}}},
	})
	allowed, err = svc.callerHasManageSchedules(employeeCtx, 1, 11)
	if err != nil || allowed {
		t.Fatalf("expected plain employee to be denied, got allowed=%v err=%v", allowed, err)
	}
}
