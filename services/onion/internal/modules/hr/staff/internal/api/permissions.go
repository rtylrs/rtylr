package api

import (
	"context"
	"errors"
	"net/http"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

// PermissionProvider is the small portion of hr_core needed to decide whether
// a staff response may include compensation fields, and separately whether
// the business-wide directory may be served at all.
type PermissionProvider interface {
	GetEmployeeIDByUserID(ctx context.Context, businessID, userID int64) (int64, error)
	HasPermission(ctx context.Context, businessID, employeeID int64, permissionKey string) (bool, error)
	IsDirectoryEnabled(ctx context.Context, businessID int64) (bool, error)
}

// permissionViewDirectory mirrors hr_core's own unexported permission key of
// the same name (internal/modules/hr/hr_core/internal/application/permissions.go)
// - the same duplication already used by sensitiveDetailPermissionKeys below,
// since hr_core's permission keys are unexported and only reachable here as
// plain strings through the adapter.
const permissionViewDirectory = "view_directory"

// Stable codes the client uses to tell "an admin turned the directory off"
// apart from "your role can't see it". Both are 403s.
const (
	directoryDisabledCode          = "directory_disabled"
	directoryPermissionMissingCode = "directory_permission_missing"
)

type directoryAccessError struct {
	code    string
	message string
}

func (e *directoryAccessError) Error() string         { return e.message }
func (e *directoryAccessError) HTTPStatusCode() int   { return http.StatusForbidden }
func (e *directoryAccessError) PublicMessage() string { return e.message }
func (e *directoryAccessError) PublicCode() string    { return e.code }

var (
	errDirectoryDisabled = &directoryAccessError{
		code:    directoryDisabledCode,
		message: "The company directory is turned off for this business",
	}
	errDirectoryPermissionMissing = &directoryAccessError{
		code:    directoryPermissionMissingCode,
		message: onekiterrors.PermissionDeniedMessage,
	}
)

// checkDirectoryAccess returns nil when the caller may see the company-wide
// staff directory: the business must have it on, and the caller's role must
// hold view_directory. It fails closed - a caller with no resolvable employee
// row is denied, and a store error is a 500, never a pass.
func checkDirectoryAccess(ctx context.Context, permissions PermissionProvider, businessID, userID int64) error {
	if permissions == nil || userID <= 0 {
		return errDirectoryPermissionMissing
	}

	enabled, err := permissions.IsDirectoryEnabled(ctx, businessID)
	if err != nil {
		return onekiterrors.New(http.StatusInternalServerError, "Failed to check directory access")
	}
	if !enabled {
		return errDirectoryDisabled
	}

	device := authPkg.DeviceCtx(ctx)
	if device.User != nil &&
		authPkg.HasAnyAppScope(device.User, authorization.AppHR) &&
		authPkg.HasAppPermission(device.User, authorization.AppHR, "hr:employees:view") {
		return nil
	}

	employeeID, err := permissions.GetEmployeeIDByUserID(ctx, businessID, userID)
	if err != nil || employeeID <= 0 {
		return errDirectoryPermissionMissing
	}

	allowed, err := permissions.HasPermission(ctx, businessID, employeeID, permissionViewDirectory)
	if err != nil {
		return onekiterrors.New(http.StatusInternalServerError, "Failed to check directory access")
	}
	if !allowed {
		return errDirectoryPermissionMissing
	}
	return nil
}

// checkStaffListAccess is the directory rule with one exception: whoever holds
// hr:employees:manage in the HR app of this business reads the staff list while
// the directory is off, because HR needs its own people to plan a shift. The
// switch exists to keep contact details inside HR, and they stay there. The
// HR-internal roles and ListStaffDirectory keep the plain rule.
func checkStaffListAccess(ctx context.Context, permissions PermissionProvider, businessID, userID int64) error {
	err := checkDirectoryAccess(ctx, permissions, businessID, userID)
	if errors.Is(err, errDirectoryDisabled) && managesEmployeesOf(ctx, businessID) {
		return nil
	}
	return err
}

func managesEmployeesOf(ctx context.Context, businessID int64) bool {
	user := authPkg.DeviceCtx(ctx).User
	return user != nil && user.EffectiveAccess != nil &&
		user.EffectiveAccess.BusinessID == businessID &&
		authPkg.HasAnyAppScope(user, authorization.AppHR) &&
		authPkg.HasAppPermission(user, authorization.AppHR, "hr:employees:manage")
}

// sensitiveDetailPermissionKeys gates every staff field a casual directory
// listing should not hand out by default: compensation (salary/hourly/
// overtime rate) and personal contact detail (home address, emergency
// contact). Both were previously ungated for compensation and unconditional
// for the contact fields - see newStaffPayload.
var sensitiveDetailPermissionKeys = []string{"manage_employees", "manage_payroll"}

// canViewSensitiveDetails fails closed when the caller cannot be resolved or
// the permission store is unavailable. The response builder then emits zero
// values, which the generated contract omits from JSON.
func canViewSensitiveDetails(
	ctx context.Context,
	permissions PermissionProvider,
	businessID, userID int64,
) bool {
	if userID <= 0 {
		return false
	}

	device := authPkg.DeviceCtx(ctx)
	if device.User != nil && authPkg.HasAnyAppScope(device.User, authorization.AppHR) &&
		(authPkg.HasAppPermission(device.User, authorization.AppHR, "hr:employees:sensitive_view") ||
			authPkg.HasAppPermission(device.User, authorization.AppHR, "hr:payroll:manage")) {
		return true
	}

	if permissions == nil {
		return false
	}

	employeeID, err := permissions.GetEmployeeIDByUserID(ctx, businessID, userID)
	if err != nil || employeeID <= 0 {
		return false
	}

	for _, permissionKey := range sensitiveDetailPermissionKeys {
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

// canManageStaff verifies the caller may modify staff records, accepting Dash
// hr:employees:manage (or owner/admin via HasAppPermission) and falling back
// to the HR-internal manage_employees permission.
func canManageStaff(
	ctx context.Context,
	permissions PermissionProvider,
	businessID, userID int64,
) bool {
	if userID <= 0 {
		return false
	}

	device := authPkg.DeviceCtx(ctx)
	if device.User != nil &&
		authPkg.HasAnyAppScope(device.User, authorization.AppHR) &&
		authPkg.HasAppPermission(device.User, authorization.AppHR, "hr:employees:manage") {
		return true
	}

	if permissions == nil {
		return false
	}

	employeeID, err := permissions.GetEmployeeIDByUserID(ctx, businessID, userID)
	if err != nil || employeeID <= 0 {
		return false
	}

	allowed, err := permissions.HasPermission(ctx, businessID, employeeID, "manage_employees")
	if err != nil {
		return false
	}
	return allowed
}
