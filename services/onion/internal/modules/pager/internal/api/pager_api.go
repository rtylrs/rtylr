// Package api serves the order pager over the pager.v1 OneKit contract.
package api

import (
	"context"
	"errors"
	"time"

	"github.com/voxire/onion/internal/modules/pager/internal/application"
	"github.com/voxire/onion/internal/modules/pager/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	pagerv1 "github.com/voxire/voxie/gen/go/pager/v1"
)

// PagerAPI implements pagerv1.PagerServiceServer. The public methods identify
// a venue by its slug or a ticket by its token and never return a ticket id;
// the staff methods act on the signed-in caller's business only.
type PagerAPI struct {
	Service *application.Service
}

var _ pagerv1.PagerServiceServer = (*PagerAPI)(nil)

func (a *PagerAPI) GetPublicVenue(ctx context.Context, req *pagerv1.GetPublicVenueRequest) (*pagerv1.GetPublicVenueResponse, error) {
	venue, settings, err := a.Service.PublicVenue(ctx, req.GetSlug())
	if err != nil {
		return nil, publicError(ctx, "get public venue", err)
	}
	return &pagerv1.GetPublicVenueResponse{
		Name:            venue.Name,
		LogoUrl:         venue.LogoURL,
		Enabled:         settings.Enabled,
		CustomerNumbers: settings.CustomerNumbers,
	}, nil
}

func (a *PagerAPI) ScanTicket(ctx context.Context, req *pagerv1.ScanTicketRequest) (*pagerv1.ScanTicketResponse, error) {
	ticket, err := a.Service.Scan(ctx, req.GetSlug())
	if err != nil {
		return nil, publicError(ctx, "scan ticket", err)
	}
	return &pagerv1.ScanTicketResponse{
		PublicToken: ticket.PublicToken,
		Code:        shownCode(ticket),
		Status:      ticket.Status,
	}, nil
}

func (a *PagerAPI) JoinTicket(ctx context.Context, req *pagerv1.JoinTicketRequest) (*pagerv1.JoinTicketResponse, error) {
	ticket, err := a.Service.JoinByNumber(ctx, req.GetSlug(), req.GetNumber())
	if err != nil {
		return nil, publicError(ctx, "join ticket", err)
	}
	return &pagerv1.JoinTicketResponse{
		PublicToken: ticket.PublicToken,
		Label:       ticket.Label,
		Status:      ticket.Status,
	}, nil
}

func (a *PagerAPI) GetPublicTicket(ctx context.Context, req *pagerv1.GetPublicTicketRequest) (*pagerv1.GetPublicTicketResponse, error) {
	view, err := a.Service.PublicTicket(ctx, req.GetPublicToken())
	if err != nil {
		return nil, publicError(ctx, "get public ticket", err)
	}
	return &pagerv1.GetPublicTicketResponse{
		Label:           view.Ticket.Label,
		LabelKind:       view.Ticket.LabelKind,
		Code:            shownCode(view.Ticket),
		Status:          view.Ticket.Status,
		VenueName:       view.VenueName,
		VenueLogoUrl:    view.VenueLogoURL,
		Ahead:           int32(view.Ahead),
		ReadyAt:         timestamp(view.Ticket.ReadyAt),
		RemindedAt:      timestamp(view.Ticket.RemindedAt),
		AcknowledgedAt:  timestamp(view.Ticket.AcknowledgedAt),
		ExpectedReadyAt: timestamp(view.Ticket.ExpectedReadyAt),
		ReviewUrl:       view.ReviewURL,
		Ringtone:        view.Ringtone,
		ServerTime:      timestamp(view.ServerTime),
		OrderStatus:     view.Ticket.OrderStatus,
		Source:          view.Ticket.Source,
		AlertAt:         timestamp(view.Ticket.AlertAt),
		CancelReason:    view.Ticket.CancelReason,
	}, nil
}

func (a *PagerAPI) AcknowledgeTicket(ctx context.Context, req *pagerv1.AcknowledgeTicketRequest) (*pagerv1.AcknowledgeTicketResponse, error) {
	if err := a.Service.Acknowledge(ctx, req.GetPublicToken()); err != nil {
		return nil, publicError(ctx, "acknowledge ticket", err)
	}
	return &pagerv1.AcknowledgeTicketResponse{}, nil
}

func (a *PagerAPI) GetPushKey(_ context.Context, _ *pagerv1.GetPushKeyRequest) (*pagerv1.GetPushKeyResponse, error) {
	return &pagerv1.GetPushKeyResponse{PublicKey: a.Service.PushKey()}, nil
}

func (a *PagerAPI) SubscribePush(ctx context.Context, req *pagerv1.SubscribePushRequest) (*pagerv1.SubscribePushResponse, error) {
	err := a.Service.SubscribePush(ctx, req.GetPublicToken(), domain.PushSubscription{
		Endpoint: req.GetEndpoint(),
		P256dh:   req.GetP256dh(),
		Auth:     req.GetAuth(),
	})
	if err != nil {
		return nil, publicError(ctx, "subscribe push", err)
	}
	return &pagerv1.SubscribePushResponse{}, nil
}

func (a *PagerAPI) ListTickets(ctx context.Context, _ *pagerv1.ListTicketsRequest) (*pagerv1.ListTicketsResponse, error) {
	businessID, err := staffBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	tickets, readAt, err := a.Service.ListOpen(ctx, businessID)
	if err != nil {
		return nil, publicError(ctx, "list tickets", err)
	}
	settings, err := a.Service.Settings(ctx, businessID)
	if err != nil {
		return nil, publicError(ctx, "list tickets", err)
	}
	out := make([]*pagerv1.Ticket, 0, len(tickets))
	for _, ticket := range tickets {
		out = append(out, toTicket(ticket))
	}
	resp := &pagerv1.ListTicketsResponse{
		Tickets:          out,
		ServerTime:       timestamp(readAt),
		CanManageOrders:  canManageOrders(ctx),
		BusyExtraMinutes: int32(settings.BusyExtraAt(readAt)),
	}
	if resp.BusyExtraMinutes > 0 {
		resp.BusyUntil = timestamp(settings.BusyUntil)
	}
	return resp, nil
}

func (a *PagerAPI) LabelTicket(ctx context.Context, req *pagerv1.LabelTicketRequest) (*pagerv1.LabelTicketResponse, error) {
	ticket, err := a.move(ctx, "label ticket", req.GetId(), func(ctx context.Context, businessID, id int64) (domain.Ticket, error) {
		return a.Service.Label(ctx, businessID, id, req.GetLabel(), intOrNil(req.PrepMinutes))
	})
	if err != nil {
		return nil, err
	}
	return &pagerv1.LabelTicketResponse{Ticket: ticket}, nil
}

func (a *PagerAPI) MarkReady(ctx context.Context, req *pagerv1.MarkReadyRequest) (*pagerv1.MarkReadyResponse, error) {
	ticket, err := a.move(ctx, "mark ready", req.GetId(), a.orderGuarded(a.Service.MarkReady))
	if err != nil {
		return nil, err
	}
	return &pagerv1.MarkReadyResponse{Ticket: ticket}, nil
}

func (a *PagerAPI) RemindTicket(ctx context.Context, req *pagerv1.RemindTicketRequest) (*pagerv1.RemindTicketResponse, error) {
	ticket, err := a.move(ctx, "remind ticket", req.GetId(), a.orderGuarded(a.Service.Remind))
	if err != nil {
		return nil, err
	}
	return &pagerv1.RemindTicketResponse{Ticket: ticket}, nil
}

func (a *PagerAPI) UndoReady(ctx context.Context, req *pagerv1.UndoReadyRequest) (*pagerv1.UndoReadyResponse, error) {
	ticket, err := a.move(ctx, "undo ready", req.GetId(), a.orderGuarded(a.Service.UndoReady))
	if err != nil {
		return nil, err
	}
	return &pagerv1.UndoReadyResponse{Ticket: ticket}, nil
}

func (a *PagerAPI) CollectTicket(ctx context.Context, req *pagerv1.CollectTicketRequest) (*pagerv1.CollectTicketResponse, error) {
	ticket, err := a.move(ctx, "collect ticket", req.GetId(), a.orderGuarded(a.Service.Collect))
	if err != nil {
		return nil, err
	}
	return &pagerv1.CollectTicketResponse{Ticket: ticket}, nil
}

// OpenOrderTicket is for staff who can take orders: it opens the ticket a
// counter order's QR leads to.
func (a *PagerAPI) OpenOrderTicket(ctx context.Context, req *pagerv1.OpenOrderTicketRequest) (*pagerv1.OpenOrderTicketResponse, error) {
	businessID, err := staffBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	if !canManageOrders(ctx) {
		return nil, onekiterrors.PermissionDenied()
	}
	ticket, err := a.Service.OpenCounterOrderTicket(ctx, businessID, req.GetOrderId())
	if err != nil {
		return nil, publicError(ctx, "open order ticket", err)
	}
	return &pagerv1.OpenOrderTicketResponse{Ticket: toTicket(ticket), PublicToken: ticket.PublicToken}, nil
}

func (a *PagerAPI) SetOrderStatus(ctx context.Context, req *pagerv1.SetOrderStatusRequest) (*pagerv1.SetOrderStatusResponse, error) {
	if !canManageOrders(ctx) {
		return nil, onekiterrors.PermissionDenied()
	}
	reason := ""
	if req.Reason != nil {
		reason = *req.Reason
	}
	ticket, err := a.move(ctx, "set order status", req.GetId(), func(ctx context.Context, businessID, id int64) (domain.Ticket, error) {
		return a.Service.SetOrderStatus(ctx, businessID, id, req.GetStatus(), reason)
	})
	if err != nil {
		return nil, err
	}
	return &pagerv1.SetOrderStatusResponse{Ticket: ticket}, nil
}

func (a *PagerAPI) SetTicketEta(ctx context.Context, req *pagerv1.SetTicketEtaRequest) (*pagerv1.SetTicketEtaResponse, error) {
	ticket, err := a.move(ctx, "set ticket eta", req.GetId(), a.orderGuarded(func(ctx context.Context, businessID, id int64) (domain.Ticket, error) {
		return a.Service.SetEta(ctx, businessID, id, int(req.GetMinutes()))
	}))
	if err != nil {
		return nil, err
	}
	return &pagerv1.SetTicketEtaResponse{Ticket: ticket}, nil
}

// SetBusyMode is for staff who run orders, not only owners and admins: whoever
// is on the floor when the queue builds up can slow the estimates down.
func (a *PagerAPI) SetBusyMode(ctx context.Context, req *pagerv1.SetBusyModeRequest) (*pagerv1.SetBusyModeResponse, error) {
	businessID, err := staffBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	if !canManageOrders(ctx) {
		return nil, onekiterrors.PermissionDenied()
	}
	extra := int(req.GetExtraMinutes())
	settings, err := a.Service.UpdateSettings(ctx, businessID, application.SettingsPatch{
		BusyExtraMinutes: &extra,
		BusyForMinutes:   intOrNil(req.ForMinutes),
	})
	if err != nil {
		return nil, publicError(ctx, "set busy mode", err)
	}
	resp := &pagerv1.SetBusyModeResponse{BusyExtraMinutes: int32(settings.BusyExtraMinutes)}
	if settings.BusyExtraMinutes > 0 {
		resp.BusyUntil = timestamp(settings.BusyUntil)
	}
	return resp, nil
}

// orderGuarded lets any member move a walk-in ticket, but a ticket that
// follows a POS order moves the order, which takes the Portal order permission.
func (a *PagerAPI) orderGuarded(apply func(ctx context.Context, businessID, id int64) (domain.Ticket, error)) func(ctx context.Context, businessID, id int64) (domain.Ticket, error) {
	return func(ctx context.Context, businessID, id int64) (domain.Ticket, error) {
		follows, err := a.Service.FollowsOrder(ctx, businessID, id)
		if err != nil {
			return domain.Ticket{}, err
		}
		if follows && !canManageOrders(ctx) {
			return domain.Ticket{}, errPermissionDenied
		}
		return apply(ctx, businessID, id)
	}
}

// move runs one staff action on a ticket of the caller's business.
func (a *PagerAPI) move(ctx context.Context, action string, id int64, apply func(ctx context.Context, businessID, id int64) (domain.Ticket, error)) (*pagerv1.Ticket, error) {
	businessID, err := staffBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	ticket, err := apply(ctx, businessID, id)
	if errors.Is(err, errPermissionDenied) {
		return nil, onekiterrors.PermissionDenied()
	}
	if err != nil {
		return nil, publicError(ctx, action, err)
	}
	return toTicket(ticket), nil
}

func (a *PagerAPI) GetSettings(ctx context.Context, _ *pagerv1.GetSettingsRequest) (*pagerv1.GetSettingsResponse, error) {
	businessID, err := staffBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	settings, err := a.Service.Settings(ctx, businessID)
	if err != nil {
		return nil, publicError(ctx, "get settings", err)
	}
	return &pagerv1.GetSettingsResponse{
		Enabled:          settings.Enabled,
		LabelMode:        settings.LabelMode,
		ReviewUrl:        settings.ReviewURL,
		PrepMinutes:      int32(settings.PrepMinutes),
		CustomerNumbers:  settings.CustomerNumbers,
		Ringtone:         settings.Ringtone,
		MenuOrders:       settings.MenuOrders,
		MenuOrderTypes:   settings.MenuOrderTypes,
		CounterOrders:    settings.CounterOrders,
		OrdersPer15min:   int32(settings.OrdersPer15Min),
		BusyExtraMinutes: int32(settings.BusyExtraMinutes),
		BusyUntil:        timestamp(settings.BusyUntil),
	}, nil
}

// UpdateSettings requires business owner/admin status or pos:pager:manage:
// turning the pager on publishes the business's name and logo on an anonymous page.
func (a *PagerAPI) UpdateSettings(ctx context.Context, req *pagerv1.UpdateSettingsRequest) (*pagerv1.UpdateSettingsResponse, error) {
	businessID, err := staffBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	if !canManageSettings(ctx) {
		return nil, onekiterrors.PermissionDenied()
	}
	settings, err := a.Service.UpdateSettings(ctx, businessID, application.SettingsPatch{
		Enabled:          req.Enabled,
		LabelMode:        req.LabelMode,
		ReviewURL:        req.ReviewUrl,
		PrepMinutes:      intOrNil(req.PrepMinutes),
		CustomerNumbers:  req.CustomerNumbers,
		Ringtone:         req.Ringtone,
		MenuOrders:       req.MenuOrders,
		MenuOrderTypes:   req.MenuOrderTypes,
		CounterOrders:    req.CounterOrders,
		OrdersPer15Min:   intOrNil(req.OrdersPer15min),
		BusyExtraMinutes: intOrNil(req.BusyExtraMinutes),
		BusyForMinutes:   intOrNil(req.BusyForMinutes),
	})
	if err != nil {
		return nil, publicError(ctx, "update settings", err)
	}
	return &pagerv1.UpdateSettingsResponse{
		Enabled:          settings.Enabled,
		LabelMode:        settings.LabelMode,
		ReviewUrl:        settings.ReviewURL,
		PrepMinutes:      int32(settings.PrepMinutes),
		CustomerNumbers:  settings.CustomerNumbers,
		Ringtone:         settings.Ringtone,
		MenuOrders:       settings.MenuOrders,
		MenuOrderTypes:   settings.MenuOrderTypes,
		CounterOrders:    settings.CounterOrders,
		OrdersPer15min:   int32(settings.OrdersPer15Min),
		BusyExtraMinutes: int32(settings.BusyExtraMinutes),
		BusyUntil:        timestamp(settings.BusyUntil),
	}, nil
}

// GetStats is for any member of the business, like the board itself.
func (a *PagerAPI) GetStats(ctx context.Context, req *pagerv1.GetStatsRequest) (*pagerv1.GetStatsResponse, error) {
	businessID, err := staffBusinessID(ctx)
	if err != nil {
		return nil, err
	}
	days := 0
	if req.Days != nil {
		days = int(*req.Days)
	}
	stats, err := a.Service.Stats(ctx, businessID, days)
	if err != nil {
		return nil, publicError(ctx, "get stats", err)
	}
	byHour := make([]int32, len(stats.ByHour))
	for hour, orders := range stats.ByHour {
		byHour[hour] = int32(orders)
	}
	byDay := make([]*pagerv1.DayCount, 0, len(stats.ByDay))
	for _, day := range stats.ByDay {
		byDay = append(byDay, &pagerv1.DayCount{Date: day.Date, Orders: int32(day.Orders)})
	}
	return &pagerv1.GetStatsResponse{
		Days:               int32(stats.Days),
		Timezone:           stats.Timezone,
		Orders:             int32(stats.Orders),
		ReadyOrders:        int32(stats.ReadyOrders),
		AvgWaitSeconds:     seconds(stats.AvgWait),
		MedianWaitSeconds:  seconds(stats.MedianWait),
		LongestWaitSeconds: seconds(stats.LongestWait),
		ByHour:             byHour,
		ByDay:              byDay,
	}, nil
}

func seconds(d time.Duration) int32 {
	return int32(d.Round(time.Second) / time.Second)
}

func intOrNil(value *int32) *int {
	if value == nil {
		return nil
	}
	n := int(*value)
	return &n
}

// staffBusinessID is the business of the signed-in caller, verified against
// their current membership. It is the only source of a staff request's tenant.
func staffBusinessID(ctx context.Context) (int64, error) {
	user := authPkg.DeviceCtx(ctx).User
	if user == nil {
		return 0, onekiterrors.PermissionDenied()
	}
	businessID, err := tenant.ResolveBusinessID(ctx, user.BusinessID, user.UserID)
	if err != nil {
		return 0, onekiterrors.PermissionDenied()
	}
	return businessID, nil
}

func toTicket(ticket domain.Ticket) *pagerv1.Ticket {
	out := &pagerv1.Ticket{
		Id:              ticket.ID,
		Label:           ticket.Label,
		LabelKind:       ticket.LabelKind,
		Code:            shownCode(ticket),
		Status:          ticket.Status,
		CreatedAt:       timestamp(ticket.CreatedAt),
		ReadyAt:         timestamp(ticket.ReadyAt),
		RemindedAt:      timestamp(ticket.RemindedAt),
		AcknowledgedAt:  timestamp(ticket.AcknowledgedAt),
		ExpectedReadyAt: timestamp(ticket.ExpectedReadyAt),
		PhoneSeenAt:     timestamp(ticket.PhoneSeenAt),
		PushOn:          ticket.PushOn,
		OrderStatus:     ticket.OrderStatus,
		Source:          ticket.Source,
		AlertAt:         timestamp(ticket.AlertAt),
		CancelReason:    ticket.CancelReason,
	}
	if ticket.OrderID > 0 {
		out.OrderId = &ticket.OrderID
	}
	return out
}

// errPermissionDenied is what orderGuarded reports for move to answer 403.
var errPermissionDenied = errors.New("pager order permission denied")

const pagerSettingsPermission = "pos:pager:manage"

// canManageSettings allows owners, admins, and members holding pos:pager:manage.
func canManageSettings(ctx context.Context) bool {
	user := authPkg.DeviceCtx(ctx).User
	if user == nil {
		return false
	}
	return authPkg.IsBusinessAdmin(user) ||
		authPkg.HasAppPermission(user, authorization.AppPOS, pagerSettingsPermission)
}

// canManageOrders is the Portal Orders permission: POS staff who take orders,
// or Menu managers in a menu-only workspace.
func canManageOrders(ctx context.Context) bool {
	user := authPkg.DeviceCtx(ctx).User
	if user == nil {
		return false
	}
	return authPkg.HasAppPermission(user, authorization.AppPOS, "pos:orders:create") && authPkg.HasAnyAppScope(user, authorization.AppPOS) ||
		authPkg.HasAppPermission(user, authorization.AppMenu, "menu:menus:edit")
}

// shownCode is the match code to show for a ticket: only until it is
// labelled, after which another phone may be showing the same number.
func shownCode(ticket domain.Ticket) string {
	if ticket.Labelled() {
		return ""
	}
	return domain.ShownCode(ticket.Code)
}

// timestamp formats a time as RFC 3339 UTC with milliseconds, and a time that
// has not happened as the empty string the contract leaves out.
func timestamp(t time.Time) string {
	if t.IsZero() {
		return ""
	}
	return t.UTC().Format("2006-01-02T15:04:05.000Z")
}
