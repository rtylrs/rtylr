package wsbus

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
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
		for len(h.subscribe) == 0 && time.Now().Before(settle) {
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

		// The ack is sent once the subscribe is handed to the loop, so the
		// loop applies it shortly after. The deadline only bounds a failure.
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
