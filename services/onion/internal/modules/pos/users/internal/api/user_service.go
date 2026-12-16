package api

import (
	"context"
	"errors"
	"net/http"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/pos/users/internal/application"
	"github.com/voxire/onion/internal/modules/pos/users/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/config"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
	"github.com/voxire/onion/internal/platform/tenant"
	posuserv1 "github.com/voxire/voxie/gen/go/pos/user/v1"
)

// weakPINMessage is the single operator-facing text for a rejected PIN, shared
// by the create, update and set-pin paths so the policy reads the same wherever
// a PIN is set.
const weakPINMessage = "PIN must be 6 to 12 digits"

// posUserService is the application surface this handler needs. Declaring it
// here keeps the handler testable without a database, which is what lets the
// refusal-response tests assert status and body directly.
type posUserService interface {
	ListByOwner(ctx context.Context, businessID int64) ([]domain.POSUser, error)
	ListByLocation(ctx context.Context, businessID, locationID int64) ([]domain.POSUser, error)
	Create(ctx context.Context, businessID, createdBy int64, input domain.CreatePOSUserInput) (int64, error)
	Update(ctx context.Context, businessID, id int64, input domain.UpdatePOSUserInput) error
	Deactivate(ctx context.Context, businessID, id int64) error
	SetPIN(ctx context.Context, businessID int64, actor application.SetPINActor, input domain.SetPINInput) error
	ResetPIN(ctx context.Context, businessID int64, actor application.SetPINActor, userID, locationID int64) error
	VerifyPIN(ctx context.Context, businessID, locationID, userID int64, pin string) (*domain.VerifiedPOSUser, error)
	ListStaffForRegister(ctx context.Context, businessID, locationID, page, pageSize int64) ([]domain.StaffPick, bool, error)
}

type UserAPI struct {
	Service posUserService
	// Operator signs the PIN employee token verify-pin returns. Without it
	// verify-pin still works and Register entries name the device account.
	Operator *posoperator.Signer
	// Gate checks Use the Register for the Register's staff list. Without it
	// that list refuses every PIN token.
	Gate *posoperator.Gate
}

func NewUserAPI(service posUserService) *UserAPI {
	return &UserAPI{Service: service}
}

func (a *UserAPI) ListPOSUsers(ctx context.Context, req *posuserv1.ListPOSUsersRequest) (*posuserv1.ListPOSUsersResponse, error) {
	if !hasPOSUserManagement(ctx) {
		return nil, onekiterrors.PermissionDenied()
	}
	businessID, err := authenticatedPOSUserBusinessID(ctx)
	if err != nil {
		return nil, err
	}

	var users []domain.POSUser
	var listErr error
	if req.GetLocationId() > 0 {
		users, listErr = a.Service.ListByLocation(ctx, businessID, req.GetLocationId())
	} else {
		users, listErr = a.Service.ListByOwner(ctx, businessID)
	}
	if listErr != nil {
		logger.Ctx(ctx).Error("failed to list pos_users",
			logger.Any("business_id", businessID),
			logger.Error(listErr),
		)
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list POS users")
	}

	out := make([]*posuserv1.POSUser, 0, len(users))
	for _, u := range users {
		out = append(out, toProtoPOSUser(u))
	}
	return &posuserv1.ListPOSUsersResponse{Users: out}, nil
}

func (a *UserAPI) CreatePOSUser(ctx context.Context, req *posuserv1.CreatePOSUserRequest) (*posuserv1.CreatePOSUserResponse, error) {
	if !hasPOSUserManagement(ctx) {
		return nil, onekiterrors.PermissionDenied()
	}
	device, businessID, err := authenticatedPOSUserDevice(ctx)
	if err != nil {
		return nil, err
	}

	id, createErr := a.Service.Create(ctx, businessID, device.User.UserID, domain.CreatePOSUserInput{
		UserID:           req.GetUserId(),
		LocationID:       req.GetLocationId(),
		Name:             req.GetName(),
		PIN:              req.GetPin(),
		Role:             domain.RoleCashier,
		HourlyRate:       req.GetHourlyRate(),
		MaxDiscountPct:   domain.DefaultCapabilities(domain.RoleCashier).MaxDiscountPct,
		CanVoid:          domain.DefaultCapabilities(domain.RoleCashier).CanVoid,
		CanRefund:        domain.DefaultCapabilities(domain.RoleCashier).CanRefund,
		CanOpenDrawer:    domain.DefaultCapabilities(domain.RoleCashier).CanOpenDrawer,
		CanApplyDiscount: domain.DefaultCapabilities(domain.RoleCashier).CanApplyDiscount,
	})
	if createErr != nil {
		if errors.Is(createErr, application.ErrInvalidInput) {
			return nil, onekiterrors.New(http.StatusBadRequest, "Invalid input")
		}
		if errors.Is(createErr, domain.ErrUserNotFound) {
			return nil, onekiterrors.New(http.StatusNotFound, "User not found")
		}
		if errors.Is(createErr, domain.ErrLocationNotFound) {
			return nil, onekiterrors.New(http.StatusNotFound, "Location not found")
		}
		if refusal := weakPINRefusal(createErr); refusal != nil {
			return nil, refusal
		}
		logger.Ctx(ctx).Error("failed to create pos_user",
			logger.Any("business_id", businessID),
			logger.Error(createErr),
		)
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to create POS user")
	}
	return &posuserv1.CreatePOSUserResponse{Id: id, RoleManagement: roleManagementManagedInDash()}, nil
}

func (a *UserAPI) UpdatePOSUser(ctx context.Context, req *posuserv1.UpdatePOSUserRequest) (*posuserv1.UpdatePOSUserResponse, error) {
	if !hasPOSUserManagement(ctx) {
		return nil, onekiterrors.PermissionDenied()
	}
	businessID, err := authenticatedPOSUserBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	if req.GetId() == 0 {
		return nil, onekiterrors.New(http.StatusBadRequest, "ID is required")
	}

	updateErr := a.Service.Update(ctx, businessID, req.GetId(), domain.UpdatePOSUserInput{
		Name:       req.GetName(),
		PIN:        req.GetPin(),
		IsActive:   req.GetIsActive(),
		HourlyRate: req.GetHourlyRate(),
	})
	if updateErr != nil {
		if refusal := weakPINRefusal(updateErr); refusal != nil {
			return nil, refusal
		}
		logger.Ctx(ctx).Error("failed to update pos_user",
			logger.Any("business_id", businessID),
			logger.Any("pos_user_id", req.GetId()),
			logger.Error(updateErr),
		)
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to update POS user")
	}
	return &posuserv1.UpdatePOSUserResponse{Success: true, RoleManagement: roleManagementManagedInDash()}, nil
}

func (a *UserAPI) DeactivatePOSUser(ctx context.Context, req *posuserv1.DeactivatePOSUserRequest) (*posuserv1.DeactivatePOSUserResponse, error) {
	if !hasPOSUserManagement(ctx) {
		return nil, onekiterrors.PermissionDenied()
	}
	businessID, err := authenticatedPOSUserBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	if req.GetId() == 0 {
		return nil, onekiterrors.New(http.StatusBadRequest, "ID is required")
	}

	if deactivateErr := a.Service.Deactivate(ctx, businessID, req.GetId()); deactivateErr != nil {
		logger.Ctx(ctx).Error("failed to deactivate pos_user",
			logger.Any("business_id", businessID),
			logger.Any("pos_user_id", req.GetId()),
			logger.Error(deactivateErr),
		)
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to deactivate POS user")
	}
	return &posuserv1.DeactivatePOSUserResponse{Success: true}, nil
}

func (a *UserAPI) SetPIN(ctx context.Context, req *posuserv1.SetPINRequest) (*posuserv1.SetPINResponse, error) {
	device, businessID, err := authenticatedPOSUserDevice(ctx)
	if err != nil {
		return nil, err
	}

	setErr := a.Service.SetPIN(ctx, businessID, application.SetPINActor{
		UserID:          device.User.UserID,
		IsOwner:         device.User.EffectiveAccess != nil && device.User.EffectiveAccess.IsOwner,
		EffectiveAccess: device.User.EffectiveAccess,
	}, domain.SetPINInput{
		UserID:     req.GetUserId(),
		LocationID: req.GetLocationId(),
		Name:       req.GetName(),
		PIN:        req.GetPin(),
	})
	if setErr != nil {
		if errors.Is(setErr, application.ErrInvalidInput) {
			return nil, onekiterrors.New(http.StatusBadRequest, "Not assigned to this location")
		}
		if errors.Is(setErr, application.ErrForbidden) {
			return nil, onekiterrors.PermissionDenied()
		}
		if errors.Is(setErr, application.ErrPINAlreadySet) {
			return nil, onekiterrors.New(http.StatusConflict, "A PIN is already set. Ask a manager to reset it.")
		}
		if refusal := weakPINRefusal(setErr); refusal != nil {
			return nil, refusal
		}
		logger.Ctx(ctx).Error("pos_users set-pin failed",
			logger.Any("business_id", businessID),
			logger.Any("target_user", req.GetUserId()),
			logger.Error(setErr),
		)
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to set PIN")
	}
	return &posuserv1.SetPINResponse{Success: true}, nil
}

func (a *UserAPI) ResetPIN(ctx context.Context, req *posuserv1.ResetPINRequest) (*posuserv1.ResetPINResponse, error) {
	device, businessID, err := authenticatedPOSUserDevice(ctx)
	if err != nil {
		return nil, err
	}

	resetErr := a.Service.ResetPIN(ctx, businessID, application.SetPINActor{
		UserID:          device.User.UserID,
		IsOwner:         device.User.EffectiveAccess != nil && device.User.EffectiveAccess.IsOwner,
		EffectiveAccess: device.User.EffectiveAccess,
	}, req.GetUserId(), req.GetLocationId())
	if resetErr != nil {
		if errors.Is(resetErr, application.ErrInvalidInput) {
			return nil, onekiterrors.New(http.StatusBadRequest, "Not assigned to this location")
		}
		if errors.Is(resetErr, application.ErrForbidden) {
			return nil, onekiterrors.PermissionDenied()
		}
		logger.Ctx(ctx).Error("pos_users reset-pin failed",
			logger.Any("business_id", businessID),
			logger.Any("target_user", req.GetUserId()),
			logger.Error(resetErr),
		)
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to reset PIN")
	}
	return &posuserv1.ResetPINResponse{Success: true}, nil
}

func (a *UserAPI) VerifyPOSUserPIN(ctx context.Context, req *posuserv1.VerifyPOSUserPINRequest) (*posuserv1.VerifyPOSUserPINResponse, error) {
	if !hasPOSOrderAccess(ctx) {
		return nil, onekiterrors.PermissionDenied()
	}
	device, businessID, err := authenticatedPOSUserDevice(ctx)
	if err != nil {
		return nil, err
	}

	// Checked before the PIN, so a till at the wrong location uses up none of
	// the employee's attempts.
	if err := posoperator.RequireDeviceAt(device.User, req.GetLocationId()); err != nil {
		return nil, err
	}

	result, verifyErr := a.Service.VerifyPIN(ctx, businessID, req.GetLocationId(), req.GetUserId(), req.GetPin())
	if verifyErr != nil {
		if refusal := verifyPINRefusal(verifyErr); refusal != nil {
			return nil, refusal
		}
		logger.Ctx(ctx).Error("pos_users verify-pin failed",
			logger.Any("business_id", businessID),
			logger.Any("pos_user_target", req.GetUserId()),
			logger.Error(verifyErr),
		)
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to verify PIN")
	}

	response := &posuserv1.VerifyPOSUserPINResponse{
		UserId:               result.UserID,
		PosUserId:            result.POSUserID,
		LocationId:           result.LocationID,
		Role:                 string(result.Role),
		DisplayName:          result.DisplayName,
		CanVoid:              result.CanVoid,
		CanRefund:            result.CanRefund,
		CanOpenDrawer:        result.CanOpenDrawer,
		CanApplyDiscount:     result.CanApplyDiscount,
		MaxDiscountPct:       result.MaxDiscountPct,
		AuthorizationVersion: result.AuthorizationVersion,
		RoleManagement:       roleManagementManagedInDash(),
	}
	a.attachOperatorToken(ctx, response, businessID, device.User.UserID, result)
	return response, nil
}

// attachOperatorToken adds the signed PIN employee token. Failing to sign is
// logged, not fatal: the employee can still sell, and their Register entries
// fall back to the device account until the next PIN sign-in.
func (a *UserAPI) attachOperatorToken(ctx context.Context, response *posuserv1.VerifyPOSUserPINResponse, businessID, deviceUserID int64, result *domain.VerifiedPOSUser) {
	if a.Operator == nil {
		return
	}
	token, expiresAt, signErr := a.Operator.Issue(posoperator.Identity{
		BusinessID:   businessID,
		LocationID:   result.LocationID,
		UserID:       result.UserID,
		POSUserID:    result.POSUserID,
		DeviceUserID: deviceUserID,
	})
	if signErr != nil {
		logger.Ctx(ctx).Warn("pos_users verify-pin could not sign the operator token",
			logger.Any("business_id", businessID),
			logger.Any("pos_user_target", result.POSUserID),
			logger.Error(signErr),
		)
		return
	}
	expires := expiresAt.Format(time.RFC3339)
	response.OperatorToken = &token
	response.OperatorTokenExpiresAt = &expires
}

// verifyPINRefusal maps every credential-shaped failure onto one response.
//
// VerifyPIN resolves unknown operator, wrong PIN, no PIN set, active lockout and
// an unreadable counter store to the single domain.ErrInvalidPIN sentinel. They
// must leave the client as one indistinguishable response: naming the cause
// would let a caller enumerate which user ids hold a PIN at a location, and a
// lockout-specific status would let it poll a victim's lockout state. Returns nil
// for errors that are not credential failures, so the caller can surface them as
// server errors instead of pretending the PIN was wrong.
func verifyPINRefusal(verifyErr error) error {
	if errors.Is(verifyErr, domain.ErrInvalidPIN) {
		return onekiterrors.New(http.StatusUnauthorized, "Invalid credentials")
	}
	return nil
}

// weakPINRefusal is the only PIN error allowed to be specific: the caller
// supplied the PIN, so the message cannot reveal anything about another operator.
func weakPINRefusal(setErr error) error {
	if errors.Is(setErr, domain.ErrWeakPIN) {
		return onekiterrors.New(http.StatusBadRequest, weakPINMessage)
	}
	return nil
}

func roleManagementManagedInDash() *posuserv1.RoleManagementManagedInDash {
	return &posuserv1.RoleManagementManagedInDash{
		Code:    "ROLE_MANAGEMENT_MANAGED_IN_DASH",
		DashUrl: strings.TrimRight(config.HubAppURL, "/") + "/team",
	}
}

func authenticatedPOSUserBusinessID(ctx context.Context) (int64, error) {
	_, businessID, err := authenticatedPOSUserDevice(ctx)
	return businessID, err
}

func hasPOSUserManagement(ctx context.Context) bool {
	device := authPkg.DeviceCtx(ctx)
	return device.User != nil && authPkg.HasAppPermission(
		device.User,
		authorization.AppPOS,
		"pos:employees:manage",
	) && authPkg.HasAnyAppScope(device.User, authorization.AppPOS)
}

func hasPOSOrderAccess(ctx context.Context) bool {
	device := authPkg.DeviceCtx(ctx)
	return device.User != nil && authPkg.HasAppPermission(
		device.User,
		authorization.AppPOS,
		"pos:orders:view",
	) && authPkg.HasAnyAppScope(device.User, authorization.AppPOS)
}

func authenticatedPOSUserDevice(ctx context.Context) (authPkg.Device, int64, error) {
	device := authPkg.DeviceCtx(ctx)
	if device.User == nil {
		return device, 0, onekiterrors.PermissionDenied()
	}
	businessID, bizErr := tenant.ResolveBusinessID(ctx, device.User.BusinessID, device.User.UserID)
	if bizErr != nil {
		return device, 0, onekiterrors.PermissionDenied()
	}
	return device, businessID, nil
}

func toProtoPOSUser(u domain.POSUser) *posuserv1.POSUser {
	return &posuserv1.POSUser{
		Id:               u.ID,
		BusinessId:       u.BusinessID,
		LocationId:       u.LocationID,
		Name:             u.Name,
		Role:             string(u.Role),
		IsActive:         u.IsActive,
		MaxDiscountPct:   u.MaxDiscountPct,
		CanVoid:          u.CanVoid,
		CanRefund:        u.CanRefund,
		CanOpenDrawer:    u.CanOpenDrawer,
		CanApplyDiscount: u.CanApplyDiscount,
		RoleManagement:   roleManagementManagedInDash(),
	}
}

// ListRegisterStaff lists the active staff at the till's location for a
// Register step such as tips or an advance, under Use the Register: names and
// ids only, unlike ListPOSUsers, which needs staff management.
func (a *UserAPI) ListRegisterStaff(ctx context.Context, req *posuserv1.ListRegisterStaffRequest) (*posuserv1.ListRegisterStaffResponse, error) {
	businessID, _, err := a.Gate.AuthorizeRead(ctx, req.GetLocationId())
	if err != nil {
		return nil, err
	}
	picks, hasMore, err := a.Service.ListStaffForRegister(ctx, businessID, req.GetLocationId(), int64(req.GetPage()), int64(req.GetPageSize()))
	if err != nil {
		logger.Ctx(ctx).Error("pos register could not list staff", logger.Any("business_id", businessID), logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list staff")
	}
	out := make([]*posuserv1.RegisterStaffMember, 0, len(picks))
	for _, p := range picks {
		out = append(out, &posuserv1.RegisterStaffMember{PosUserId: p.POSUserID, UserId: p.UserID, Name: p.Name})
	}
	return &posuserv1.ListRegisterStaffResponse{Staff: out, HasMore: hasMore}, nil
}
