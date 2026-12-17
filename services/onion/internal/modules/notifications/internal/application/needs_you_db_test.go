package application_test

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/coder/websocket"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/platform/wsbus"
)

var waitingFilter = domain.ListFilter{NeedsYou: true}

func (h *emailHarness) page(business, userID int64, filter domain.ListFilter, limit int32, token string) ([]int64, application.NotificationPage) {
	h.t.Helper()
	page, err := h.svc.ListPage(h.ctx, business, userID, filter, limit, token)
	if err != nil {
		h.t.Fatalf("ListPage(%+v): %v", filter, err)
	}
	ids := make([]int64, 0, len(page.Notifications))
	for _, n := range page.Notifications {
		ids = append(ids, n.ID)
	}
	return ids, page
}

// waiting checks the rows and the count together: they must never disagree.
func (h *emailHarness) waiting(step string, filter domain.ListFilter, want ...int64) {
	h.t.Helper()
	filter.NeedsYou = true
	ids, page := h.page(h.biz, prefOwner, filter, 50, "")
	if !sameIDs(ids, want...) {
		h.t.Fatalf("%s: waiting %v, want %v", step, ids, want)
	}
	if page.NeedsYouCount != int64(len(want)) {
		h.t.Fatalf("%s: count %d, want %d", step, page.NeedsYouCount, len(want))
	}
}

// insertRows stores rows for one person straight in the table, created at the
// given age.
func (h *emailHarness) insertRows(business, userID int64, app, eventType string, needsAction bool, age time.Duration, count int) []int64 {
	h.t.Helper()
	ids := make([]int64, 0, count)
	for range count {
		res, err := h.db.ExecContext(h.ctx, `
			INSERT INTO hub_notifications (owner_id, business_id, user_id, app, event_type, title, needs_action, created_at)
			VALUES (?, ?, ?, ?, ?, 'Update', ?, ?)`,
			prefOwner, business, userID, app, eventType, needsAction, h.now.Add(-age))
		if err != nil {
			h.t.Fatalf("insert row: %v", err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			h.t.Fatalf("row id: %v", err)
		}
		ids = append(ids, id)
	}
	return ids
}

func TestNeedsYouListsWhatWaitsHoweverOld(t *testing.T) {
	h := newEmailHarness(t)
	old := h.insertRows(h.biz, prefOwner, "hr", "hr.leave.requested", true, 60*24*time.Hour, 1)[0]
	h.insertRows(h.biz, prefOwner, "flow", "flow.task.commented", false, time.Hour, 60)

	all, _ := h.page(h.biz, prefOwner, domain.ListFilter{}, 50, "")
	if slices.Contains(all, old) {
		t.Fatal("setup: the old row is already on the first page of everything")
	}
	h.waiting("behind 60 newer updates", domain.ListFilter{}, old)

	// Reading it does not handle it.
	if err := h.svc.MarkRead(h.ctx, h.biz, prefOwner, old); err != nil {
		t.Fatal(err)
	}
	h.waiting("after it was read", domain.ListFilter{}, old)
	h.waiting("unread only, after it was read", domain.ListFilter{Unread: true})
}

func TestNeedsYouPagesWithoutGapsAndCountsEveryPage(t *testing.T) {
	h := newEmailHarness(t)
	// One timestamp for all, so only the id orders them.
	want := h.insertRows(h.biz, prefOwner, "flow", "flow.task.assigned", true, time.Hour, 7)
	h.insertRows(h.biz, prefOwner, "flow", "flow.task.commented", false, time.Hour, 5)
	slices.Reverse(want)

	var got []int64
	token := ""
	for range 5 {
		ids, page := h.page(h.biz, prefOwner, waitingFilter, 3, token)
		got = append(got, ids...)
		if page.NeedsYouCount != 7 {
			t.Fatalf("count on the page after %q = %d, want 7", token, page.NeedsYouCount)
		}
		token = page.NextCursor
		if token == "" {
			break
		}
	}
	if !slices.Equal(got, want) {
		t.Fatalf("pages gave %v, want %v", got, want)
	}
}

func TestNeedsYouKeepsToOneBusinessAndOnePerson(t *testing.T) {
	h := newEmailHarness(t)
	other := newBusiness(h.ctx, t, h.db)
	mine := h.insertRows(h.biz, prefOwner, "flow", "flow.task.assigned", true, time.Hour, 1)[0]
	theirs := h.insertRows(h.biz, prefStranger, "flow", "flow.task.assigned", true, time.Hour, 2)
	elsewhere := h.insertRows(other, prefOwner, "flow", "flow.task.assigned", true, time.Hour, 3)

	for _, tc := range []struct {
		name             string
		business, person int64
		want             []int64
	}{
		{"me here", h.biz, prefOwner, []int64{mine}},
		{"someone else here", h.biz, prefStranger, theirs},
		{"me in another business", other, prefOwner, elsewhere},
		{"someone else in another business", other, prefStranger, nil},
	} {
		ids, page := h.page(tc.business, tc.person, waitingFilter, 50, "")
		if !sameIDs(ids, tc.want...) || page.NeedsYouCount != int64(len(tc.want)) {
			t.Errorf("%s: rows %v, count %d; want %v", tc.name, ids, page.NeedsYouCount, tc.want)
		}
	}

	// Nobody can finish another person's item.
	if err := h.svc.Resolve(h.ctx, h.biz, prefStranger, mine); err != nil {
		t.Fatal(err)
	}
	h.waiting("after a stranger pressed Done", domain.ListFilter{}, mine)
}

func TestNeedsYouNarrowsByAppAndKind(t *testing.T) {
	h := newEmailHarness(t)
	assigned := h.insertRows(h.biz, prefOwner, "flow", "flow.task.assigned", true, time.Hour, 1)[0]
	mentioned := h.insertRows(h.biz, prefOwner, "flow", "flow.task.mentioned", true, time.Hour, 1)[0]
	leave := h.insertRows(h.biz, prefOwner, "hr", "hr.leave.requested", true, time.Hour, 1)[0]
	h.insertRows(h.biz, prefOwner, "flow", "flow.task.keyword", false, time.Hour, 1)

	h.waiting("every app", domain.ListFilter{}, assigned, mentioned, leave)
	h.waiting("Work only", domain.ListFilter{App: "flow"}, assigned, mentioned)
	h.waiting("HR only", domain.ListFilter{App: "hr"}, leave)
	h.waiting("mentions", domain.ListFilter{Kind: "mentioned"}, mentioned)
	h.waiting("comments never wait", domain.ListFilter{Kind: "commented"})
}

func TestNeedsYouLetsGoOfWhatIsHandledSnoozedOrHidden(t *testing.T) {
	h := newEmailHarness(t)
	done := h.event(h.biz, "flow.task.assigned", 701, true)
	inBulk := h.event(h.biz, "flow.task.mentioned", 702, true)
	inTheApp := h.event(h.biz, "flow.task.due_soon", 703, true)
	snoozed := h.event(h.biz, "flow.task.assigned", 704, true)
	emailOnly := h.event(h.biz, "flow.task.assigned", 705, true)
	h.waiting("at first", domain.ListFilter{}, done, inBulk, inTheApp, snoozed, emailOnly)

	if err := h.svc.Resolve(h.ctx, h.biz, prefOwner, done); err != nil {
		t.Fatal(err)
	}
	h.waiting("after Done", domain.ListFilter{}, inBulk, inTheApp, snoozed, emailOnly)

	if _, err := h.svc.Bulk(h.ctx, h.biz, prefOwner, domain.BulkDone, []int64{inBulk}, nil); err != nil {
		t.Fatal(err)
	}
	h.waiting("after Done on several", domain.ListFilter{}, inTheApp, snoozed, emailOnly)

	if err := h.svc.ResolveSubject(h.ctx, domain.Resolution{
		BusinessID: h.biz, App: "flow", SubjectType: "task", SubjectID: 703,
	}); err != nil {
		t.Fatal(err)
	}
	h.waiting("after the task was finished", domain.ListFilter{}, snoozed, emailOnly)

	until := h.now.Add(time.Hour)
	if err := h.svc.Snooze(h.ctx, h.biz, prefOwner, snoozed, &until, h.now); err != nil {
		t.Fatal(err)
	}
	h.waiting("while snoozed", domain.ListFilter{}, emailOnly)
	if err := h.svc.Snooze(h.ctx, h.biz, prefOwner, snoozed, nil, h.now); err != nil {
		t.Fatal(err)
	}
	h.waiting("back from snooze", domain.ListFilter{}, snoozed, emailOnly)

	// Stored for email alone: the person turned it off in the app.
	if _, err := h.db.ExecContext(h.ctx, "UPDATE hub_notifications SET show_in_app = FALSE WHERE id = ?", emailOnly); err != nil {
		t.Fatal(err)
	}
	if err := h.svc.MarkRead(h.ctx, h.biz, prefOwner, snoozed); err != nil {
		t.Fatal(err)
	}
	h.waiting("without email-only rows", domain.ListFilter{}, snoozed)

	// A pause holds email and push; what waits in the app stays listed.
	pause := h.now.Add(time.Hour)
	if err := h.svc.Pause(h.ctx, h.biz, prefOwner, &pause); err != nil {
		t.Fatal(err)
	}
	h.waiting("while paused", domain.ListFilter{}, snoozed)
}

func TestNeedsYouAndDoneCannotBeAskedTogether(t *testing.T) {
	h := newEmailHarness(t)
	_, err := h.svc.ListPage(h.ctx, h.biz, prefOwner, domain.ListFilter{NeedsYou: true, Done: true}, 50, "")
	if !errors.Is(err, application.ErrInvalidFilter) {
		t.Fatalf("got %v, want ErrInvalidFilter", err)
	}
}

// Every event any app sends is in the catalogue. Only comments may come back.
func TestCommentsListsOnlyComments(t *testing.T) {
	h := newEmailHarness(t)
	var want []int64
	for _, event := range domain.Catalog {
		id := h.insertRows(h.biz, prefOwner, event.App, event.Type, false, time.Hour, 1)[0]
		if strings.Contains(event.Type, "comment") {
			want = append(want, id)
		}
	}
	h.insertRows(h.biz, prefStranger, "flow", "flow.task.commented", false, time.Hour, 1)
	if len(want) == 0 {
		t.Fatal("the catalogue has no comment event")
	}
	if got := h.list(domain.ListFilter{Kind: "commented"}); !sameIDs(got, want...) {
		t.Fatalf("comments: %v, want %v", got, want)
	}
}

// Pressing Done in one tab has to reach the person's other tabs, and nobody
// else's.
func TestDoneTellsThePersonsOtherTabs(t *testing.T) {
	h := newEmailHarness(t)
	id := h.event(h.biz, "flow.task.assigned", 801, true)

	ctx, cancel := context.WithCancel(h.ctx)
	t.Cleanup(cancel)
	wsbus.SetDefault(ctx, wsbus.New(func(_ context.Context, userID int64, topic string) bool {
		return topic == fmt.Sprintf("user:%d", userID)
	}))
	mine := listenTo(ctx, t, prefOwner)
	theirs := listenTo(ctx, t, prefStranger)

	if err := h.svc.Resolve(h.ctx, h.biz, prefOwner, id); err != nil {
		t.Fatal(err)
	}
	for _, person := range []int64{prefOwner, prefStranger} {
		wsbus.Publish(wsbus.Event{Topic: fmt.Sprintf("user:%d", person), Type: "test.end"})
	}
	if got := mine(); !slices.Equal(got, []string{"notification.updated"}) {
		t.Errorf("the person's other tab heard %v, want one notification.updated", got)
	}
	if got := theirs(); len(got) != 0 {
		t.Errorf("someone else heard %v", got)
	}
}

// listenTo opens a socket on a person's own topic. The returned function reads
// the event types that arrived before test.end.
func listenTo(ctx context.Context, t *testing.T, userID int64) func() []string {
	t.Helper()
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		wsbus.Default().ServeWS(w, r, userID)
	}))
	t.Cleanup(srv.Close)
	ctx, cancel := context.WithTimeout(ctx, 10*time.Second)
	t.Cleanup(cancel)
	conn, resp, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(srv.URL, "http"), nil)
	if resp != nil && resp.Body != nil {
		_ = resp.Body.Close()
	}
	if err != nil {
		t.Fatalf("dial: %v", err)
	}
	t.Cleanup(func() { _ = conn.CloseNow() })

	topic := fmt.Sprintf("user:%d", userID)
	if err := conn.Write(ctx, websocket.MessageText, fmt.Appendf(nil, `{"op":"subscribe","topics":[%q]}`, topic)); err != nil {
		t.Fatalf("subscribe: %v", err)
	}
	next := func() string {
		_, data, err := conn.Read(ctx)
		if err != nil {
			t.Fatalf("read for user %d: %v", userID, err)
		}
		var frame struct {
			Event *wsbus.Event `json:"event"`
		}
		if err := json.Unmarshal(data, &frame); err != nil {
			t.Fatalf("frame: %v", err)
		}
		if frame.Event == nil {
			return ""
		}
		return frame.Event.Type
	}
	// The hub acks a subscription once it is live.
	if got := next(); got != "" {
		t.Fatalf("first frame was the event %q, want the subscribe ack", got)
	}
	return func() []string {
		var types []string
		for {
			switch got := next(); got {
			case "":
			case "test.end":
				return types
			default:
				types = append(types, got)
			}
		}
	}
}
