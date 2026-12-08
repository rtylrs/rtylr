package api

import (
	"context"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

// PermissionProvider is the small portion of hr_core needed to decide whether
// a payroll response may include compensation fields.
type PermissionProvider interface {
	GetEmployeeIDByUserID(ctx context.Context, businessID, userID int64) (int64, error)
	HasPermission(ctx context.Context, businessID, employeeID int64, permissionKey string) (bool, error)
}

var compensationPermissionKeys = []string{"manage_employees", "manage_payroll"}

// canViewCompensation fails closed when the caller cannot be resolved or the
// permission store is unavailable. Dash payroll / sensitive-view holders pass
// directly without requiring an HR-internal employee role.
func canViewCompensation(
	ctx context.Context,
	permissions PermissionProvider,
	businessID, userID int64,
) bool {
	if userID <= 0 {
		return false
	}
	device := authPkg.DeviceCtx(ctx)
	if device.User != nil && authPkg.HasAnyAppScope(device.User, authorization.AppHR) &&
		(authPkg.HasAppPermission(device.User, authorization.AppHR, "hr:payroll:view") ||
			authPkg.HasAppPermission(device.User, authorization.AppHR, "hr:payroll:manage") ||
			authPkg.HasAppPermission(device.User, authorization.AppHR, "hr:employees:sensitive_view")) {
		return true
	}
	if permissions == nil {
		return false
	}

	employeeID, err := permissions.GetEmployeeIDByUserID(ctx, businessID, userID)
	if err != nil || employeeID <= 0 {
		return false
	}

	for _, permissionKey := range compensationPermissionKeys {
		allowed, err := permissions.HasPermission(ctx, businessID, employeeID, permissionKey)
		if err != nil {
			return false
		}
		if allowed {
			return true
		}
	}
	return false
}
