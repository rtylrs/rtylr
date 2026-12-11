package infrastructure

import (
	"context"
	"errors"
	"time"

	"github.com/voxire/onion/internal/modules/pager/internal/domain"
	"github.com/voxire/onion/internal/platform/webpush"
)

// pushTTL is how long a push service keeps an undelivered message. A phone
// that comes back online later than this has missed the moment anyway.
const pushTTL = 10 * time.Minute

// WebPush sends the pager's pushes through the shared Web Push sender.
type WebPush struct {
	sender *webpush.Sender
}

// NewWebPush checks the VAPID key pair; see webpush.NewSender.
func NewWebPush(publicKey, privateKey, subject string) (*WebPush, error) {
	sender, err := webpush.NewSender(publicKey, privateKey, subject)
	if err != nil {
		return nil, err
	}
	return &WebPush{sender: sender}, nil
}

func (w *WebPush) PublicKey() string { return w.sender.PublicKey() }

// Send delivers one encrypted payload. A push service answering 404 or 410
// has dropped the subscription, reported as domain.ErrPushGone.
func (w *WebPush) Send(ctx context.Context, sub domain.PushSubscription, payload []byte, topic string) error {
	err := w.sender.Send(ctx, webpush.Subscription{Endpoint: sub.Endpoint, P256dh: sub.P256dh, Auth: sub.Auth},
		webpush.Message{Payload: payload, Topic: topic, TTL: pushTTL, Urgency: webpush.UrgencyHigh})
	if errors.Is(err, webpush.ErrGone) {
		return domain.ErrPushGone
	}
	return err
}
