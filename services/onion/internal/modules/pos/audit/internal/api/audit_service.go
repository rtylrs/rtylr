package api

import (
	"context"
	"net/http"
	"strconv"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/pos/audit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/audit/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/cursor"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
	"github.com/voxire/onion/internal/platform/tenant"
	posauditv1 "github.com/voxire/voxie/gen/go/pos/audit/v1"
)

// HistoryPermission lets a reader see everyone's History: at one location
// when held for that location, everywhere when held business wide.
const HistoryPermission = "pos:history:view"

// ownWindow is how far back a reader without HistoryPermission sees their own
// lines: their shift, which a PIN sign-in never outlasts.
const ownWindow = 24 * time.Hour

// TillIdentifier resolves who is acting at a till: the PIN employee whose
// token the request carries, else the device account.
type TillIdentifier interface {
	Identify(ctx context.Context, device *authPkg.AuthUser, businessID, locationID int64, rawToken string, occurredAt time.Time) (posoperator.Actor, *authPkg.AuthUser, error)
}

type AuditAPI struct {
	Service *application.Service
	Till    TillIdentifier
	now     func() time.Time
}

func NewAuditAPI(service *application.Service, till TillIdentifier) *AuditAPI {
	return &AuditAPI{Service: service, Till: till, now: time.Now}
}

func (a *AuditAPI) ListAudit(ctx context.Context, req *posauditv1.ListAuditRequest) (*posauditv1.ListAuditResponse, error) {
	device := authPkg.DeviceCtx(ctx).User
	if device == nil {
		return nil, onekiterrors.PermissionDenied()
	}
	businessID, err := tenant.ResolveBusinessID(ctx, device.BusinessID, device.UserID)
	if err != nil {
		return nil, onekiterrors.PermissionDenied()
	}

	filter, err := parseFilter(req)
	if err != nil {
		return nil, err
	}
	filter.BusinessID = businessID

	// Every id is checked against the business: another business's location
	// or register is answered as not found, whatever the reader may do.
	if req.GetLocationId() > 0 || filter.TerminalID != nil {
		inBusiness, placeErr := a.Service.PlacesInBusiness(ctx, businessID, req.GetLocationId(), filter.TerminalID)
		if placeErr != nil {
			return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list History")
		}
		if !inBusiness {
			return nil, onekiterrors.New(http.StatusNotFound, "Location or register not found")
		}
	}

	visibility, err := a.scope(ctx, device, businessID, req.GetLocationId(), &filter)
	if err != nil {
		return nil, err
	}

	page, listErr := a.Service.ListPage(ctx, filter)
	if listErr != nil {
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list History")
	}

	payloads := make([]*posauditv1.AuditLog, len(page.Logs))
	for i, l := range page.Logs {
		payloads[i] = toProtoAuditLog(l)
	}
	return &posauditv1.ListAuditResponse{Logs: payloads, NextCursor: page.NextCursor, Scope: string(visibility)}, nil
}

// scope decides what the reader may see and narrows the filter to it. Without
// a location the reader needs History everywhere. At a till the PIN employee
// (or the device account) sees the location with HistoryPermission there,
// otherwise only their own recent lines if they can use the Register there.
func (a *AuditAPI) scope(ctx context.Context, device *authPkg.AuthUser, businessID, locationID int64, filter *domain.AuditLogFilter) (domain.Visibility, error) {
	if locationID <= 0 {
		// A PIN sign-in reads as the PIN employee, whose sign-in is for one
		// location: the device account's own reach never stands in for theirs.
		if posoperator.TokenFrom(ctx) != "" {
			return "", onekiterrors.New(http.StatusBadRequest, "location_id is required with a PIN sign-in")
		}
		if !authPkg.HasBusinessWideAppPermission(device, authorization.AppPOS, HistoryPermission) {
			return "", onekiterrors.PermissionDenied()
		}
		return domain.VisibilityBusiness, nil
	}
	if a.Till == nil {
		return "", onekiterrors.PermissionDenied()
	}
	actor, user, err := a.Till.Identify(ctx, device, businessID, locationID, posoperator.TokenFrom(ctx), time.Time{})
	if err != nil {
		return "", err
	}
	filter.BranchID = &locationID
	if authPkg.HasScopedAppPermission(user, authorization.AppPOS, HistoryPermission, "pos_location", strconv.FormatInt(locationID, 10)) {
		return domain.VisibilityLocation, nil
	}
	if !posoperator.CanUseRegisterAt(user, locationID) {
		return "", onekiterrors.PermissionDenied()
	}
	employeeID := actor.EmployeeID
	filter.EmployeeID = &employeeID
	if earliest := a.now().Add(-ownWindow); filter.From.Before(earliest) {
		filter.From = earliest
	}
	return domain.VisibilityOwn, nil
}

func parseFilter(req *posauditv1.ListAuditRequest) (domain.AuditLogFilter, error) {
	from, err := time.Parse(time.RFC3339, strings.TrimSpace(req.GetFrom()))
	if err != nil {
		return domain.AuditLogFilter{}, onekiterrors.New(http.StatusBadRequest, "from must be an RFC 3339 time")
	}
	to, err := time.Parse(time.RFC3339, strings.TrimSpace(req.GetTo()))
	if err != nil {
		return domain.AuditLogFilter{}, onekiterrors.New(http.StatusBadRequest, "to must be an RFC 3339 time")
	}
	if !to.After(from) {
		return domain.AuditLogFilter{}, onekiterrors.New(http.StatusBadRequest, "to must be after from")
	}
	filter := domain.AuditLogFilter{From: from.UTC(), To: to.UTC(), Limit: req.GetLimit()}
	if v := req.GetTerminalId(); v > 0 {
		filter.TerminalID = &v
	}
	if v := req.GetEmployeeId(); v > 0 {
		filter.EmployeeID = &v
	}
	if v := strings.TrimSpace(req.GetGroup()); v != "" {
		if !domain.Groups[v] {
			return domain.AuditLogFilter{}, onekiterrors.New(http.StatusBadRequest, "Unknown History group")
		}
		filter.Group = &v
	}
	if v := strings.TrimSpace(req.GetAction()); v != "" {
		filter.Action = &v
	}
	if v := strings.TrimSpace(req.GetEntityType()); v != "" {
		filter.EntityType = &v
	}
	if token := strings.TrimSpace(req.GetCursor()); token != "" {
		boundary, decodeErr := cursor.DecodeCreatedAtID(token)
		if decodeErr != nil {
			return domain.AuditLogFilter{}, onekiterrors.New(http.StatusBadRequest, "Invalid cursor")
		}
		filter.CursorCreatedAt = &boundary.CreatedAt
		filter.CursorID = &boundary.ID
	}
	return filter, nil
}

func toProtoAuditLog(l domain.AuditLog) *posauditv1.AuditLog {
	p := &posauditv1.AuditLog{
		Id:               l.ID,
		BusinessId:       l.BusinessID,
		BranchId:         l.BranchID,
		TerminalId:       l.TerminalID,
		SessionId:        l.SessionID,
		EmployeeId:       l.EmployeeID,
		EmployeeName:     l.EmployeeName,
		PosUserId:        l.PosUserID,
		RecordedByUserId: l.RecordedByUserID,
		Action:           l.Action,
		EntityType:       l.EntityType,
		EntityId:         l.EntityID,
		CorrectsId:       l.CorrectsID,
		IpAddress:        l.IPAddress,
		Reason:           optionalText(l.Reason),
		Note:             optionalText(l.Note),
		BeforeState:      optionalText(string(l.BeforeState)),
		AfterState:       optionalText(string(l.AfterState)),
		CreatedAt:        l.CreatedAt.UTC().Format(time.RFC3339),
	}
	if l.Details != nil {
		s := string(*l.Details)
		p.Details = &s
	}
	return p
}

func optionalText(value string) *string {
	if value == "" {
		return nil
	}
	return &value
}
