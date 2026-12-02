package application

import (
	"context"
	"errors"
	"strings"
	"time"
	"unicode"

	"github.com/voxire/onion/internal/modules/pager/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// OrderSource reads and moves the POS orders tickets follow. Order returns
// domain.ErrOrderNotFound for an order of another business or none.
type OrderSource interface {
	Order(ctx context.Context, businessID, orderID int64) (domain.Order, error)
	SetOrderStatus(ctx context.Context, businessID, orderID int64, status string) error
	// PrepMinutes are the menu items' prep times at the location; items without
	// one are left out.
	PrepMinutes(ctx context.Context, businessID, locationID int64, menuItemIDs []int64) (map[int64]int, error)
}

// UseOrders wires the POS in. Without it no order ever gets a ticket.
func (s *Service) UseOrders(source OrderSource) {
	s.orders = source
}

// estimateSlots is how far ahead the kitchen's load is read, in 15-minute slots.
const estimateSlots = 8

// OpenMenuOrderTicket opens the ticket a menu checkout's order page follows, and
// returns its token; "" when the venue does not page this kind of order. The
// checkout already succeeded, so the caller treats an error as "no ticket".
func (s *Service) OpenMenuOrderTicket(ctx context.Context, businessID, orderID int64, fulfillment string) (string, error) {
	if s.orders == nil {
		return "", nil
	}
	settings, err := s.repo.Settings(ctx, businessID)
	if err != nil {
		return "", err
	}
	if !settings.PagesMenuOrder(fulfillment) {
		return "", nil
	}
	ticket, err := s.openOrderTicket(ctx, businessID, orderID, domain.SourceMenu, fulfillment, settings)
	if err != nil {
		return "", err
	}
	return ticket.PublicToken, nil
}

// OpenCounterOrderTicket opens, or returns, the ticket a counter order's QR
// leads to.
func (s *Service) OpenCounterOrderTicket(ctx context.Context, businessID, orderID int64) (domain.Ticket, error) {
	if s.orders == nil {
		return domain.Ticket{}, domain.ErrCounterOrdersOff
	}
	settings, err := s.repo.Settings(ctx, businessID)
	if err != nil {
		return domain.Ticket{}, err
	}
	if !settings.Enabled || !settings.CounterOrders {
		return domain.Ticket{}, domain.ErrCounterOrdersOff
	}
	return s.openOrderTicket(ctx, businessID, orderID, domain.SourceCounter, "", settings)
}

func (s *Service) openOrderTicket(ctx context.Context, businessID, orderID int64, source, fulfillment string, settings domain.Settings) (domain.Ticket, error) {
	if existing, found, err := s.repo.TicketByOrder(ctx, businessID, orderID); err != nil || found {
		return existing, err
	}
	order, err := s.orders.Order(ctx, businessID, orderID)
	if err != nil {
		return domain.Ticket{}, err
	}
	stage := domain.OrderStage(order)
	switch {
	case source == domain.SourceCounter && (stage == "" || stage == domain.StagePending):
		// Rung up at the counter is taken on already.
		stage = domain.StageConfirmed
	case stage == "":
		stage = domain.StagePending
	}
	token, err := newPublicToken()
	if err != nil {
		return domain.Ticket{}, err
	}
	now := s.clock()
	ticket := domain.Ticket{
		BusinessID:  businessID,
		Label:       ShortOrderNumber(order.Number),
		Status:      domain.TicketStatusFor(stage),
		Source:      source,
		PublicToken: token,
		CreatedAt:   now,
		OrderID:     orderID,
		OrderStatus: stage,
		Fulfillment: fulfillment,
	}
	if stage != domain.StagePending {
		ticket.AcceptedAt = now
	}
	ticket.ExpectedReadyAt = s.estimate(ctx, businessID, order, settings, now)
	created, inserted, err := s.repo.CreateOrderTicket(ctx, ticket)
	if err != nil {
		return domain.Ticket{}, err
	}
	if !inserted {
		// Another request opened it a moment ago.
		existing, found, err := s.repo.TicketByOrder(ctx, businessID, orderID)
		if err == nil && !found {
			err = domain.ErrTicketNotFound
		}
		return existing, err
	}
	return created, nil
}

// OrderChanged brings the ticket of a POS order up to date with it and rings
// the phone when the step is news. The POS calls it after every change that can
// move an order; an order without a ticket is none of the pager's business.
// Errors are logged: the POS change already happened.
func (s *Service) OrderChanged(ctx context.Context, businessID, orderID int64) {
	if s.orders == nil {
		return
	}
	if err := s.syncOrder(ctx, businessID, orderID); err != nil {
		logger.Ctx(ctx).Warn("pager order sync failed", logger.Any("order_id", orderID), logger.Error(err))
	}
}

func (s *Service) syncOrder(ctx context.Context, businessID, orderID int64) error {
	ticket, found, err := s.repo.TicketByOrder(ctx, businessID, orderID)
	if err != nil || !found {
		return err
	}
	order, err := s.orders.Order(ctx, businessID, orderID)
	if errors.Is(err, domain.ErrOrderNotFound) {
		return s.applyStage(ctx, ticket, domain.Order{}, domain.StageCancelled)
	}
	if err != nil {
		return err
	}
	return s.applyStage(ctx, ticket, order, domain.OrderStage(order))
}

// applyStage writes a new order step onto its ticket and rings the phone.
func (s *Service) applyStage(ctx context.Context, ticket domain.Ticket, order domain.Order, stage string) error {
	now := s.clock()
	status := ticket.StatusAt(now)
	if stage == "" || stage == ticket.OrderStatus || (status != domain.StatusWaiting && status != domain.StatusReady) {
		return nil
	}
	ticket.OrderStatus = stage
	ticket.Status = domain.TicketStatusFor(stage)
	kind := domain.PushKindFor(stage)
	if kind != "" {
		ticket.AlertAt = now
		ticket.AcknowledgedAt = time.Time{}
	}
	switch stage {
	case domain.StageConfirmed, domain.StagePreparing:
		ticket.ReadyAt, ticket.RemindedAt = time.Time{}, time.Time{}
		if ticket.AcceptedAt.IsZero() {
			ticket.AcceptedAt = now
			// Accepting starts the clock: estimate again from now.
			if settings, err := s.repo.Settings(ctx, ticket.BusinessID); err == nil && order.ID != 0 {
				if eta := s.estimate(ctx, ticket.BusinessID, order, settings, now); !eta.IsZero() {
					ticket.ExpectedReadyAt = eta
				}
			}
		}
	case domain.StageReady:
		ticket.ReadyAt, ticket.RemindedAt = now, time.Time{}
	}
	if err := s.repo.SaveOrderStep(ctx, ticket); err != nil {
		return err
	}
	switch {
	case stage == domain.StageReady:
		s.notify(ctx, ticket, domain.PushReady)
	case stage == domain.StageCollected:
		s.forgetPushes(ctx, ticket)
	case kind != "":
		s.notifyOnce(ctx, ticket, kind)
	}
	return nil
}

// FollowsOrder reports whether a staff ticket follows a POS order.
func (s *Service) FollowsOrder(ctx context.Context, businessID, id int64) (bool, error) {
	return s.followsOrder(ctx, businessID, id)
}

// followsOrder reports whether a staff ticket follows a POS order.
func (s *Service) followsOrder(ctx context.Context, businessID, id int64) (bool, error) {
	ticket, err := s.staffTicket(ctx, businessID, id, s.clock())
	if err != nil {
		return false, err
	}
	return ticket.FollowsOrder(), nil
}

// orderAction runs a board action on the order behind a ticket, or returns
// the error that came from finding out it has one.
func (s *Service) orderAction(ctx context.Context, businessID, id int64, err error, status string) (domain.Ticket, error) {
	if err != nil {
		return domain.Ticket{}, err
	}
	return s.SetOrderStatus(ctx, businessID, id, status, "")
}

// SetOrderStatus moves the POS order behind a ticket. The POS then tells the
// pager through OrderChanged, which rings the phone; the ticket is read again
// after both.
func (s *Service) SetOrderStatus(ctx context.Context, businessID, id int64, action, reason string) (domain.Ticket, error) {
	status, err := domain.POSStatusFor(action)
	if err != nil {
		return domain.Ticket{}, err
	}
	now := s.clock()
	ticket, err := s.staffTicket(ctx, businessID, id, now)
	if err != nil {
		return domain.Ticket{}, err
	}
	if !ticket.FollowsOrder() || s.orders == nil {
		return domain.Ticket{}, domain.ErrNotAnOrder
	}
	if ticket.Status != domain.StatusWaiting && ticket.Status != domain.StatusReady {
		return domain.Ticket{}, domain.ErrInvalidTransition
	}
	if status == "cancelled" {
		// The reason has to be on the ticket before the POS change rings the phone.
		ticket.CancelReason = domain.NormalizeCancelReason(reason)
		if err := s.repo.SaveOrderStep(ctx, ticket); err != nil {
			return domain.Ticket{}, err
		}
	}
	if err := s.orders.SetOrderStatus(ctx, businessID, ticket.OrderID, status); err != nil {
		return domain.Ticket{}, err
	}
	// A POS that does not call back (or failed to) still leaves the ticket right.
	s.OrderChanged(ctx, businessID, ticket.OrderID)
	fresh, found, err := s.repo.Ticket(ctx, businessID, id)
	if err != nil {
		return domain.Ticket{}, err
	}
	if !found {
		return domain.Ticket{}, domain.ErrTicketNotFound
	}
	fresh.Status = fresh.StatusAt(s.clock())
	return fresh, nil
}

// SetEta gives a waiting ticket a new estimate, minutes from now, and rings
// its phone with it.
func (s *Service) SetEta(ctx context.Context, businessID, id int64, minutes int) (domain.Ticket, error) {
	if minutes < 1 || minutes > domain.MaxPrepMinutes {
		return domain.Ticket{}, domain.ErrInvalidPrepTime
	}
	now := s.clock()
	ticket, err := s.staffTicket(ctx, businessID, id, now)
	if err != nil {
		return domain.Ticket{}, err
	}
	if ticket.Status != domain.StatusWaiting || !ticket.Labelled() {
		return domain.Ticket{}, domain.ErrInvalidTransition
	}
	if err := s.repo.SetEta(ctx, businessID, id, domain.ExpectedReady(now, minutes), now); err != nil {
		return domain.Ticket{}, err
	}
	ticket, err = s.staffTicket(ctx, businessID, id, now)
	if err != nil {
		return domain.Ticket{}, err
	}
	s.notifyOnce(ctx, ticket, domain.PushEta)
	return ticket, nil
}

// reconcileOrders catches up any order ticket whose POS change was missed.
func (s *Service) reconcileOrders(ctx context.Context, businessID int64) error {
	if s.orders == nil {
		return nil
	}
	now := s.clock()
	tickets, err := s.repo.ListOpenTickets(ctx, businessID, domain.OpenSince(now), domain.UnlabelledSince(now), domain.OrderSince(now))
	if err != nil {
		return err
	}
	var failed error
	for _, ticket := range tickets {
		if ticket.FollowsOrder() {
			failed = errors.Join(failed, s.syncOrder(ctx, businessID, ticket.OrderID))
		}
	}
	return failed
}

// estimate is when the order should be ready, zero for no estimate. A read
// that fails leaves the estimate out rather than failing the order.
func (s *Service) estimate(ctx context.Context, businessID int64, order domain.Order, settings domain.Settings, now time.Time) time.Time {
	in := domain.EstimateInput{
		FallbackMinutes: settings.PrepMinutes,
		OrdersPer15Min:  settings.OrdersPer15Min,
		BusyExtra:       settings.BusyExtraAt(now),
	}
	if len(order.MenuItemIDs) > 0 {
		prep, err := s.orders.PrepMinutes(ctx, businessID, order.LocationID, order.MenuItemIDs)
		if err != nil {
			logger.Ctx(ctx).Warn("pager prep times unavailable", logger.Any("order_id", order.ID), logger.Error(err))
		}
		for _, minutes := range prep {
			in.ItemMinutes = append(in.ItemMinutes, minutes)
		}
	}
	if settings.OrdersPer15Min > 0 {
		for slot := range estimateSlots {
			from := now.Add(time.Duration(slot*15) * time.Minute)
			count, err := s.repo.OrdersExpectedBetween(ctx, businessID, from, from.Add(15*time.Minute), domain.OrderSince(now))
			if err != nil {
				break
			}
			in.SlotLoad = append(in.SlotLoad, count)
		}
	}
	return domain.ExpectedReady(now, domain.EstimateMinutes(in))
}

// ringing reports whether a ticket's phone is being called: a ready ticket,
// or a ticket that follows an order with an unanswered step.
func ringing(ticket domain.Ticket, now time.Time) bool {
	status := ticket.StatusAt(now)
	if status == domain.StatusReady {
		return true
	}
	return ticket.FollowsOrder() && status == domain.StatusWaiting && !ticket.AlertAt.IsZero()
}

// ShortOrderNumber is what the board and the phone call an order: the digits
// after the last separator of a POS number such as "ORD-20261201-0042",
// without leading zeros ("42"). A number without such a part ("A17", "42")
// is kept whole.
func ShortOrderNumber(number string) string {
	number = strings.TrimSpace(number)
	end := len(number)
	start := end
	for start > 0 && unicode.IsDigit(rune(number[start-1])) {
		start--
	}
	if start == end || start == 0 || unicode.IsLetter(rune(number[start-1])) {
		return truncateLabel(number)
	}
	digits := strings.TrimLeft(number[start:end], "0")
	if digits == "" {
		digits = "0"
	}
	return digits
}

func truncateLabel(label string) string {
	runes := []rune(label)
	if len(runes) > 40 {
		return string(runes[:40])
	}
	return label
}
