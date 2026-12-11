package application

import (
	"context"
	"encoding/json"
	"errors"
	"strconv"
	"sync"
	"time"

	"github.com/voxire/onion/internal/modules/pager/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// PushSender delivers Web Push messages. PublicKey is the VAPID key browsers
// subscribe with; Send reports domain.ErrPushGone for a subscription the push
// service no longer knows.
type PushSender interface {
	PublicKey() string
	Send(ctx context.Context, sub domain.PushSubscription, payload []byte, topic string) error
}

// pushTimeout bounds one round of pushes for a ticket, which runs after the
// staff request has been answered.
const pushTimeout = 30 * time.Second

// EnablePush turns on lock-screen notifications. Without it the pager works
// as before and subscriptions are accepted but not stored. run starts the
// pushes for a staff action; nil runs them on their own goroutine.
func (s *Service) EnablePush(sender PushSender, run func(func())) {
	if run == nil {
		run = func(f func()) { go f() }
	}
	s.push, s.runPush = sender, run
}

// PushKey is the VAPID public key, empty while push is off.
func (s *Service) PushKey() string {
	if s.push == nil {
		return ""
	}
	return s.push.PublicKey()
}

// SubscribePush keeps a browser's push subscription for an open ticket at a
// venue whose pager is on.
func (s *Service) SubscribePush(ctx context.Context, token string, sub domain.PushSubscription) error {
	now := s.clock()
	ticket, _, err := s.ticketByToken(ctx, token)
	if err != nil {
		return err
	}
	status := ticket.StatusAt(now)
	if status != domain.StatusWaiting && status != domain.StatusReady {
		return domain.ErrTicketNotFound
	}
	if err := domain.ValidatePushSubscription(sub.Endpoint, sub.P256dh, sub.Auth); err != nil {
		return err
	}
	if s.push == nil {
		return nil
	}
	// Subscriptions are only taken for open tickets, so one older than a
	// ticket's lifetime belongs to a ticket that is over, collected or not.
	if err := s.repo.DeleteStalePushSubscriptions(ctx, domain.OpenSince(now), domain.OrderSince(now)); err != nil {
		return err
	}
	sub.BusinessID, sub.TicketID = ticket.BusinessID, ticket.ID
	return s.repo.SavePushSubscription(ctx, sub, now, domain.MaxPushSubscriptionsPerTicket)
}

// pushPayload is what the service worker receives, encrypted for the browser.
type pushPayload struct {
	Kind  string `json:"kind"`
	Label string `json:"label"`
	Venue string `json:"venue"`
	Token string `json:"token"`
}

// RepeatReady makes a ready ticket push again every every, at most times
// more, until its phone answers. wait blocks for d and reports false when ctx
// ends; nil waits on a timer. Off until called.
func (s *Service) RepeatReady(every time.Duration, times int, wait func(context.Context, time.Duration) bool) {
	if wait == nil {
		wait = sleep
	}
	s.repeat = &readyRepeat{every: every, times: times, wait: wait, rounds: map[int64]uint64{}}
}

// readyRepeat tracks the repeating round of each ticket, so a call again
// replaces the round already running instead of doubling it.
type readyRepeat struct {
	every time.Duration
	times int
	wait  func(context.Context, time.Duration) bool

	mu     sync.Mutex
	rounds map[int64]uint64
}

func (r *readyRepeat) start(ticketID int64) uint64 {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.rounds[ticketID]++
	return r.rounds[ticketID]
}

func (r *readyRepeat) current(ticketID int64, round uint64) bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.rounds[ticketID] == round
}

func (r *readyRepeat) finish(ticketID int64, round uint64) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.rounds[ticketID] == round {
		delete(r.rounds, ticketID)
	}
}

func sleep(ctx context.Context, d time.Duration) bool {
	timer := time.NewTimer(d)
	defer timer.Stop()
	select {
	case <-ctx.Done():
		return false
	case <-timer.C:
		return true
	}
}

// notify starts the pushes for a ticket that just became ready or was called
// again, then repeats them while nobody answers. The staff action has already
// succeeded; a failed push is logged.
func (s *Service) notify(ctx context.Context, ticket domain.Ticket, kind string) {
	if s.push == nil {
		return
	}
	ctx = context.WithoutCancel(ctx)
	s.runPush(func() {
		s.pushOnce(ctx, ticket, kind)
		s.repeatUntilAnswered(ctx, ticket, kind)
	})
}

// notifyOnce pushes an order step that is not ready: one push, no repeats.
func (s *Service) notifyOnce(ctx context.Context, ticket domain.Ticket, kind string) {
	if s.push == nil {
		return
	}
	ctx = context.WithoutCancel(ctx)
	s.runPush(func() { s.pushOnce(ctx, ticket, kind) })
}

func (s *Service) pushOnce(ctx context.Context, ticket domain.Ticket, kind string) {
	ctx, cancel := context.WithTimeout(ctx, pushTimeout)
	defer cancel()
	if err := s.sendPushes(ctx, ticket, kind); err != nil {
		logger.Ctx(ctx).Warn("pager push failed", logger.Any("ticket_id", ticket.ID), logger.Error(err))
	}
}

// repeatUntilAnswered pushes again while the ticket is still ready and its
// phone has not silenced the bell. It stops when the ticket is collected,
// undone or expired, when a newer round starts, or after r.times pushes.
func (s *Service) repeatUntilAnswered(ctx context.Context, ticket domain.Ticket, kind string) {
	r := s.repeat
	if r == nil || r.times <= 0 {
		return
	}
	round := r.start(ticket.ID)
	defer r.finish(ticket.ID, round)
	for range r.times {
		if !r.wait(ctx, r.every) || !r.current(ticket.ID, round) {
			return
		}
		current, found, err := s.repo.Ticket(ctx, ticket.BusinessID, ticket.ID)
		if err != nil {
			logger.Ctx(ctx).Warn("pager push repeat stopped", logger.Any("ticket_id", ticket.ID), logger.Error(err))
			return
		}
		if !found || current.StatusAt(s.clock()) != domain.StatusReady || !current.AcknowledgedAt.IsZero() {
			return
		}
		s.pushOnce(ctx, current, kind)
	}
}

func (s *Service) sendPushes(ctx context.Context, ticket domain.Ticket, kind string) error {
	subs, err := s.repo.PushSubscriptions(ctx, ticket.BusinessID, ticket.ID)
	if err != nil || len(subs) == 0 {
		return err
	}
	venue, err := s.venues.VenueByID(ctx, ticket.BusinessID)
	if err != nil {
		return err
	}
	payload, err := json.Marshal(pushPayload{Kind: kind, Label: ticket.Label, Venue: venue.Name, Token: ticket.PublicToken})
	if err != nil {
		return err
	}
	// A call again replaces a ready message the phone has not received yet.
	topic := "pager-" + strconv.FormatInt(ticket.ID, 36)
	var failed error
	for _, sub := range subs {
		err := s.push.Send(ctx, sub, payload, topic)
		switch {
		case errors.Is(err, domain.ErrPushGone):
			if err := s.repo.DeletePushSubscription(ctx, ticket.BusinessID, sub.ID); err != nil {
				failed = errors.Join(failed, err)
			}
		case err != nil:
			failed = errors.Join(failed, err)
		}
	}
	return failed
}

// forgetPushes drops a closed ticket's subscriptions. The ticket has already
// moved, so a failure is logged and the sweep removes the rows later.
func (s *Service) forgetPushes(ctx context.Context, ticket domain.Ticket) {
	if err := s.repo.DeleteTicketPushSubscriptions(ctx, ticket.BusinessID, ticket.ID); err != nil {
		logger.Ctx(ctx).Warn("pager push cleanup failed", logger.Any("ticket_id", ticket.ID), logger.Error(err))
	}
}
