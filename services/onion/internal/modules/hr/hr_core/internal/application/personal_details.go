package application

import (
	"context"

	"github.com/voxire/onion/internal/modules/hr/hr_core/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
)

// canViewPersonalDetails reports whether the caller works with the contact
// details and HR notes of other employees.
func canViewPersonalDetails(ctx context.Context) bool {
	return hasHRAppPermission(ctx, "hr:employees:manage") || hasHRAppPermission(ctx, "hr:employees:sensitive_view")
}

func hasHRAppPermission(ctx context.Context, permission string) bool {
	user := authPkg.DeviceCtx(ctx).User
	return user != nil && authPkg.HasAnyAppScope(user, authorization.AppHR) &&
		authPkg.HasAppPermission(user, authorization.AppHR, permission)
}

// maskPersonalDetails returns a copy of the record without what the caller has
// no use for. Everybody reads their own contact details. Nobody reads the notes
// on their own record: HR writes those about them. Like maskCompensation it
// never touches the caller's record, so cached records stay intact.
func maskPersonalDetails(e domain.EmployeeRecord, viewerUserID int64, canViewAll bool) domain.EmployeeRecord {
	own := isOwnRecord(e, viewerUserID)
	if !canViewAll && !own {
		e.Address = ""
		e.EmergencyContactName = ""
		e.EmergencyContactPhone = ""
	}
	if !canViewAll || own {
		e.Notes = ""
	}
	return e
}

// keepWithheldFields fills a full-row save with the stored value of every field
// the caller was never sent. Their form cannot hold those values, so a blank
// there means "not shown to me" and not "clear it".
func keepWithheldFields(ctx context.Context, incoming, stored domain.EmployeeRecord, callerUserID int64) domain.EmployeeRecord {
	if !hasHRAppPermission(ctx, "hr:employees:sensitive_view") {
		incoming.SalaryCents = stored.SalaryCents
		incoming.HourlyRateCents = stored.HourlyRateCents
		incoming.OvertimeRateCents = stored.OvertimeRateCents
	}
	own := isOwnRecord(stored, callerUserID)
	if !canViewPersonalDetails(ctx) {
		if !own {
			incoming.Address = stored.Address
			incoming.EmergencyContactName = stored.EmergencyContactName
			incoming.EmergencyContactPhone = stored.EmergencyContactPhone
		}
		incoming.Notes = stored.Notes
	}
	if own {
		incoming.Notes = stored.Notes
	}
	return incoming
}
