package posoperator

import (
	"context"
	"errors"
	"net/http"
	"strconv"
	"time"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

// RegisterPermission is "Use the Register": recording any Register entry and
// reading the lists a Register step needs, at one location. Any cashier
// records and a manager reviews afterwards, so no entry type needs approval
// rights at the till. The legacy drop, pickup and approve endpoints keep their
// own permissions until the Register replaces them.
const RegisterPermission = "pos:register:use"

// EmployeeAccess loads a business member's current access, so a request can
// be checked against the PIN employee and not the device account.
// Organization's team service provides it.
type EmployeeAccess interface {
	GetEffectiveAccess(ctx context.Context, businessID, userID int64) (*authorization.EffectiveAccess, error)
	GetProvisioningStatusForBusiness(ctx context.Context, businessID, userID int64) (*authorization.ProvisioningStatus, error)
}

// RosterReader reports whether the POS roster row a PIN token names is still
// active for that employee at that location. The POS users module provides it,
// so deactivating an employee stops their token at once.
type RosterReader func(ctx context.Context, businessID, locationID, userID, posUserID int64) (bool, error)

// Actor is who a Register request acts as: the employee, the account that
// sent it, and the employee's roster row when a PIN token named them.
type Actor struct {
	EmployeeID int64
	RecorderID int64
	PosUserID  *int64
}

// Gate decides whether a POS request may use the Register at a location. A
// nil Gate, or one missing a dependency, refuses every PIN token.
type Gate struct {
	Signer *Signer
	Access EmployeeAccess
	Roster RosterReader
}

// NewGate builds a gate from its three dependencies.
func NewGate(signer *Signer, access EmployeeAccess, roster RosterReader) *Gate {
	return &Gate{Signer: signer, Access: access, Roster: roster}
}

// Authorize resolves who is acting. With a PIN token the request acts as the
// PIN employee and their own permission is checked; the token must come from
// this business, this device account and this location. Without one the
// request acts as the device account, which must hold the permission itself;
// that path closes once every till sends a token. occurredAt is when an entry
// was made, so a queued entry is judged by the token's life at that time; a
// zero value means now.
func (g *Gate) Authorize(ctx context.Context, device *authPkg.AuthUser, businessID, locationID int64, rawToken string, occurredAt time.Time) (Actor, error) {
	if device == nil {
		return Actor{}, onekiterrors.PermissionDenied()
	}
	if rawToken == "" {
		if !CanUseRegisterAt(device, locationID) {
			return Actor{}, onekiterrors.PermissionDenied()
		}
		return Actor{EmployeeID: device.UserID, RecorderID: device.UserID}, nil
	}

	if g == nil || g.Signer == nil || g.Access == nil || g.Roster == nil {
		return Actor{}, onekiterrors.New(http.StatusUnauthorized, "PIN sign-in is not accepted here")
	}
	identity, verifyErr := g.Signer.Verify(rawToken, occurredAt)
	if errors.Is(verifyErr, ErrExpired) {
		return Actor{}, onekiterrors.New(http.StatusUnauthorized, "PIN sign-in has expired: enter your PIN again")
	}
	// A token from another business or another device account is refused like
	// a forged one, so the response says nothing about whose it was.
	if verifyErr != nil || identity.BusinessID != businessID || identity.DeviceUserID != device.UserID {
		return Actor{}, onekiterrors.New(http.StatusUnauthorized, "Invalid PIN sign-in")
	}
	if identity.LocationID != locationID {
		return Actor{}, onekiterrors.New(http.StatusForbidden, "PIN sign-in is for another location")
	}

	onRoster, rosterErr := g.Roster(ctx, businessID, locationID, identity.UserID, identity.POSUserID)
	if rosterErr != nil {
		logger.Ctx(ctx).Warn("pos operator gate could not read the PIN employee's roster row",
			logger.Any("business_id", businessID),
			logger.Any("pos_user_id", identity.POSUserID),
			logger.Error(rosterErr),
		)
		return Actor{}, onekiterrors.PermissionDenied()
	}
	if !onRoster {
		return Actor{}, onekiterrors.PermissionDenied()
	}

	employee, accessErr := g.employeeAuthUser(ctx, businessID, identity.UserID)
	if accessErr != nil {
		logger.Ctx(ctx).Warn("pos operator gate could not load the PIN employee's access",
			logger.Any("business_id", businessID),
			logger.Any("pos_user_id", identity.POSUserID),
			logger.Error(accessErr),
		)
		return Actor{}, onekiterrors.PermissionDenied()
	}
	if !CanUseRegisterAt(employee, locationID) {
		return Actor{}, onekiterrors.PermissionDenied()
	}
	posUserID := identity.POSUserID
	return Actor{EmployeeID: identity.UserID, RecorderID: device.UserID, PosUserID: &posUserID}, nil
}

// employeeAuthUser builds the employee's access as the auth middleware would
// for their own request, so the same permission helpers apply to both.
func (g *Gate) employeeAuthUser(ctx context.Context, businessID, userID int64) (*authPkg.AuthUser, error) {
	access, err := g.Access.GetEffectiveAccess(ctx, businessID, userID)
	if err != nil {
		return nil, err
	}
	status, err := g.Access.GetProvisioningStatusForBusiness(ctx, businessID, userID)
	if err != nil {
		return nil, err
	}
	return &authPkg.AuthUser{UserID: userID, BusinessID: businessID, EffectiveAccess: access, ProvisioningStatus: status}, nil
}

// CanUseRegisterAt reports whether the user holds Use the Register at this
// location: a permission scoped to another location does not count here.
func CanUseRegisterAt(user *authPkg.AuthUser, locationID int64) bool {
	return authPkg.HasScopedAppPermission(user, authorization.AppPOS, RegisterPermission, "pos_location", strconv.FormatInt(locationID, 10))
}
