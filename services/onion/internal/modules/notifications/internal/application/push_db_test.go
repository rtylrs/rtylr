package application_test

import (
	"context"
	"crypto/ecdh"
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"sync"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/modules/notifications/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/organization/scopes"
	"github.com/voxire/onion/internal/platform/webpush"
	"github.com/voxire/onion/internal/testutil"
)

type sentPush struct {
	endpoint string
	payload  map[string]any
}

type fakePusher struct {
	mu   sync.Mutex
	sent []sentPush
	gone map[string]bool
	fail error
}

func (f *fakePusher) PublicKey() string { return "test-public-key" }

func (f *fakePusher) Send(_ context.Context, sub webpush.Subscription, msg webpush.Message) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.gone[sub.Endpoint] {
		return webpush.ErrGone
	}
	if f.fail != nil {
		return f.fail
	}
	var payload map[string]any
	_ = json.Unmarshal(msg.Payload, &payload)
	f.sent = append(f.sent, sentPush{endpoint: sub.Endpoint, payload: payload})
	return nil
}

func device(t *testing.T, n int) webpush.Subscription {
	t.Helper()
	key, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	secret := make([]byte, 16)
	if _, err := rand.Read(secret); err != nil {
		t.Fatal(err)
	}
	return webpush.Subscription{
		Endpoint: fmt.Sprintf("https://fcm.googleapis.com/fcm/send/test-%d-%d", time.Now().UnixNano(), n),
		P256dh:   base64.RawURLEncoding.EncodeToString(key.PublicKey().Bytes()),
		Auth:     base64.RawURLEncoding.EncodeToString(secret),
	}
}

type pushHarness struct {
	*emailHarness
	push *fakePusher
}

func newPushHarness(t *testing.T) *pushHarness {
	t.Helper()
	h := &pushHarness{emailHarness: newEmailHarness(t), push: &fakePusher{gone: map[string]bool{}}}
	h.svc.SetPush(h.push)
	t.Cleanup(func() {
		_, _ = h.db.ExecContext(context.Background(), "DELETE FROM hub_notification_push_subscriptions WHERE user_id = ?", prefOwner)
	})
	return h
}

func (h *pushHarness) sendPushes() {
	h.t.Helper()
	if err := h.svc.SendDuePushes(h.ctx); err != nil {
		h.t.Fatalf("SendDuePushes: %v", err)
	}
}

func (h *pushHarness) devices() int {
	h.t.Helper()
	var n int
	if err := h.db.QueryRowContext(h.ctx, "SELECT COUNT(*) FROM hub_notification_push_subscriptions WHERE user_id = ?", prefOwner).Scan(&n); err != nil {
		h.t.Fatal(err)
	}
	return n
}

func TestSubscribingChecksTheDeviceAndKeepsTheNewestTen(t *testing.T) {
	h := newPushHarness(t)
	bad := device(t, 0)
	bad.Endpoint = "https://attacker.example.com/collect"
	if err := h.svc.SubscribePush(h.ctx, prefOwner, bad); !errors.Is(err, application.ErrInvalidPreference) {
		t.Fatalf("a non-push endpoint was accepted: %v", err)
	}
	first := device(t, 1)
	for i := 0; i < 12; i++ {
		sub := device(t, i+2)
		if i == 0 {
			sub = first
		}
		if err := h.svc.SubscribePush(h.ctx, prefOwner, sub); err != nil {
			t.Fatalf("SubscribePush %d: %v", i, err)
		}
	}
	if n := h.devices(); n != 10 {
		t.Fatalf("kept %d devices, want 10", n)
	}
	// The same browser subscribing again refreshes its row.
	if err := h.svc.SubscribePush(h.ctx, prefOwner, first); err != nil {
		t.Fatal(err)
	}
	if n := h.devices(); n != 10 {
		t.Fatalf("resubscribing made %d devices", n)
	}
	if err := h.svc.UnsubscribePush(h.ctx, prefOwner, first.Endpoint); err != nil {
		t.Fatal(err)
	}
	if n := h.devices(); n != 9 {
		t.Fatalf("after sign-out %d devices, want 9", n)
	}
}

func TestPushWaitsAMinuteThenReachesEveryDevice(t *testing.T) {
	h := newPushHarness(t)
	phone, laptop := device(t, 1), device(t, 2)
	for _, d := range []webpush.Subscription{phone, laptop} {
		if err := h.svc.SubscribePush(h.ctx, prefOwner, d); err != nil {
			t.Fatal(err)
		}
	}
	h.notify("flow.task.assigned", 31)

	h.at(30 * time.Second)
	h.sendPushes()
	if len(h.push.sent) != 0 {
		t.Fatal("pushed before the grace minute")
	}
	h.at(time.Minute)
	h.sendPushes()
	if len(h.push.sent) != 2 {
		t.Fatalf("sent %d pushes, want one per device", len(h.push.sent))
	}
	p := h.push.sent[0].payload
	if p["title"] != "Rana Haddad assigned you Order winter stock" || p["url"] != "https://portal.example.test/flow/task/9" {
		t.Errorf("payload = %v", p)
	}
	h.at(time.Minute)
	h.sendPushes()
	if len(h.push.sent) != 2 {
		t.Fatalf("pushed the same notification again: %d", len(h.push.sent))
	}
}

func TestReadInTheAppMeansNoPush(t *testing.T) {
	h := newPushHarness(t)
	if err := h.svc.SubscribePush(h.ctx, prefOwner, device(t, 1)); err != nil {
		t.Fatal(err)
	}
	id := h.notify("flow.task.mentioned", 32)
	if err := h.svc.MarkRead(h.ctx, h.biz, prefOwner, id); err != nil {
		t.Fatal(err)
	}
	h.at(2 * time.Minute)
	h.sendPushes()
	if len(h.push.sent) != 0 {
		t.Fatal("pushed a notification already read")
	}
}

func TestAGoneDeviceIsForgotten(t *testing.T) {
	h := newPushHarness(t)
	old, current := device(t, 1), device(t, 2)
	for _, d := range []webpush.Subscription{old, current} {
		if err := h.svc.SubscribePush(h.ctx, prefOwner, d); err != nil {
			t.Fatal(err)
		}
	}
	h.push.gone[old.Endpoint] = true
	h.notify("flow.task.assigned", 33)
	h.at(2 * time.Minute)
	h.sendPushes()
	if len(h.push.sent) != 1 || h.push.sent[0].endpoint != current.Endpoint {
		t.Fatalf("pushes = %+v, want only the current device", h.push.sent)
	}
	if n := h.devices(); n != 1 {
		t.Fatalf("%d devices left, want the gone one removed", n)
	}
}

func TestNoDevicesOrPushOffMeansNoPush(t *testing.T) {
	h := newPushHarness(t)
	id := h.notify("flow.task.assigned", 34)
	h.at(2 * time.Minute)
	h.sendPushes()
	var due interface{}
	if err := h.db.QueryRowContext(h.ctx, "SELECT push_due_at FROM hub_notifications WHERE id = ?", id).Scan(&due); err != nil {
		t.Fatal(err)
	}
	if due != nil {
		t.Error("a person with no devices stays queued for a push")
	}

	if err := h.svc.SubscribePush(h.ctx, prefOwner, device(t, 1)); err != nil {
		t.Fatal(err)
	}
	if err := h.svc.SavePreferences(h.ctx, h.biz, prefOwner, []domain.Preference{
		{EventType: "flow.task.mentioned", Channel: domain.ChannelPush, Enabled: false},
	}, nil); err != nil {
		t.Fatal(err)
	}
	h.notify("flow.task.mentioned", 35)
	h.at(2 * time.Minute)
	h.sendPushes()
	if len(h.push.sent) != 0 {
		t.Fatal("pushed an event whose push was turned off")
	}
}

func TestPushOffOnTheServerStoresNoPush(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := application.NewService(ctx, infrastructure.NewRepository(db))
	svc.SetMemberDirectory(scopes.NewReader(db))
	business := newBusiness(ctx, t, db)
	notifyOwner(ctx, t, svc, business, "flow.task.assigned", 36)
	var wanted bool
	if err := db.QueryRowContext(ctx, "SELECT push_wanted FROM hub_notifications WHERE business_id = ?", business).Scan(&wanted); err != nil {
		t.Fatal(err)
	}
	if wanted {
		t.Error("a server without push keys queued a push")
	}
	if err := svc.SubscribePush(ctx, prefOwner, device(t, 1)); !errors.Is(err, application.ErrPushOff) {
		t.Errorf("SubscribePush error = %v, want ErrPushOff", err)
	}
}

func TestABrowserBelongsToWhoeverSubscribedItLast(t *testing.T) {
	h := newPushHarness(t)
	shared := device(t, 1)
	if err := h.svc.SubscribePush(h.ctx, prefStranger, shared); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_, _ = h.db.ExecContext(context.Background(), "DELETE FROM hub_notification_push_subscriptions WHERE user_id = ?", prefStranger)
	})
	if err := h.svc.SubscribePush(h.ctx, prefOwner, shared); err != nil {
		t.Fatal(err)
	}
	var n int
	if err := h.db.QueryRowContext(h.ctx, "SELECT COUNT(*) FROM hub_notification_push_subscriptions WHERE user_id = ?", prefStranger).Scan(&n); err != nil {
		t.Fatal(err)
	}
	if n != 0 || h.devices() != 1 {
		t.Fatalf("the previous person still has the shared browser (%d rows)", n)
	}
}
