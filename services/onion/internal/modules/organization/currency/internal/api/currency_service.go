package api

import (
	"context"
	"errors"
	"net/http"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/application"
	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	hubcurrencyv1 "github.com/voxire/voxie/gen/go/hub/currency/v1"
)

// ManagePermission is the existing business settings permission. Choosing the
// currencies is a business setting, so it needs no permission of its own.
const ManagePermission = "hub:business:settings:manage"

type CurrencyAPI struct {
	service *application.Service
}

func NewCurrencyAPI(service *application.Service) *CurrencyAPI {
	return &CurrencyAPI{service: service}
}

// ListCurrencies is open to every member of the business: the till, Finance
// and Dash all need to know which currencies the business takes.
func (a *CurrencyAPI) ListCurrencies(ctx context.Context, _ *hubcurrencyv1.ListCurrenciesRequest) (*hubcurrencyv1.ListCurrenciesResponse, error) {
	_, businessID, err := callerBusiness(ctx, "")
	if err != nil {
		return nil, err
	}
	currencies, err := a.service.List(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list accepted currencies", logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list currencies")
	}
	out := make([]*hubcurrencyv1.AcceptedCurrency, 0, len(currencies))
	for _, c := range currencies {
		out = append(out, toProto(c))
	}
	return &hubcurrencyv1.ListCurrenciesResponse{Currencies: out}, nil
}

// ListSupportedCurrencies is open to every member of the business. It serves
// the same table AddCurrency checks against, so Dash never offers a code the
// API would refuse.
func (a *CurrencyAPI) ListSupportedCurrencies(ctx context.Context, _ *hubcurrencyv1.ListSupportedCurrenciesRequest) (*hubcurrencyv1.ListSupportedCurrenciesResponse, error) {
	if _, _, err := callerBusiness(ctx, ""); err != nil {
		return nil, err
	}
	all := currency.All()
	out := make([]*hubcurrencyv1.SupportedCurrency, 0, len(all))
	for _, c := range all {
		out = append(out, &hubcurrencyv1.SupportedCurrency{Code: c.Code, MinorUnits: int32(c.MinorUnits)})
	}
	return &hubcurrencyv1.ListSupportedCurrenciesResponse{Currencies: out}, nil
}

func (a *CurrencyAPI) AddCurrency(ctx context.Context, req *hubcurrencyv1.AddCurrencyRequest) (*hubcurrencyv1.AddCurrencyResponse, error) {
	if req == nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "A currency code is required")
	}
	if err := req.Validate(); err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, err.Error())
	}
	userID, businessID, err := callerBusiness(ctx, ManagePermission)
	if err != nil {
		return nil, err
	}
	added, err := a.service.Add(ctx, businessID, userID, req.GetCode())
	if err != nil {
		if errors.Is(err, domain.ErrUnknownCurrency) {
			return nil, onekiterrors.New(http.StatusBadRequest, "Unknown currency code")
		}
		logger.Ctx(ctx).Error("Failed to add an accepted currency", logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to add the currency")
	}
	return &hubcurrencyv1.AddCurrencyResponse{Currency: toProto(added)}, nil
}

func (a *CurrencyAPI) RemoveCurrency(ctx context.Context, req *hubcurrencyv1.RemoveCurrencyRequest) (*hubcurrencyv1.RemoveCurrencyResponse, error) {
	if req == nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "A currency code is required")
	}
	if err := req.Validate(); err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, err.Error())
	}
	userID, businessID, err := callerBusiness(ctx, ManagePermission)
	if err != nil {
		return nil, err
	}
	if err := a.service.Remove(ctx, businessID, userID, req.GetCode()); err != nil {
		switch {
		case errors.Is(err, domain.ErrBaseCurrency):
			return nil, onekiterrors.New(http.StatusBadRequest, "The base currency cannot be removed")
		case errors.Is(err, domain.ErrNotAccepted):
			return nil, onekiterrors.New(http.StatusNotFound, "The business does not accept this currency")
		}
		logger.Ctx(ctx).Error("Failed to remove an accepted currency", logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to remove the currency")
	}
	return &hubcurrencyv1.RemoveCurrencyResponse{Message: "Currency removed"}, nil
}

// callerBusiness resolves the signed-in user's business, and checks the given
// Dash permission when one is named. Dash permissions are not tied to an app
// subscription, so owners and admins hold them all.
func callerBusiness(ctx context.Context, permission string) (userID, businessID int64, err error) {
	return callerBusinessIf(ctx, func(user *authPkg.AuthUser) bool {
		return permission == "" || authPkg.HasDashboardPermission(user, permission)
	})
}

// callerBusinessIf resolves the signed-in user's business once allowed says
// they may go on.
func callerBusinessIf(ctx context.Context, allowed func(*authPkg.AuthUser) bool) (userID, businessID int64, err error) {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok || authUser == nil {
		return 0, 0, onekiterrors.PermissionDenied()
	}
	if !allowed(authUser) {
		return 0, 0, onekiterrors.PermissionDenied()
	}
	businessID, err = tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if err != nil {
		return 0, 0, onekiterrors.PermissionDenied()
	}
	return authUser.UserID, businessID, nil
}

func toProto(c domain.AcceptedCurrency) *hubcurrencyv1.AcceptedCurrency {
	return &hubcurrencyv1.AcceptedCurrency{
		Code:       c.Code,
		MinorUnits: int32(c.MinorUnits),
		IsBase:     c.IsBase,
	}
}
