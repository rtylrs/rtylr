package api

import (
	"context"
	"errors"
	"net/http"
	"strconv"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/application"
	"github.com/voxire/onion/internal/modules/pos/sessions/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	possessionv1 "github.com/voxire/voxie/gen/go/pos/session/v1"
)

type SessionAPI struct {
	Service *application.Service
}

func NewSessionAPI(service *application.Service) *SessionAPI {
	return &SessionAPI{Service: service}
}

func (a *SessionAPI) ListSessions(ctx context.Context, _ *possessionv1.ListSessionsRequest) (*possessionv1.ListSessionsResponse, error) {
	businessID, err := requireSessionPermission(ctx, "pos:orders:view")
	if err != nil {
		return nil, err
	}

	sessions, listErr := a.Service.List(ctx, businessID)
	if listErr != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list sessions")
	}

	payloads := make([]*possessionv1.Session, len(sessions))
	for i, s := range sessions {
		payloads[i] = toProtoSession(s)
	}
	return &possessionv1.ListSessionsResponse{Sessions: payloads}, nil
}

func (a *SessionAPI) GetCurrentSession(ctx context.Context, _ *possessionv1.GetCurrentSessionRequest) (*possessionv1.GetCurrentSessionResponse, error) {
	businessID, err := requireSessionPermission(ctx, "pos:orders:view")
	if err != nil {
		return nil, err
	}

	device := authPkg.DeviceCtx(ctx)
	sessions, listErr := a.Service.List(ctx, businessID)
	if listErr != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to get current session")
	}

	for _, s := range sessions {
		if s.Status != "open" {
			continue
		}
		if s.StaffID != nil && *s.StaffID == device.User.UserID {
			return &possessionv1.GetCurrentSessionResponse{Session: toProtoCurrentSession(s)}, nil
		}
	}
	return &possessionv1.GetCurrentSessionResponse{}, nil
}

func (a *SessionAPI) GetSession(ctx context.Context, req *possessionv1.GetSessionRequest) (*possessionv1.GetSessionResponse, error) {
	businessID, err := requireSessionPermission(ctx, "pos:orders:view")
	if err != nil {
		return nil, err
	}
	if req.GetId() <= 0 {
		return nil, onekiterrors.New(http.StatusBadRequest, "Invalid session ID")
	}

	session, getErr := a.Service.Get(ctx, businessID, req.GetId())
	if getErr != nil {
		if errors.Is(getErr, domain.ErrSessionNotFound) {
			return nil, onekiterrors.New(http.StatusNotFound, "Session not found")
		}
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to get session")
	}
	return &possessionv1.GetSessionResponse{Session: toProtoSession(*session)}, nil
}

func (a *SessionAPI) OpenSession(ctx context.Context, req *possessionv1.OpenSessionRequest) (*possessionv1.OpenSessionResponse, error) {
	businessID, err := requireSessionPermission(ctx, "pos:orders:create")
	if err != nil {
		return nil, err
	}

	locationID := req.GetLocationId()
	device := authPkg.DeviceCtx(ctx)
	// A cashier opens a drawer only at a branch on their assignment. One with
	// no branch is business wide; owner and admin hold every branch.
	if !authPkg.HasScopedAppPermission(device.User, authorization.AppPOS, "pos:orders:create", "pos_location", strconv.FormatInt(locationID, 10)) {
		return nil, onekiterrors.PermissionDenied()
	}
	// The drawer belongs to the authenticated operator; never trust a client
	// supplied staff_id to open a session as another cashier.
	staffID := device.User.UserID
	id, openErr := a.Service.Open(ctx, domain.OpenSessionInput{
		OwnerID:      device.User.UserID,
		BusinessID:   businessID,
		LocationID:   &locationID,
		StaffID:      &staffID,
		OpeningFloat: req.GetOpeningFloat(),
	})
	if openErr != nil {
		if errors.Is(openErr, domain.ErrSessionAlreadyOpen) {
			return nil, onekiterrors.New(http.StatusConflict, "A register session is already open")
		}
		if errors.Is(openErr, domain.ErrLocationNotFound) {
			return nil, onekiterrors.New(http.StatusNotFound, "Location not found")
		}
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to open session")
	}
	return &possessionv1.OpenSessionResponse{SessionId: id, Message: "Session opened successfully"}, nil
}

func (a *SessionAPI) CloseSession(ctx context.Context, req *possessionv1.CloseSessionRequest) (*possessionv1.CloseSessionResponse, error) {
	businessID, err := requireSessionPermission(ctx, "pos:orders:create")
	if err != nil {
		return nil, err
	}

	device := authPkg.DeviceCtx(ctx)
	counts := make([]domain.CurrencyCount, 0, len(req.GetCounts()))
	for _, count := range req.GetCounts() {
		if count == nil {
			continue
		}
		counted, err := currency.AmountFromFloat64(count.GetCounted())
		if err != nil {
			return nil, onekiterrors.New(http.StatusBadRequest, "A count has more decimals than its currency takes")
		}
		counts = append(counts, domain.CurrencyCount{Currency: count.GetCurrency(), Counted: counted})
	}
	recorded, closeErr := a.Service.Close(ctx, domain.CloseSessionInput{
		ID:           req.GetId(),
		OwnerID:      device.User.UserID,
		BusinessID:   businessID,
		StaffID:      device.User.UserID,
		ClosingFloat: req.GetClosingFloat(),
		Counts:       counts,
	})
	if closeErr != nil {
		if errors.Is(closeErr, domain.ErrSessionNotFound) {
			return nil, onekiterrors.New(http.StatusNotFound, "Session not found or already closed")
		}
		if errors.Is(closeErr, domain.ErrInvalidClose) {
			return nil, onekiterrors.New(http.StatusBadRequest, closeErr.Error())
		}
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to close session")
	}
	out := make([]*possessionv1.CloseCurrencyCount, 0, len(recorded))
	for _, count := range recorded {
		item := &possessionv1.CloseCurrencyCount{Currency: count.Currency, Expected: count.Expected.Float64()}
		if count.Counted != nil {
			counted := count.Counted.Float64()
			item.Counted = &counted
		}
		if count.Difference != nil {
			difference := count.Difference.Float64()
			item.Difference = &difference
		}
		out = append(out, item)
	}
	return &possessionv1.CloseSessionResponse{Message: "Session closed successfully", Counts: out}, nil
}

// GetSessionCash returns what a session's drawer should hold. The same
// permission as closing, and a staff caller reads only their own session.
func (a *SessionAPI) GetSessionCash(ctx context.Context, req *possessionv1.GetSessionCashRequest) (*possessionv1.GetSessionCashResponse, error) {
	businessID, err := requireSessionPermission(ctx, "pos:orders:create")
	if err != nil {
		return nil, err
	}
	device := authPkg.DeviceCtx(ctx)
	cash, cashErr := a.Service.Cash(ctx, businessID, device.User.UserID, req.GetId())
	if cashErr != nil {
		if errors.Is(cashErr, domain.ErrSessionNotFound) {
			return nil, onekiterrors.New(http.StatusNotFound, "Session not found")
		}
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to load session cash")
	}
	others := make([]*possessionv1.DrawerCurrencyCash, 0, len(cash.OtherCurrencies))
	for _, other := range cash.OtherCurrencies {
		others = append(others, &possessionv1.DrawerCurrencyCash{
			Currency:     other.Currency,
			CashIn:       other.In.Float64(),
			CashOut:      other.Out.Float64(),
			ExpectedCash: other.Expected().Float64(),
		})
	}
	sessionCurrency := cash.Currency
	return &possessionv1.GetSessionCashResponse{Cash: &possessionv1.SessionCash{
		Currency:        &sessionCurrency,
		OtherCurrencies: others,
		OpeningFloat:    cash.OpeningFloat.Float64(),
		CashSales:       cash.CashSales.Float64(),
		CashRefunds:     cash.CashRefunds.Float64(),
		SwapsIn:         ptrFloat(cash.SwapsIn.Float64()),
		SwapsOut:        ptrFloat(cash.SwapsOut.Float64()),
		Drops:           cash.Drops.Float64(),
		PaidIns:         cash.PaidIns.Float64(),
		PaidOuts:        cash.PaidOuts.Float64(),
		ExpectedCash:    cash.Expected().Float64(),
	}}, nil
}

// requireSessionPermission guards every session endpoint. A register session
// is drawer data, so like cash movements it also needs a POS location; owner
// and admin hold every location.
func requireSessionPermission(ctx context.Context, permission string) (int64, error) {
	device := authPkg.DeviceCtx(ctx)
	if device.User == nil ||
		!authPkg.HasAppPermission(device.User, authorization.AppPOS, permission) ||
		!authPkg.HasAnyAppScope(device.User, authorization.AppPOS) {
		return 0, onekiterrors.PermissionDenied()
	}
	businessID, bizErr := tenant.ResolveBusinessID(ctx, device.User.BusinessID, device.User.UserID)
	if bizErr != nil {
		return 0, onekiterrors.PermissionDenied()
	}
	return businessID, nil
}

func toProtoCurrentSession(s domain.Session) *possessionv1.CurrentSession {
	locationID := int64(0)
	if s.LocationID != nil {
		locationID = *s.LocationID
	}
	staffID := int64(0)
	if s.StaffID != nil {
		staffID = *s.StaffID
	}

	p := &possessionv1.CurrentSession{
		Id:          s.ID,
		OwnerId:     s.OwnerID,
		LocationId:  locationID,
		StaffId:     staffID,
		Status:      s.Status,
		OpeningCash: s.OpeningFloat,
		ClosingCash: s.ClosingFloat,
		TotalSales:  s.TotalSales,
		OpenedAt:    s.OpenedAt.Format("2006-01-02T15:04:05Z"),
	}
	if s.ClosedAt != nil {
		closedAt := s.ClosedAt.Format("2006-01-02T15:04:05Z")
		p.ClosedAt = &closedAt
	}
	return p
}

func toProtoSession(s domain.Session) *possessionv1.Session {
	p := &possessionv1.Session{
		Id:           s.ID,
		OwnerId:      s.OwnerID,
		LocationId:   s.LocationID,
		StaffId:      s.StaffID,
		OpeningFloat: s.OpeningFloat,
		ClosingFloat: s.ClosingFloat,
		TotalSales:   s.TotalSales,
		Status:       s.Status,
		OpenedAt:     s.OpenedAt.Format("2006-01-02T15:04:05Z"),
		CreatedAt:    s.CreatedAt.Format("2006-01-02T15:04:05Z"),
	}
	if s.ClosedAt != nil {
		closedAt := s.ClosedAt.Format("2006-01-02T15:04:05Z")
		p.ClosedAt = &closedAt
	}
	return p
}

func ptrFloat(value float64) *float64 {
	return &value
}
