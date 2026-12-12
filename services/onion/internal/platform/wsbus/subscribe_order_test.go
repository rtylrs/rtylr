package wsbus

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/coder/websocket"
)

// hasSubscriber reports whether any client of h is subscribed to topic.
func hasSubscriber(h *Hub, topic string) bool {
	h.mu.RLock()
	defer h.mu.RUnlock()
	return len(h.topics[topic]) > 0
}

// A client that subscribes straight after connecting must keep that
// subscription even when the hub loop is slow to start. Run selects at random
// among ready channels, so if the client's registration and its subscribe are
// both waiting when the loop gets to them, the subscribe can be handled first
// and dropped as coming from an unknown client. Each round holds Run back
// until the subscribe has had time to queue, which is the window that made a
// subscription vanish about half the time.
func TestSubscribeRightAfterConnectSurvivesLateHubLoop(t *testing.T) {
	const (
		rounds = 32
		topic  = "business:42"
	)
	for round := 0; round < rounds; round++ {
		h := New(nil)
		ctx, cancel := context.WithCancel(context.Background())
		srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			h.ServeWS(w, r, 1)
		}))

		conn, resp, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(srv.URL, "http"), nil)
		if resp != nil && resp.Body != nil {
			_ = resp.Body.Close()
		}
		if err != nil {
			t.Fatalf("round %d: websocket.Dial: %v", round, err)
		}
		if err := conn.Write(ctx, websocket.MessageText, []byte(`{"op":"subscribe","topics":["`+topic+`"]}`)); err != nil {
			t.Fatalf("round %d: subscribe: %v", round, err)
		}

		// Give the subscribe the chance to queue behind the registration
		// before the hub loop exists. A hub that registers clients before
		// reading their frames never queues it, so this only waits briefly.
		settle := time.Now().Add(20 * time.Millisecond)
		for len(h.control) == 0 && time.Now().Before(settle) {
			time.Sleep(time.Millisecond)
		}
		go h.Run(ctx)

		readCtx, readCancel := context.WithTimeout(ctx, 5*time.Second)
		_, data, err := conn.Read(readCtx)
		readCancel()
		if err != nil {
			t.Fatalf("round %d: reading the subscribe ack: %v", round, err)
		}
		var ack serverMessage
		if err := json.Unmarshal(data, &ack); err != nil || ack.Op != "subscribed" {
			t.Fatalf("round %d: ack = %s, want op subscribed", round, data)
		}

		// The loop sends the ack after applying the subscribe, so the poll
		// below normally succeeds at once. The deadline only bounds a failure.
		deadline := time.Now().Add(5 * time.Second)
		for !hasSubscriber(h, topic) {
			if time.Now().After(deadline) {
				t.Fatalf("round %d: the hub dropped the subscription to %s", round, topic)
			}
			time.Sleep(time.Millisecond)
		}

		_ = conn.CloseNow()
		srv.Close()
		cancel()
	}
}

// A hub whose loop is not running must refuse a connection rather than hold
// it. After the websocket upgrade net/http no longer cancels the request
// context when the client goes away, so without a bound ServeWS would wait on
// the registration forever and keep the user's connection slot.
func TestServeWSGivesUpWhenTheHubLoopIsNotRunning(t *testing.T) {
	h := New(nil)
	h.registerTimeout = 20 * time.Millisecond
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h.ServeWS(w, r, 1)
	}))
	t.Cleanup(srv.Close)

	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	conn, resp, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(srv.URL, "http"), nil)
	if resp != nil && resp.Body != nil {
		_ = resp.Body.Close()
	}
	if err != nil {
		t.Fatalf("websocket.Dial: %v", err)
	}
	t.Cleanup(func() { _ = conn.CloseNow() })

	if _, _, err := conn.Read(ctx); websocket.CloseStatus(err) != websocket.StatusTryAgainLater {
		t.Fatalf("read = %v, want the server to close with StatusTryAgainLater", err)
	}
	h.mu.RLock()
	open := h.userCap[1]
	h.mu.RUnlock()
	if open != 0 {
		t.Fatalf("open connections for user 1 = %d, want the slot released", open)
	}
}

// dialHub connects a websocket client for user 1 to h through a test server.
func dialHub(t *testing.T, ctx context.Context, h *Hub) *websocket.Conn {
	t.Helper()
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h.ServeWS(w, r, 1)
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
	return conn
}

// readUntilOp reads frames from conn until one has the given op, and returns it.
func readUntilOp(t *testing.T, ctx context.Context, conn *websocket.Conn, op string) serverMessage {
	t.Helper()
	readCtx, cancel := context.WithTimeout(ctx, 5*time.Second)
	defer cancel()
	for {
		_, data, err := conn.Read(readCtx)
		if err != nil {
			t.Fatalf("waiting for %q: %v", op, err)
		}
		var msg serverMessage
		if err := json.Unmarshal(data, &msg); err != nil {
			t.Fatalf("frame %s: %v", data, err)
		}
		if msg.Op == op {
			return msg
		}
	}
}

// stallableHub returns a running hub whose loop can be held up on demand:
// after stall() the next fan-out to "gate" blocks inside Run's authorization
// recheck until release is called. stall waits until the loop is held.
func stallableHub(t *testing.T, ctx context.Context) (h *Hub, stall func(), release func()) {
	t.Helper()
	var (
		mu      sync.Mutex
		armed   bool
		entered = make(chan struct{})
		gate    = make(chan struct{})
	)
	h = New(func(_ context.Context, _ int64, topic string) bool {
		mu.Lock()
		block := armed && topic == "gate"
		mu.Unlock()
		if block {
			close(entered)
			<-gate
		}
		return true
	})
	// Without caching every fan-out reaches the authorizer above.
	h.authTTL = 0
	go h.Run(ctx)
	var once sync.Once
	release = func() { once.Do(func() { close(gate) }) }
	// A failing test must not leave the loop held.
	t.Cleanup(release)
	stall = func() {
		mu.Lock()
		armed = true
		mu.Unlock()
		h.Publish(Event{Topic: "gate", Type: "stall"})
		select {
		case <-entered:
		case <-time.After(5 * time.Second):
			t.Fatal("the hub loop never reached the stalled authorizer")
		}
	}
	return h, stall, release
}

// A subscribe followed straight away by an unsubscribe for the same topic
// must leave the client unsubscribed. Each round holds the hub loop while both
// requests queue, so a loop that may take them in either order leaves the
// subscription in place about half the time.
func TestSubscribeThenUnsubscribeApplyInOrder(t *testing.T) {
	const (
		rounds = 32
		topic  = "business:42"
	)
	for round := 0; round < rounds; round++ {
		ctx, cancel := context.WithCancel(context.Background())
		h, stall, release := stallableHub(t, ctx)
		conn := dialHub(t, ctx, h)

		// The fan-out needs a subscriber to reach the authorizer.
		if err := conn.Write(ctx, websocket.MessageText, []byte(`{"op":"subscribe","topics":["gate"]}`)); err != nil {
			t.Fatalf("round %d: subscribe to gate: %v", round, err)
		}
		readUntilOp(t, ctx, conn, "subscribed")
		for !hasSubscriber(h, "gate") {
			time.Sleep(time.Millisecond)
		}
		stall()

		for _, frame := range []string{
			`{"op":"subscribe","topics":["` + topic + `"]}`,
			`{"op":"unsubscribe","topics":["` + topic + `"]}`,
		} {
			if err := conn.Write(ctx, websocket.MessageText, []byte(frame)); err != nil {
				t.Fatalf("round %d: write %s: %v", round, frame, err)
			}
		}
		// Let readLoop queue both requests while the loop is held.
		time.Sleep(20 * time.Millisecond)
		release()

		readUntilOp(t, ctx, conn, "unsubscribed")
		// Give a loop that acks before applying the time to apply both.
		time.Sleep(20 * time.Millisecond)
		if hasSubscriber(h, topic) {
			t.Fatalf("round %d: still subscribed to %s after unsubscribing", round, topic)
		}

		_ = conn.CloseNow()
		cancel()
	}
}

// A subscribe beyond maxTopicsPerClient must be refused, and the client must
// be told: the ack leaves the topic out and an error frame names it.
func TestSubscribeOverTheTopicLimitIsRefusedNotAcked(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	h := New(nil)
	go h.Run(ctx)
	conn := dialHub(t, ctx, h)

	subscribe := func(topics []string) {
		t.Helper()
		frame, err := json.Marshal(clientMessage{Op: "subscribe", Topics: topics})
		if err != nil {
			t.Fatal(err)
		}
		if err := conn.Write(ctx, websocket.MessageText, frame); err != nil {
			t.Fatalf("subscribe: %v", err)
		}
	}

	for batch := 0; batch < maxTopicsPerClient/maxTopicsPerSubscribeOp; batch++ {
		topics := make([]string, 0, maxTopicsPerSubscribeOp)
		for i := 0; i < maxTopicsPerSubscribeOp; i++ {
			topics = append(topics, "task:"+strconv.Itoa(batch*maxTopicsPerSubscribeOp+i))
		}
		subscribe(topics)
		if ack := readUntilOp(t, ctx, conn, "subscribed"); len(ack.Topics) != maxTopicsPerSubscribeOp {
			t.Fatalf("batch %d acked %d topics, want %d", batch, len(ack.Topics), maxTopicsPerSubscribeOp)
		}
	}

	const over = "task:over-the-limit"
	subscribe([]string{over})
	if ack := readUntilOp(t, ctx, conn, "subscribed"); len(ack.Topics) != 0 {
		t.Fatalf("ack = %v, want %s left out", ack.Topics, over)
	}
	refused := readUntilOp(t, ctx, conn, "error")
	if len(refused.Topics) != 1 || refused.Topics[0] != over || refused.Error == "" {
		t.Fatalf("error frame = %+v, want a reason and topics [%s]", refused, over)
	}
	if hasSubscriber(h, over) {
		t.Fatalf("the hub subscribed the client to %s beyond the limit", over)
	}
}
