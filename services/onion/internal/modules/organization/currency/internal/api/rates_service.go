package api

import (
	"context"
	"errors"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	hubcurrencyv1 "github.com/voxire/voxie/gen/go/hub/currency/v1"
)

// RateOverridePermission is the POS manager permission. A manager can
// override a rate from the POS as well as from Dash settings.
const RateOverridePermission = "pos:cash:approve"

// mayOverrideRates allows Dash settings managers and POS managers whose role
// covers every location. A rate applies to the whole business, so a manager of
// some locations only cannot change it.
func mayOverrideRates(user *authPkg.AuthUser) bool {
	return authPkg.HasDashboardPermission(user, ManagePermission) ||
		authPkg.HasBusinessWideAppPermission(user, authorization.AppPOS, RateOverridePermission)
}

// ListExchangeRates is open to every member of the business: the till needs
// the rates to record an entry in another currency.
func (a *CurrencyAPI) ListExchangeRates(ctx context.Context, _ *hubcurrencyv1.ListExchangeRatesRequest) (*hubcurrencyv1.ListExchangeRatesResponse, error) {
	_, businessID, err := callerBusiness(ctx, "")
	if err != nil {
		return nil, err
	}
	base, rates, err := a.service.Rates(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list exchange rates", logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list exchange rates")
	}
	out := make([]*hubcurrencyv1.ExchangeRate, 0, len(rates))
	for _, r := range rates {
		out = append(out, rateToProto(r))
	}
	return &hubcurrencyv1.ListExchangeRatesResponse{BaseCurrency: base, Rates: out}, nil
}

func (a *CurrencyAPI) SetExchangeRate(ctx context.Context, req *hubcurrencyv1.SetExchangeRateRequest) (*hubcurrencyv1.SetExchangeRateResponse, error) {
	if req == nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "A currency code and a rate are required")
	}
	if err := req.Validate(); err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, err.Error())
	}
	userID, businessID, err := callerBusinessIf(ctx, mayOverrideRates)
	if err != nil {
		return nil, err
	}
	rate, err := a.service.SetRate(ctx, businessID, userID, req.GetCode(), req.GetRate())
	if err != nil {
		return nil, rateError(ctx, err, "Failed to set the exchange rate")
	}
	return &hubcurrencyv1.SetExchangeRateResponse{Rate: rateToProto(rate)}, nil
}

func (a *CurrencyAPI) ClearExchangeRate(ctx context.Context, req *hubcurrencyv1.ClearExchangeRateRequest) (*hubcurrencyv1.ClearExchangeRateResponse, error) {
	if req == nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "A currency code is required")
	}
	if err := req.Validate(); err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, err.Error())
	}
	userID, businessID, err := callerBusinessIf(ctx, mayOverrideRates)
	if err != nil {
		return nil, err
	}
	rate, err := a.service.ClearRate(ctx, businessID, userID, req.GetCode())
	if err != nil {
		return nil, rateError(ctx, err, "Failed to clear the exchange rate")
	}
	return &hubcurrencyv1.ClearExchangeRateResponse{Rate: rateToProto(rate)}, nil
}

// ListExchangeRateChanges is open to every member of the business, like the
// rates themselves.
func (a *CurrencyAPI) ListExchangeRateChanges(ctx context.Context, req *hubcurrencyv1.ListExchangeRateChangesRequest) (*hubcurrencyv1.ListExchangeRateChangesResponse, error) {
	if req == nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "A currency code is required")
	}
	if err := req.Validate(); err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, err.Error())
	}
	_, businessID, err := callerBusiness(ctx, "")
	if err != nil {
		return nil, err
	}
	changes, next, err := a.service.RateChanges(ctx, businessID, req.GetCode(), req.GetBeforeId(), int(req.GetPageSize()))
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list exchange rate changes", logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list exchange rate changes")
	}
	out := make([]*hubcurrencyv1.ExchangeRateChange, 0, len(changes))
	for _, c := range changes {
		change := &hubcurrencyv1.ExchangeRateChange{
			Id:           c.ID,
			PreviousRate: optional(c.PreviousRate),
			Rate:         optional(c.Rate),
			Source:       c.Source,
			ChangedAt:    c.ChangedAt.UTC().Format(time.RFC3339),
		}
		if c.ChangedBy > 0 {
			by := c.ChangedBy
			change.ChangedBy = &by
		}
		out = append(out, change)
	}
	resp := &hubcurrencyv1.ListExchangeRateChangesResponse{Changes: out}
	if next > 0 {
		resp.NextBeforeId = &next
	}
	return resp, nil
}

func rateError(ctx context.Context, err error, message string) error {
	switch {
	case errors.Is(err, domain.ErrInvalidRate):
		return onekiterrors.New(http.StatusBadRequest, "The rate must be a number above zero")
	case errors.Is(err, domain.ErrBaseRate):
		return onekiterrors.New(http.StatusBadRequest, "The base currency's rate is always 1")
	case errors.Is(err, domain.ErrNotAccepted):
		return onekiterrors.New(http.StatusNotFound, "The business does not accept this currency")
	case errors.Is(err, domain.ErrNoOverride):
		return onekiterrors.New(http.StatusNotFound, "No override is set for this currency")
	}
	logger.Ctx(ctx).Error(message, logger.Error(err))
	return onekiterrors.New(http.StatusInternalServerError, message)
}

func rateToProto(r domain.ExchangeRate) *hubcurrencyv1.ExchangeRate {
	rate, source, at := r.InUse()
	out := &hubcurrencyv1.ExchangeRate{
		Code:       r.Code,
		MinorUnits: int32(r.MinorUnits),
		Rate:       optional(rate),
		Source:     source,
		AutoRate:   optional(r.AutoRate),
	}
	if !at.IsZero() {
		formatted := at.UTC().Format(time.RFC3339)
		out.RateAt = &formatted
	}
	return out
}

func optional(value string) *string {
	if value == "" {
		return nil
	}
	return &value
}
