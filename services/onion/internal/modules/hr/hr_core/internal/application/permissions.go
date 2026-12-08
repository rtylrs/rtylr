package application

import (
	"context"
	"errors"

	"github.com/voxire/onion/internal/modules/hr/hr_core/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/logger"
)

// Role permission keys seeded by SeedDefaultRoles and stored on hr_roles.
const (
	permissionManageEmployees = "manage_employees"
	permissionManagePayroll   = "manage_payroll"
	permissionManageRoles     = "manage_roles"
	permissionViewDirectory   = "view_directory"
)

func dashPermissionForHRKey(key string) (string, bool) {
	switch key {
	case permissionManageEmployees:
		return "hr:employees:manage", true
	case permissionManageRoles:
		return "hr:roles:manage", true
	case permissionManagePayroll:
		return "hr:payroll:manage", true
	case permissionViewDirectory:
		return "hr:employees:view", true
	default:
		return "", false
	}
}

func hasDashHRPermission(ctx context.Context, keys ...string) bool {
	device := authPkg.DeviceCtx(ctx)
	if device.User == nil || !authPkg.HasAnyAppScope(device.User, authorization.AppHR) {
		return false
	}
	for _, key := range keys {
		dashPerm, ok := dashPermissionForHRKey(key)
		if ok && authPkg.HasAppPermission(device.User, authorization.AppHR, dashPerm) {
			return true
		}
	}
	return false
}

// permissionResolver resolves which hr_employees row belongs to the calling
// platform user and checks that employee's role permissions. *Service satisfies
// it; tests supply a fake so the gating rules can be exercised without a
// database.
type permissionResolver interface {
	GetEmployeeIDByUserID(ctx context.Context, ownerID, userID int64) (int64, error)
	HasPermission(ctx context.Context, ownerID, employeeID int64, permissionKey string) (bool, error)
}

// hasAnyPermission reports whether the calling user holds at least one of the
// given keys via their Dash HR app role or their HR-internal employee role.
// Dash permissions take precedence so a Dash HR Admin/Manager is never blocked
// by a missing hr_employees row or a default Employee internal role.
//
// It fails closed. A caller with neither a matching Dash HR permission nor a
// matching employee role is denied, as is any caller whose lookups error.
func hasAnyPermission(
	ctx context.Context,
	resolver permissionResolver,
	ownerID, callerUserID int64,
	keys ...string,
) bool {
	if callerUserID <= 0 {
		return false
	}
	if hasDashHRPermission(ctx, keys...) {
		return true
	}

	employeeID, err := resolver.GetEmployeeIDByUserID(ctx, ownerID, callerUserID)
	if err != nil {
		if !errors.Is(err, domain.ErrEmployeeNotFound) {
			logger.Ctx(ctx).Warn("failed to resolve caller employee row for permission check",
				logger.Any("owner_id", ownerID), logger.Any("user_id", callerUserID), logger.Error(err))
		}
		return false
	}

	for _, key := range keys {
		allowed, permErr := resolver.HasPermission(ctx, ownerID, employeeID, key)
		if permErr != nil {
			logger.Ctx(ctx).Warn("failed to check role permission",
				logger.Any("owner_id", ownerID), logger.Any("employee_id", employeeID),
				logger.Any("permission_key", key), logger.Error(permErr))
			return false
		}
		if allowed {
			return true
		}
	}
	return false
}
