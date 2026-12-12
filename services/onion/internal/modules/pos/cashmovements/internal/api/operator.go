package api

import (
	"context"
	"errors"
	"net/http"
	"time"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
)

// EmployeeAccess loads a business member's current access, so a Register
// entry can be checked against the PIN employee and not the device account.
// Organization's team service provides it.
type EmployeeAccess interface {
	GetEffectiveAccess(ctx context.Context, businessID, userID int64) (*authorization.EffectiveAccess, error)
	GetProvisioningStatusForBusiness(ctx context.Context, businessID, userID int64) (*authorization.ProvisioningStatus, error)
}

// registerActor is who a Register entry names: the employee who made it, the
// account that sent it, and the employee's roster row when a PIN token named
// them.
type registerActor struct {
	EmployeeID int64
	RecorderID int64
	PosUserID  *int64
}

// resolveRegisterActor decides who recorded an entry. With an operator token
// the entry names the PIN employee and their own permission is checked; the
// token must come from this business, this device account and this location.
// Without one the entry names the device account, which must hold the
// permission itself; that path closes once every till sends a token.
func (a *CashAPI) resolveRegisterActor(ctx context.Context, device *authPkg.AuthUser, businessID, locationID int64, rawToken string, occurredAt *time.Time) (registerActor, error) {
	if rawToken == "" {
		if !authPkg.HasAppPermission(device, authorization.AppPOS, registerPermission) || !authPkg.HasAnyAppScope(device, authorization.AppPOS) {
			return registerActor{}, onekiterrors.PermissionDenied()
		}
		return registerActor{EmployeeID: device.UserID, RecorderID: device.UserID}, nil
	}

	if a.Operator == nil || a.Access == nil {
		return registerActor{}, onekiterrors.New(http.StatusUnauthorized, "PIN sign-in is not accepted here")
	}
	var when time.Time
	if occurredAt != nil {
		when = *occurredAt
	}
	identity, verifyErr := a.Operator.Verify(rawToken, when)
	if errors.Is(verifyErr, posoperator.ErrExpired) {
		return registerActor{}, onekiterrors.New(http.StatusUnauthorized, "PIN sign-in has expired: enter your PIN again")
	}
	// A token from another business or another device account is refused like
	// a forged one, so the response says nothing about whose it was.
	if verifyErr != nil || identity.BusinessID != businessID || identity.DeviceUserID != device.UserID {
		return registerActor{}, onekiterrors.New(http.StatusUnauthorized, "Invalid PIN sign-in")
	}
	if identity.LocationID != locationID {
		return registerActor{}, onekiterrors.New(http.StatusForbidden, "PIN sign-in is for another location")
	}

	employee, accessErr := a.employeeAuthUser(ctx, businessID, identity.UserID)
	if accessErr != nil {
		logger.Ctx(ctx).Warn("pos_cash could not load the PIN employee's access",
			logger.Any("business_id", businessID),
			logger.Any("pos_user_id", identity.POSUserID),
			logger.Error(accessErr),
		)
		return registerActor{}, onekiterrors.PermissionDenied()
	}
	if !authPkg.HasAppPermission(employee, authorization.AppPOS, registerPermission) || !authPkg.HasAnyAppScope(employee, authorization.AppPOS) {
		return registerActor{}, onekiterrors.PermissionDenied()
	}
	posUserID := identity.POSUserID
	return registerActor{EmployeeID: identity.UserID, RecorderID: device.UserID, PosUserID: &posUserID}, nil
}

// employeeAuthUser builds the employee's access as the auth middleware would
// for their own request, so the same permission helpers apply to both.
func (a *CashAPI) employeeAuthUser(ctx context.Context, businessID, userID int64) (*authPkg.AuthUser, error) {
	access, err := a.Access.GetEffectiveAccess(ctx, businessID, userID)
	if err != nil {
		return nil, err
	}
	status, err := a.Access.GetProvisioningStatusForBusiness(ctx, businessID, userID)
	if err != nil {
		return nil, err
	}
	return &authPkg.AuthUser{UserID: userID, BusinessID: businessID, EffectiveAccess: access, ProvisioningStatus: status}, nil
}
