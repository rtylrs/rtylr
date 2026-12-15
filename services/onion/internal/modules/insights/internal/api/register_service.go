package api

import (
	"context"
	"errors"
	"math"
	"net/http"

	"github.com/voxire/onion/internal/modules/insights/internal/application"
	"github.com/voxire/onion/internal/modules/insights/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	insightsregisterv1 "github.com/voxire/voxie/gen/go/insights/register/v1"
)

// RegisterFeatureGate reports whether POS Register Insights is enabled for
// the business/user. When unset (for example in isolated unit tests), access
// depends solely on insights:financial:view.
type RegisterFeatureGate func(ctx context.Context, businessID, userID int64) bool

type RegisterAPI struct {
	Service     *application.Service
	featureGate RegisterFeatureGate
}

func NewRegisterAPI(service *application.Service) *RegisterAPI {
	return &RegisterAPI{Service: service}
}

func (a *RegisterAPI) WithFeatureGate(gate RegisterFeatureGate) *RegisterAPI {
	a.featureGate = gate
	return a
}

func (a *RegisterAPI) authorizeRegister(ctx context.Context) (int64, error) {
	businessID, err := resolveBusinessIDFor(ctx, "insights:financial:view")
	if err != nil {
		return 0, err
	}
	if a.featureGate != nil {
		var userID int64
		if device := authPkg.DeviceCtx(ctx); device.User != nil {
			userID = device.User.UserID
		}
		if !a.featureGate(ctx, businessID, userID) {
			return 0, onekiterrors.PermissionDenied()
		}
	}
	return businessID, nil
}

func (a *RegisterAPI) ListRegisterLocations(
	ctx context.Context,
	req *insightsregisterv1.ListRegisterLocationsRequest,
) (*insightsregisterv1.ListRegisterLocationsResponse, error) {
	businessID, err := a.authorizeRegister(ctx)
	if err != nil {
		return nil, err
	}

	var reqPage, reqLimit int32
	if req != nil {
		reqPage = req.GetPage()
		reqLimit = req.GetLimit()
	}

	locations, total, page, limit, err := a.Service.ListRegisterLocations(ctx, businessID, reqPage, reqLimit)
	if err != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to load register locations")
	}

	items := make([]*insightsregisterv1.RegisterLocation, 0, len(locations))
	for _, loc := range locations {
		items = append(items, &insightsregisterv1.RegisterLocation{
			Id:       loc.ID,
			Name:     loc.Name,
			IsActive: loc.IsActive,
			Currency: loc.Currency,
		})
	}

	return &insightsregisterv1.ListRegisterLocationsResponse{
		Locations:  items,
		Pagination: paginationResponse(page, limit, total),
	}, nil
}

func (a *RegisterAPI) GetCashOutReport(
	ctx context.Context,
	req *insightsregisterv1.GetCashOutReportRequest,
) (*insightsregisterv1.GetCashOutReportResponse, error) {
	businessID, err := a.authorizeRegister(ctx)
	if err != nil {
		return nil, err
	}

	var fromStr, toStr, groupByRaw string
	var page, limit int32
	var locationID *int64
	if req != nil {
		fromStr = req.GetFrom()
		toStr = req.GetTo()
		groupByRaw = req.GetGroupBy()
		page = req.GetPage()
		limit = req.GetLimit()
		if req.LocationId != nil {
			if *req.LocationId <= 0 {
				return nil, onekiterrors.New(http.StatusBadRequest, "Invalid location_id")
			}
			id := *req.LocationId
			locationID = &id
		}
	}

	groupBy, err := domain.ParseRegisterCashOutGroupBy(groupByRaw)
	if err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "Invalid group_by; expected type, category, supplier, or location")
	}

	report, err := a.Service.GetRegisterCashOutReport(ctx, businessID, domain.CashOutQuery{
		From:       fromStr,
		To:         toStr,
		LocationID: locationID,
		GroupBy:    groupBy,
		Page:       page,
		Limit:      limit,
	})
	if err != nil {
		switch {
		case errors.Is(err, domain.ErrRegisterLocationNotFound):
			return nil, onekiterrors.New(http.StatusNotFound, "Location not found")
		case errors.Is(err, domain.ErrRegisterInvalidDateRange):
			return nil, onekiterrors.New(http.StatusBadRequest, "Invalid date range")
		case errors.Is(err, domain.ErrRegisterInvalidGroupBy):
			return nil, onekiterrors.New(http.StatusBadRequest, "Invalid group_by")
		default:
			return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to load register cash out report")
		}
	}

	groups := make([]*insightsregisterv1.CashOutGroup, 0, len(report.Groups))
	for _, g := range report.Groups {
		groups = append(groups, &insightsregisterv1.CashOutGroup{
			Key:                    g.Key,
			Label:                  g.Label,
			IsUnassigned:           g.IsUnassigned,
			EntryCount:             clampInt32(g.EntryCount),
			Totals:                 toProtoCurrencyAmounts(g.Totals),
			BaseTotals:             toProtoCurrencyAmounts(g.BaseTotals),
			MissingBaseAmountCount: clampInt32(g.MissingBaseAmountCount),
		})
	}

	return &insightsregisterv1.GetCashOutReportResponse{
		From:                   report.From,
		To:                     report.To,
		Timezone:               report.Timezone,
		GroupBy:                string(report.GroupBy),
		EntryCount:             clampInt32(report.EntryCount),
		Totals:                 toProtoCurrencyAmounts(report.Totals),
		BaseTotals:             toProtoCurrencyAmounts(report.BaseTotals),
		MissingBaseAmountCount: clampInt32(report.MissingBaseAmountCount),
		Groups:                 groups,
		Pagination:             paginationResponse(report.Page, report.Limit, report.TotalGroups),
	}, nil
}

func (a *RegisterAPI) GetDrawerDifferencesReport(
	ctx context.Context,
	req *insightsregisterv1.GetDrawerDifferencesReportRequest,
) (*insightsregisterv1.GetDrawerDifferencesReportResponse, error) {
	businessID, err := a.authorizeRegister(ctx)
	if err != nil {
		return nil, err
	}

	var fromStr, toStr string
	var page, limit int32
	var locationID *int64
	if req != nil {
		fromStr = req.GetFrom()
		toStr = req.GetTo()
		page = req.GetPage()
		limit = req.GetLimit()
		if req.LocationId != nil {
			if *req.LocationId <= 0 {
				return nil, onekiterrors.New(http.StatusBadRequest, "Invalid location_id")
			}
			id := *req.LocationId
			locationID = &id
		}
	}

	report, err := a.Service.GetRegisterDrawerDifferencesReport(ctx, businessID, domain.DrawerDifferencesQuery{
		From:       fromStr,
		To:         toStr,
		LocationID: locationID,
		Page:       page,
		Limit:      limit,
	})
	if err != nil {
		switch {
		case errors.Is(err, domain.ErrRegisterLocationNotFound):
			return nil, onekiterrors.New(http.StatusNotFound, "Location not found")
		case errors.Is(err, domain.ErrRegisterInvalidDateRange):
			return nil, onekiterrors.New(http.StatusBadRequest, "Invalid date range")
		default:
			return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to load drawer differences report")
		}
	}

	cashiers := make([]*insightsregisterv1.CashierDrawerDifference, 0, len(report.Cashiers))
	for _, c := range report.Cashiers {
		cashiers = append(cashiers, &insightsregisterv1.CashierDrawerDifference{
			CashierKey:   c.CashierKey,
			CashierName:  c.CashierName,
			IsUnassigned: c.IsUnassigned,
			SessionCount: clampInt32(c.SessionCount),
			Currencies:   toProtoDrawerCurrencyDifferences(c.Currencies),
		})
	}

	return &insightsregisterv1.GetDrawerDifferencesReportResponse{
		From:                            report.From,
		To:                              report.To,
		Timezone:                        report.Timezone,
		CountedSessionsCount:            clampInt32(report.CountedSessionsCount),
		OpenSessionsExcluded:            clampInt32(report.OpenSessionsExcluded),
		UncountedSessionsExcluded:       clampInt32(report.UncountedSessionsExcluded),
		UncountedCurrencyCountsExcluded: clampInt32(report.UncountedCurrencyCountsSkipped),
		Totals:                          toProtoDrawerCurrencyDifferences(report.Totals),
		Cashiers:                        cashiers,
		Pagination:                      paginationResponse(report.Page, report.Limit, report.TotalCashiers),
	}, nil
}

func (a *RegisterAPI) GetWasteCostReport(
	ctx context.Context,
	req *insightsregisterv1.GetWasteCostReportRequest,
) (*insightsregisterv1.GetWasteCostReportResponse, error) {
	businessID, err := a.authorizeRegister(ctx)
	if err != nil {
		return nil, err
	}

	var fromStr, toStr, groupByRaw string
	var page, limit int32
	var locationID *int64
	if req != nil {
		fromStr = req.GetFrom()
		toStr = req.GetTo()
		groupByRaw = req.GetGroupBy()
		page = req.GetPage()
		limit = req.GetLimit()
		if req.LocationId != nil {
			if *req.LocationId <= 0 {
				return nil, onekiterrors.New(http.StatusBadRequest, "Invalid location_id")
			}
			id := *req.LocationId
			locationID = &id
		}
	}

	groupBy, err := domain.ParseRegisterWasteGroupBy(groupByRaw)
	if err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "Invalid group_by; expected product or location")
	}

	report, err := a.Service.GetRegisterWasteCostReport(ctx, businessID, domain.WasteCostQuery{
		From:       fromStr,
		To:         toStr,
		LocationID: locationID,
		GroupBy:    groupBy,
		Page:       page,
		Limit:      limit,
	})
	if err != nil {
		switch {
		case errors.Is(err, domain.ErrRegisterLocationNotFound):
			return nil, onekiterrors.New(http.StatusNotFound, "Location not found")
		case errors.Is(err, domain.ErrRegisterInvalidDateRange):
			return nil, onekiterrors.New(http.StatusBadRequest, "Invalid date range")
		case errors.Is(err, domain.ErrRegisterInvalidGroupBy):
			return nil, onekiterrors.New(http.StatusBadRequest, "Invalid group_by")
		default:
			return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to load waste cost report")
		}
	}

	groups := make([]*insightsregisterv1.WasteCostGroup, 0, len(report.Groups))
	for _, g := range report.Groups {
		item := &insightsregisterv1.WasteCostGroup{
			Key:                   g.Key,
			Label:                 g.Label,
			IsUnassigned:          g.IsUnassigned,
			EntryCount:            clampInt32(g.EntryCount),
			Totals:                toProtoCurrencyAmounts(g.Totals),
			MissingCostEntryCount: clampInt32(g.MissingCostEntryCount),
			EstimatedEntryCount:   clampInt32(g.EstimatedEntryCount),
		}
		if g.Unit != "" {
			u := g.Unit
			item.Unit = &u
		}
		if g.HasQuantity {
			q := g.FormattedQuantity()
			item.Quantity = &q
		}
		groups = append(groups, item)
	}

	return &insightsregisterv1.GetWasteCostReportResponse{
		From:                          report.From,
		To:                            report.To,
		Timezone:                      report.Timezone,
		GroupBy:                       string(report.GroupBy),
		EntryCount:                    clampInt32(report.EntryCount),
		Totals:                        toProtoCurrencyAmounts(report.Totals),
		IsEstimated:                   report.IsEstimated,
		CostLayerEntryCount:           clampInt32(report.CostLayerEntryCount),
		FallbackProductCostEntryCount: clampInt32(report.FallbackProductCostCount),
		MissingCostEntryCount:         clampInt32(report.MissingCostEntryCount),
		Groups:                        groups,
		Pagination:                    paginationResponse(report.Page, report.Limit, report.TotalGroups),
	}, nil
}

func toProtoDrawerCurrencyDifferences(items []domain.DrawerCurrencyDifference) []*insightsregisterv1.DrawerCurrencyDifference {
	out := make([]*insightsregisterv1.DrawerCurrencyDifference, 0, len(items))
	for _, item := range items {
		out = append(out, &insightsregisterv1.DrawerCurrencyDifference{
			Currency:    item.Currency,
			MinorUnits:  clampInt32(int64(item.MinorUnits)),
			OverAmount:  item.OverAmount.Format(item.MinorUnits),
			ShortAmount: item.ShortAmount.Format(item.MinorUnits),
			NetAmount:   item.NetAmount.Format(item.MinorUnits),
			OverCount:   clampInt32(item.OverCount),
			ShortCount:  clampInt32(item.ShortCount),
			ExactCount:  clampInt32(item.ExactCount),
		})
	}
	return out
}

func toProtoCurrencyAmounts(totals []domain.CurrencyTotal) []*insightsregisterv1.CurrencyAmount {
	out := make([]*insightsregisterv1.CurrencyAmount, 0, len(totals))
	for _, t := range totals {
		out = append(out, &insightsregisterv1.CurrencyAmount{
			Currency:   t.Currency,
			Amount:     t.Amount.Format(t.MinorUnits),
			MinorUnits: clampInt32(int64(t.MinorUnits)),
		})
	}
	return out
}

func clampInt32(v int64) int32 {
	if v > math.MaxInt32 {
		return math.MaxInt32
	}
	if v < math.MinInt32 {
		return math.MinInt32
	}
	return int32(v)
}
