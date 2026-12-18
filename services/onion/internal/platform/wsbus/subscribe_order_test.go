package wsbus

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"slices"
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

		// ServeWS reads no frame until Run has taken the registration, so the
		// subscribe cannot reach the loop ahead of it however late Run starts,
		// and with the hub as it is this wait always runs out its 20 ms. It
		// stays because a hub that let readLoop start early would queue the
		// subscribe here, and that is the timing this test exists to catch.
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

		// The loop applies the subscribe and queues the ack under the same
		// lock, so once the ack is read the subscription must already be
		// there. A hub that acks before applying fails here.
		if !hasSubscriber(h, topic) {
			t.Fatalf("round %d: acked the subscription to %s before applying it", round, topic)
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
func dialHub(ctx context.Context, t *testing.T, h *Hub) *websocket.Conn {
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
func readUntilOp(ctx context.Context, t *testing.T, conn *websocket.Conn, op string) serverMessage {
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
// configure runs before the loop starts.
func stallableHub(ctx context.Context, t *testing.T, configure ...func(*Hub)) (h *Hub, stall, release func()) {
	t.Helper()
	var (
		mu          sync.Mutex
		armed       bool
		entered     = make(chan struct{})
		enteredOnce sync.Once
		gate        = make(chan struct{})
	)
	h = New(func(_ context.Context, _ int64, topic string) bool {
		mu.Lock()
		block := armed && topic == "gate"
		mu.Unlock()
		if block {
			enteredOnce.Do(func() { close(entered) })
			<-gate
		}
		return true
	})
	// Without caching every fan-out reaches the authorizer above.
	h.authTTL = 0
	for _, fn := range configure {
		fn(h)
	}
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
		h, stall, release := stallableHub(ctx, t)
		conn := dialHub(ctx, t, h)

		// The fan-out needs a subscriber to reach the authorizer.
		if err := conn.Write(ctx, websocket.MessageText, []byte(`{"op":"subscribe","topics":["gate"]}`)); err != nil {
			t.Fatalf("round %d: subscribe to gate: %v", round, err)
		}
		readUntilOp(ctx, t, conn, "subscribed")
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
		// Hold the loop until readLoop has queued both requests, so the loop
		// must choose their order.
		deadline := time.Now().Add(5 * time.Second)
		for len(h.control) < 2 {
			if time.Now().After(deadline) {
				t.Fatalf("round %d: the two requests never queued", round)
			}
			time.Sleep(time.Millisecond)
		}
		release()

		// The ack is queued only after the unsubscribe is applied.
		readUntilOp(ctx, t, conn, "unsubscribed")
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
	conn := dialHub(ctx, t, h)

	holdTopics(ctx, t, conn, maxTopicsPerClient)

	const over = "task:over-the-limit"
	if ack := subscribeTopics(ctx, t, conn, []string{over}); len(ack.Topics) != 0 {
		t.Fatalf("ack = %v, want %s left out", ack.Topics, over)
	}
	refused := readUntilOp(ctx, t, conn, "error")
	if len(refused.Topics) != 1 || refused.Topics[0] != over || refused.Error == "" {
		t.Fatalf("error frame = %+v, want a reason and topics [%s]", refused, over)
	}
	if hasSubscriber(h, over) {
		t.Fatalf("the hub subscribed the client to %s beyond the limit", over)
	}
}

// A subscribe that crosses the limit part way through is split: the topics
// that fit are acked and held, and only the rest are refused.
func TestSubscribeAcrossTheTopicLimitSplitsAckAndRefusal(t *testing.T) {
	const (
		held      = maxTopicsPerClient - 6
		requested = 10
	)
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	h := New(nil)
	go h.Run(ctx)
	conn := dialHub(ctx, t, h)
	holdTopics(ctx, t, conn, held)

	topics := make([]string, 0, requested)
	for i := 0; i < requested; i++ {
		topics = append(topics, "project:"+strconv.Itoa(i))
	}
	ack := subscribeTopics(ctx, t, conn, topics)
	refused := readUntilOp(ctx, t, conn, "error")

	fits := maxTopicsPerClient - held
	if !slices.Equal(ack.Topics, topics[:fits]) {
		t.Fatalf("acked %v, want %v", ack.Topics, topics[:fits])
	}
	if !slices.Equal(refused.Topics, topics[fits:]) || refused.Error == "" {
		t.Fatalf("error frame = %+v, want a reason and topics %v", refused, topics[fits:])
	}
	for i, topic := range topics {
		if got, want := hasSubscriber(h, topic), i < fits; got != want {
			t.Fatalf("subscribed to %s = %v, want %v", topic, got, want)
		}
	}
}

// subscribeTopics sends one subscribe frame for topics and returns its ack.
func subscribeTopics(ctx context.Context, t *testing.T, conn *websocket.Conn, topics []string) serverMessage {
	t.Helper()
	frame, err := json.Marshal(clientMessage{Op: "subscribe", Topics: topics})
	if err != nil {
		t.Fatal(err)
	}
	if err := conn.Write(ctx, websocket.MessageText, frame); err != nil {
		t.Fatalf("subscribe: %v", err)
	}
	return readUntilOp(ctx, t, conn, "subscribed")
}

// holdTopics subscribes the client to n distinct task topics, in frames no
// larger than the hub accepts, and checks every one is acked.
func holdTopics(ctx context.Context, t *testing.T, conn *websocket.Conn, n int) {
	t.Helper()
	for first := 0; first < n; first += maxTopicsPerSubscribeOp {
		topics := make([]string, 0, maxTopicsPerSubscribeOp)
		for i := first; i < n && i < first+maxTopicsPerSubscribeOp; i++ {
			topics = append(topics, "task:"+strconv.Itoa(i))
		}
		if ack := subscribeTopics(ctx, t, conn, topics); len(ack.Topics) != len(topics) {
			t.Fatalf("acked %d of %d topics from task:%d", len(ack.Topics), len(topics), first)
		}
	}
}

// A client whose request is waiting on a held hub loop must still end when
// its connection is cancelled. Otherwise readLoop never returns, ServeWS never
// reaches its unregister and close, and the connection's goroutine leaks.
func TestReadLoopEndsWhileWaitingOnAHeldHubLoop(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	// Unbuffered, so the request below waits on the held loop at once.
	h, stall, _ := stallableHub(ctx, t, func(h *Hub) { h.control = make(chan controlOp) })

	served := make(chan struct{})
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h.ServeWS(w, r, 1)
		close(served)
	}))
	defer srv.Close()
	conn, resp, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(srv.URL, "http"), nil)
	if resp != nil && resp.Body != nil {
		_ = resp.Body.Close()
	}
	if err != nil {
		t.Fatalf("websocket.Dial: %v", err)
	}
	defer func() { _ = conn.CloseNow() }()

	if err := conn.Write(ctx, websocket.MessageText, []byte(`{"op":"subscribe","topics":["gate"]}`)); err != nil {
		t.Fatalf("subscribe to gate: %v", err)
	}
	readUntilOp(ctx, t, conn, "subscribed")
	stall()

	if err := conn.Write(ctx, websocket.MessageText, []byte(`{"op":"subscribe","topics":["business:42"]}`)); err != nil {
		t.Fatalf("subscribe: %v", err)
	}
	// Keep reading, as a real client does, so the server's close handshake
	// is answered once ServeWS gets that far.
	go func() {
		for {
			if _, _, err := conn.Read(ctx); err != nil {
				return
			}
		}
	}()
	// readLoop is now waiting to hand the request to the held loop. Cancel
	// the client the way a failed write or a server shutdown does.
	time.Sleep(50 * time.Millisecond)
	h.mu.RLock()
	for c := range h.clients {
		c.cancel()
	}
	h.mu.RUnlock()

	select {
	case <-served:
	case <-time.After(3 * time.Second):
		t.Fatal("ServeWS did not return: readLoop is stuck sending to the held hub loop")
	}
}

// An ack must mean the hub has applied the request. The loop is held from
// before the client subscribes until after the request is queued, so a hub
// that acks before applying has already sent the ack while the subscription
// cannot exist yet. Checking the hub straight after an ack with the loop
// running does not show this: the loop applies the subscribe before the client
// has read the ack.
func TestSubscribeAckArrivesOnlyOnceApplied(t *testing.T) {
	const topic = "business:42"
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	h, stall, release := stallableHub(ctx, t)
	conn := dialHub(ctx, t, h)

	if err := conn.Write(ctx, websocket.MessageText, []byte(`{"op":"subscribe","topics":["gate"]}`)); err != nil {
		t.Fatalf("subscribe to gate: %v", err)
	}
	readUntilOp(ctx, t, conn, "subscribed")
	for !hasSubscriber(h, "gate") {
		time.Sleep(time.Millisecond)
	}
	stall()

	// A read whose context ends closes the connection, so frames are read in
	// the background and the test waits on them with a timer instead.
	acks := make(chan serverMessage, 1)
	go func() {
		for {
			_, data, err := conn.Read(ctx)
			if err != nil {
				return
			}
			var msg serverMessage
			if json.Unmarshal(data, &msg) == nil && msg.Op == "subscribed" {
				acks <- msg
				return
			}
		}
	}()

	if err := conn.Write(ctx, websocket.MessageText, []byte(`{"op":"subscribe","topics":["`+topic+`"]}`)); err != nil {
		t.Fatalf("subscribe: %v", err)
	}
	deadline := time.Now().Add(5 * time.Second)
	for len(h.control) == 0 {
		if time.Now().After(deadline) {
			t.Fatal("the subscribe never queued")
		}
		time.Sleep(time.Millisecond)
	}

	// The loop is still held, so no ack may arrive.
	select {
	case ack := <-acks:
		t.Fatalf("ack %v arrived while the hub loop was held, before it applied the subscribe", ack.Topics)
	case <-time.After(100 * time.Millisecond):
	}
	release()

	select {
	case <-acks:
	case <-ctx.Done():
		t.Fatal("no ack after the hub loop was released")
	}
	if !hasSubscriber(h, topic) {
		t.Fatalf("acked the subscription to %s before applying it", topic)
	}
}
