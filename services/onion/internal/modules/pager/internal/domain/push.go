package domain

import (
	"errors"
	"time"

	"github.com/voxire/onion/internal/platform/webpush"
)

// The kinds of push a phone following a ticket receives.
const (
	PushReady  = "ready"
	PushRemind = "remind"
)

// A ready ticket whose phone has not answered is pushed again every
// ReadyRepeatEvery, at most ReadyRepeats times: a notification that was
// missed or swiped away otherwise never rings again.
const (
	ReadyRepeats     = 5
	ReadyRepeatEvery = 30 * time.Second
)

// MaxPushSubscriptionsPerTicket bounds what anonymous phones can attach to one
// ticket. A browser that subscribes again refreshes its own row.
const MaxPushSubscriptionsPerTicket = 20

var (
	ErrInvalidPushSubscription  = errors.New("pager push subscription is invalid")
	ErrTooManyPushSubscriptions = errors.New("pager ticket has too many push subscriptions")
	// ErrPushGone is a push service saying the subscription no longer exists.
	ErrPushGone = errors.New("pager push subscription is gone")
)

// PushSubscription is a browser's Web Push subscription for one ticket. It
// identifies a browser install, not a person, and is kept only while the
// ticket is open.
type PushSubscription struct {
	ID         int64
	BusinessID int64
	TicketID   int64
	Endpoint   string
	P256dh     string
	Auth       string
}

// ValidatePushSubscription checks a subscription as the browser reported it:
// an endpoint on a known push service and the two keys the payload is
// encrypted with.
func ValidatePushSubscription(endpoint, p256dh, auth string) error {
	if webpush.ValidateSubscription(webpush.Subscription{Endpoint: endpoint, P256dh: p256dh, Auth: auth}) != nil {
		return ErrInvalidPushSubscription
	}
	return nil
}
