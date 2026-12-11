package application

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strconv"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/webpush"
)

// Pusher sends one push to one device.
type Pusher interface {
	PublicKey() string
	Send(ctx context.Context, sub webpush.Subscription, msg webpush.Message) error
}

type pushStore interface {
	ListDuePushRows(ctx context.Context, now time.Time, limit int32) ([]domain.EmailRow, error)
	ClaimPushRows(ctx context.Context, ids []int64, at time.Time) (int64, error)
	ReleasePushRows(ctx context.Context, ids []int64) error
	DropPushDue(ctx context.Context, ids []int64) error
	DeferPushDue(ctx context.Context, ids []int64, due time.Time) error
	SavePushSubscription(ctx context.Context, userID int64, sub domain.PushSubscription) error
	ListPushSubscriptions(ctx context.Context, userID int64) ([]domain.PushSubscription, error)
	RemovePushSubscription(ctx context.Context, userID int64, endpoint string) error
	DeletePushSubscriptionByID(ctx context.Context, id int64) error
	Language(ctx context.Context, userID int64) (string, error)
}

const (
	// maxDevices bounds how many browsers one person keeps subscribed; the
	// one seen longest ago makes room for a new one.
	maxDevices = 10
	// pushTTL is how long a push service holds a push for an offline device.
	pushTTL = 12 * time.Hour
	// pushGiveUp drops a push that kept failing for this long.
	pushGiveUp = time.Hour
)

// ErrPushOff means this server has no Web Push keys.
var ErrPushOff = errors.New("notifications: push is not set up on this server")

// SetPush turns pushes on with the given sender.
func (s *Service) SetPush(p Pusher) { s.push = p }

// PushPublicKey is what browsers subscribe with; empty when push is off.
func (s *Service) PushPublicKey() string {
	if s.push == nil {
		return ""
	}
	return s.push.PublicKey()
}

func (s *Service) pushes() (pushStore, error) {
	store, ok := s.repo.(pushStore)
	if !ok {
		return nil, ErrNotConfigured
	}
	if s.push == nil {
		return nil, ErrPushOff
	}
	return store, nil
}

// SubscribePush stores a browser for the person. The endpoint must be on a
// known push service, since the server will POST to it.
func (s *Service) SubscribePush(ctx context.Context, userID int64, sub webpush.Subscription) error {
	store, err := s.pushes()
	if err != nil {
		return err
	}
	if err := webpush.ValidateSubscription(sub); err != nil {
		return fmt.Errorf("%w: %w", ErrInvalidPreference, err)
	}
	if err := store.SavePushSubscription(ctx, userID, domain.PushSubscription{
		Endpoint: sub.Endpoint, P256dh: sub.P256dh, Auth: sub.Auth,
	}); err != nil {
		return err
	}
	devices, err := store.ListPushSubscriptions(ctx, userID)
	if err != nil {
		return err
	}
	for i := maxDevices; i < len(devices); i++ {
		if err := store.DeletePushSubscriptionByID(ctx, devices[i].ID); err != nil {
			return err
		}
	}
	return nil
}

// UnsubscribePush forgets one of the person's browsers.
func (s *Service) UnsubscribePush(ctx context.Context, userID int64, endpoint string) error {
	store, ok := s.repo.(pushStore)
	if !ok {
		return ErrNotConfigured
	}
	if endpoint == "" || len(endpoint) > 1024 {
		return fmt.Errorf("%w: endpoint", ErrInvalidPreference)
	}
	return store.RemovePushSubscription(ctx, userID, endpoint)
}

// pushPayload is what the Portal's service worker shows.
type pushPayload struct {
	Title string `json:"title"`
	Body  string `json:"body"`
	URL   string `json:"url"`
	Tag   string `json:"tag"`
	Lang  string `json:"lang"`
	Dir   string `json:"dir"`
	Count int    `json:"count"`
}

// SendDuePushes pushes every notification that is due to the person's
// devices: one push per person and business, read or handled rows dropped,
// quiet hours respected.
func (s *Service) SendDuePushes(ctx context.Context) error {
	store, err := s.pushes()
	if errors.Is(err, ErrPushOff) {
		return nil
	}
	if err != nil {
		return err
	}
	now := s.clock()
	rows, err := store.ListDuePushRows(ctx, now, dueBatch)
	if err != nil {
		return err
	}
	for _, group := range groupByRecipient(rows) {
		if err := s.pushGroup(ctx, store, group, now); err != nil {
			logger.Ctx(ctx).Error("notifications: push failed",
				logger.Int("business_id", int(group[0].BusinessID)), logger.Int("user_id", int(group[0].UserID)), logger.Error(err))
		}
	}
	return nil
}

func (s *Service) pushGroup(ctx context.Context, store pushStore, group []domain.EmailRow, now time.Time) error {
	businessID, userID := group[0].BusinessID, group[0].UserID
	settings, err := s.deliverySettings(ctx, businessID, userID)
	if err != nil {
		return err
	}
	if until := settings.HoldUntil(now); until.After(now) {
		held, through := splitBreakthrough(group)
		if err := store.DeferPushDue(ctx, ids(held), until); err != nil {
			return err
		}
		if len(through) == 0 {
			return nil
		}
		group = through
	}
	var live, done []domain.EmailRow
	for _, row := range group {
		if row.IsRead || row.Resolved {
			done = append(done, row)
		} else {
			live = append(live, row)
		}
	}
	if err := store.DropPushDue(ctx, ids(done)); err != nil {
		return err
	}
	if len(live) == 0 {
		return nil
	}
	devices, err := store.ListPushSubscriptions(ctx, userID)
	if err != nil {
		return err
	}
	if len(devices) == 0 {
		return store.DropPushDue(ctx, ids(live))
	}
	claimed, err := store.ClaimPushRows(ctx, ids(live), now)
	if err != nil || claimed == 0 {
		return err
	}
	payload, err := s.pushPayload(ctx, store, live)
	if err != nil {
		return errors.Join(err, store.ReleasePushRows(ctx, ids(live)))
	}
	msg := webpush.Message{
		Payload: payload,
		// Later pushes for the same person replace one still waiting offline.
		Topic:   "rtylr-" + strconv.FormatInt(businessID, 36) + "-" + strconv.FormatInt(userID, 36),
		TTL:     pushTTL,
		Urgency: webpush.UrgencyNormal,
	}
	delivered := 0
	var lastErr error
	for _, device := range devices {
		err := s.push.Send(ctx, webpush.Subscription{Endpoint: device.Endpoint, P256dh: device.P256dh, Auth: device.Auth}, msg)
		switch {
		case errors.Is(err, webpush.ErrGone):
			if delErr := store.DeletePushSubscriptionByID(ctx, device.ID); delErr != nil {
				lastErr = delErr
			}
		case err != nil:
			lastErr = err
		default:
			delivered++
		}
	}
	if delivered > 0 || lastErr == nil {
		return nil
	}
	// Nothing reached any device: try again next run, for a while.
	if now.Sub(live[0].CreatedAt) > pushGiveUp {
		return errors.Join(lastErr, store.DropPushDue(ctx, ids(live)))
	}
	return errors.Join(lastErr, store.ReleasePushRows(ctx, ids(live)))
}

func (s *Service) pushPayload(ctx context.Context, store pushStore, rows []domain.EmailRow) ([]byte, error) {
	businessID, userID := rows[0].BusinessID, rows[0].UserID
	language, err := store.Language(ctx, userID)
	if err != nil {
		return nil, err
	}
	c := copyFor(language)
	if !Languages[language] {
		language = "en"
	}
	names, err := s.namesFor(ctx, businessID, rows)
	if err != nil {
		return nil, err
	}
	p := pushPayload{Lang: language, Dir: "ltr", Count: len(rows), Tag: "rtylr-" + strconv.FormatInt(rows[len(rows)-1].ID, 10)}
	if language == "ar" {
		p.Dir = "rtl"
	}
	if len(rows) == 1 {
		row := rows[0]
		_, p.Title = c.sentence(row.EventType, row.Title, row.Body, row.ActorID, names[row.ActorID], row.SubjectTitle)
		p.Body = quote(row.EventType, row.Body)
		if p.Body == "" {
			p.Body = meta(c, row)
		}
		p.URL = s.absolute(row.Link)
	} else {
		p.Title = fmt.Sprintf(c.manyHeading, len(rows))
		for i, row := range rows {
			if i == 3 {
				break
			}
			_, plain := c.sentence(row.EventType, row.Title, row.Body, row.ActorID, names[row.ActorID], row.SubjectTitle)
			if p.Body != "" {
				p.Body += "\n"
			}
			p.Body += plain
		}
	}
	if p.URL == "" {
		p.URL = s.links.App + "/notifications"
	}
	p.Title, p.Body = clip(p.Title, 120), clip(p.Body, 300)
	return json.Marshal(p)
}

func clip(value string, limit int) string {
	runes := []rune(value)
	if len(runes) <= limit {
		return value
	}
	return string(runes[:limit-1]) + "…"
}
