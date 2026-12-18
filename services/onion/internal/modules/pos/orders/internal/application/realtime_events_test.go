package application

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/coder/websocket"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/wsbus"
)

const (
	eventsTestBusiness = int64(42)
	sentinelEventType  = "test.sentinel"
	eventsReadTimeout  = 5 * time.Second
)

type statusChangeRepo struct {
	fakePublicOrderRepo
}

func (statusChangeRepo) UpdateOrderStatus(context.Context, int64, int64, domain.OrderStatus) error {
	return nil
}

func (statusChangeRepo) HoldOrder(context.Context, int64, int64, string) error {
	return nil
}

type wsFrame struct {
	Event *wsbus.Event `json:"event,omitempty"`
}

// businessListener is a real websocket subscribed to business:<id> on a real
// hub, so the assertions run against what a POS terminal receives.
type businessListener struct {
	t      *testing.T
	topic  string
	frames chan wsFrame
}

func listenToBusiness(t *testing.T, businessID int64) *businessListener {
	t.Helper()

	ctx, cancel := context.WithCancel(context.Background())
	t.Cleanup(cancel)
	wsbus.SetDefault(ctx, wsbus.New(nil))

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		wsbus.Default().ServeWS(w, r, 1)
	}))
	t.Cleanup(srv.Close)

	conn, resp, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(srv.URL, "http"), nil)
	if resp != nil && resp.Body != nil {
		_ = resp.Body.Close()
	}
	if err != nil {
		t.Fatalf("websocket.Dial: %v", err)
	}
	t.Cleanup(func() { _ = conn.CloseNow() })

	l := &businessListener{t: t, topic: fmt.Sprintf("business:%d", businessID), frames: make(chan wsFrame, 64)}
	go func() {
		defer close(l.frames)
		for {
			_, data, readErr := conn.Read(ctx)
			if readErr != nil {
				return
			}
			var frame wsFrame
			if json.Unmarshal(data, &frame) != nil {
				return
			}
			l.frames <- frame
		}
	}()

	req := fmt.Sprintf(`{"op":"subscribe","topics":[%q]}`, l.topic)
	if err := conn.Write(ctx, websocket.MessageText, []byte(req)); err != nil {
		t.Fatalf("subscribe: %v", err)
	}
	// The hub acks a subscribe only once it has applied it, but the ack is
	// best effort, so a sentinel coming back is the proof relied on here.
	deadline := time.Now().Add(eventsReadTimeout)
	for time.Now().Before(deadline) {
		wsbus.Publish(wsbus.Event{Topic: l.topic, Type: sentinelEventType})
		if l.collect(200*time.Millisecond) != nil {
			l.collect(100 * time.Millisecond)
			return l
		}
	}
	t.Fatalf("never subscribed to %s", l.topic)
	return nil
}

// collect returns the events received before the next sentinel, or nil if no
// sentinel arrives within wait.
func (l *businessListener) collect(wait time.Duration) []wsbus.Event {
	events := []wsbus.Event{}
	timer := time.NewTimer(wait)
	defer timer.Stop()
	for {
		select {
		case frame, ok := <-l.frames:
			if !ok {
				return nil
			}
			if frame.Event == nil {
				continue
			}
			if frame.Event.Type == sentinelEventType {
				return events
			}
			events = append(events, *frame.Event)
		case <-timer.C:
			return nil
		}
	}
}

// published closes the window with a sentinel and returns what arrived.
func (l *businessListener) published() []wsbus.Event {
	l.t.Helper()
	wsbus.Publish(wsbus.Event{Topic: l.topic, Type: sentinelEventType})
	events := l.collect(eventsReadTimeout)
	if events == nil {
		l.t.Fatal("closing sentinel never arrived")
	}
	return events
}

func requireSingleEvent(t *testing.T, events []wsbus.Event, eventType string, entityID int64) {
	t.Helper()
	if len(events) != 1 || events[0].Type != eventType || events[0].EntityID != entityID {
		t.Fatalf("events = %+v, want one %s for %d", events, eventType, entityID)
	}
}

// The POS sidebar counts and the KDS refetch on these hints; a menu order that
// arrives silently leaves the "new" badge stale until the next poll.
func TestCreatePublicOrderPublishesOrderCreated(t *testing.T) {
	listener := listenToBusiness(t, eventsTestBusiness)
	svc := NewService(&fakePublicOrderRepo{basePrice: 4}, nil)

	created, err := svc.CreatePublicOrder(context.Background(), eventsTestBusiness, PublicOrderInput{
		Items: []PublicOrderItemInput{{MenuItemID: 10, Quantity: 1}},
	})
	if err != nil {
		t.Fatalf("CreatePublicOrder: %v", err)
	}

	requireSingleEvent(t, listener.published(), "pos:order:created", created.OrderID)
}

func TestRejectedPublicOrderPublishesNothing(t *testing.T) {
	listener := listenToBusiness(t, eventsTestBusiness)
	svc := NewService(&fakePublicOrderRepo{basePrice: 4}, nil).
		WithProductStockReader(func(context.Context, int64, int64) (bool, bool, float64, error) {
			return true, false, 0, nil
		})

	if _, err := svc.CreatePublicOrder(context.Background(), eventsTestBusiness, PublicOrderInput{
		Items: []PublicOrderItemInput{{MenuItemID: 10, Quantity: 1}},
	}); err == nil {
		t.Fatal("expected the out-of-stock order to be rejected")
	}

	if events := listener.published(); len(events) != 0 {
		t.Fatalf("a rejected order published %+v", events)
	}
}

func TestOrderStatusChangesPublishOrderUpdated(t *testing.T) {
	listener := listenToBusiness(t, eventsTestBusiness)
	svc := NewService(&statusChangeRepo{}, nil)

	if err := svc.UpdateOrderStatus(context.Background(), eventsTestBusiness, 7, domain.OrderStatusConfirmed); err != nil {
		t.Fatalf("UpdateOrderStatus: %v", err)
	}
	requireSingleEvent(t, listener.published(), "pos:order:updated", 7)

	if err := svc.HoldOrder(context.Background(), eventsTestBusiness, 8, "customer stepped away"); err != nil {
		t.Fatalf("HoldOrder: %v", err)
	}
	requireSingleEvent(t, listener.published(), "pos:order:updated", 8)
}
