package application_test

import (
	"database/sql"
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
)

// event stores one notification for the owner in the harness business.
func (h *emailHarness) event(business int64, eventType string, subjectID int64, needsAction bool) int64 {
	h.t.Helper()
	if _, err := h.svc.Notify(h.ctx, domain.Event{
		BusinessID: business, App: "flow", EventType: eventType, Title: "Update", Body: "Before Friday",
		ActorID: prefStranger, SubjectType: "task", SubjectID: subjectID, SubjectTitle: "Order winter stock",
		ContextLabel: "Storefront", Link: "/flow/task/9", Recipients: []int64{prefOwner}, NeedsAction: needsAction,
	}); err != nil {
		h.t.Fatalf("Notify: %v", err)
	}
	return ownRowID(h.ctx, h.t, h.db, business, subjectID)
}

func (h *emailHarness) list(filter domain.ListFilter) []int64 {
	h.t.Helper()
	page, err := h.svc.ListPage(h.ctx, h.biz, prefOwner, filter, 50, "")
	if err != nil {
		h.t.Fatalf("ListPage(%+v): %v", filter, err)
	}
	out := make([]int64, 0, len(page.Notifications))
	for _, n := range page.Notifications {
		out = append(out, n.ID)
	}
	return out
}

type rowState struct {
	read     bool
	resolved bool
	snoozed  bool
}

func (h *emailHarness) state(id int64) rowState {
	h.t.Helper()
	var s rowState
	var resolved, snoozed sql.NullTime
	if err := h.db.QueryRowContext(h.ctx, "SELECT is_read, resolved_at, snoozed_until FROM hub_notifications WHERE id = ?", id).
		Scan(&s.read, &resolved, &snoozed); err != nil {
		h.t.Fatalf("read row %d: %v", id, err)
	}
	s.resolved, s.snoozed = resolved.Valid, snoozed.Valid
	return s
}

func sameIDs(got []int64, want ...int64) bool {
	if len(got) != len(want) {
		return false
	}
	seen := map[int64]bool{}
	for _, id := range got {
		seen[id] = true
	}
	for _, id := range want {
		if !seen[id] {
			return false
		}
	}
	return true
}

func TestListFiltersByKindUnreadAndDone(t *testing.T) {
	h := newEmailHarness(t)
	assigned := h.event(h.biz, "flow.task.assigned", 101, true)
	mentioned := h.event(h.biz, "flow.task.mentioned", 102, true)
	commented := h.event(h.biz, "flow.task.commented", 103, false)

	if got := h.list(domain.ListFilter{}); !sameIDs(got, assigned, mentioned, commented) {
		t.Fatalf("everything: %v", got)
	}
	if got := h.list(domain.ListFilter{Kind: "mentioned"}); !sameIDs(got, mentioned) {
		t.Fatalf("mentions: %v, want only %d", got, mentioned)
	}

	if err := h.svc.MarkRead(h.ctx, h.biz, prefOwner, commented); err != nil {
		t.Fatal(err)
	}
	if got := h.list(domain.ListFilter{Unread: true}); !sameIDs(got, assigned, mentioned) {
		t.Fatalf("unread: %v", got)
	}
	if got := h.list(domain.ListFilter{Kind: "assigned", Unread: true}); !sameIDs(got, assigned) {
		t.Fatalf("unread assignments: %v", got)
	}

	// Done history: handled requests only, not plain updates that were read.
	if got := h.list(domain.ListFilter{Done: true}); len(got) != 0 {
		t.Fatalf("nothing is done yet, got %v", got)
	}
	if err := h.svc.Resolve(h.ctx, h.biz, prefOwner, assigned); err != nil {
		t.Fatal(err)
	}
	if got := h.list(domain.ListFilter{Done: true}); !sameIDs(got, assigned) {
		t.Fatalf("done: %v, want only %d", got, assigned)
	}
	// It goes back 30 days.
	if _, err := h.db.ExecContext(h.ctx, "UPDATE hub_notifications SET resolved_at = ? WHERE id = ?",
		h.now.Add(-31*24*time.Hour), assigned); err != nil {
		t.Fatal(err)
	}
	if got := h.list(domain.ListFilter{Done: true}); len(got) != 0 {
		t.Fatalf("done 31 days ago is still listed: %v", got)
	}

	for _, bad := range []domain.ListFilter{{Kind: "reaction"}, {Kind: "%"}, {App: string(make([]byte, 40))}} {
		if _, err := h.svc.ListPage(h.ctx, h.biz, prefOwner, bad, 50, ""); !errors.Is(err, application.ErrInvalidFilter) {
			t.Errorf("filter %+v: got %v, want ErrInvalidFilter", bad, err)
		}
	}
}

func TestBulkActionsChangeOnlyTheCallersRows(t *testing.T) {
	h := newEmailHarness(t)
	assigned := h.event(h.biz, "flow.task.assigned", 201, true)
	commented := h.event(h.biz, "flow.task.commented", 202, false)
	// The same person's notification in another workspace: out of reach here.
	other := newBusiness(h.ctx, t, h.db)
	elsewhere := h.event(other, "flow.task.assigned", 203, true)

	changed, err := h.svc.Bulk(h.ctx, h.biz, prefOwner, domain.BulkRead, []int64{assigned, commented, commented, elsewhere}, nil)
	if err != nil || changed != 2 {
		t.Fatalf("read: changed %d, err %v; want 2", changed, err)
	}
	if !h.state(assigned).read || !h.state(commented).read || h.state(elsewhere).read {
		t.Fatal("read touched the wrong rows")
	}

	if _, err := h.svc.Bulk(h.ctx, h.biz, prefOwner, domain.BulkUnread, []int64{assigned}, nil); err != nil {
		t.Fatal(err)
	}
	if h.state(assigned).read {
		t.Fatal("unread left the row read")
	}

	if _, err := h.svc.Bulk(h.ctx, h.biz, prefOwner, domain.BulkDone, []int64{assigned, commented, elsewhere}, nil); err != nil {
		t.Fatal(err)
	}
	if s := h.state(assigned); !s.resolved || !s.read {
		t.Fatalf("done request: %+v", s)
	}
	// An update that never asked for anything is only read, so it stays out of Done.
	if s := h.state(commented); s.resolved || !s.read {
		t.Fatalf("done update: %+v", s)
	}
	if s := h.state(elsewhere); s.resolved {
		t.Fatal("done reached another workspace")
	}

	until := h.now.Add(3 * time.Hour)
	if _, err := h.svc.Bulk(h.ctx, h.biz, prefOwner, domain.BulkSnooze, []int64{commented}, &until); err != nil {
		t.Fatal(err)
	}
	if s := h.state(commented); !s.snoozed || s.read {
		t.Fatalf("snoozed: %+v; want snoozed and unread", s)
	}
	if got := h.list(domain.ListFilter{}); !sameIDs(got, assigned) {
		t.Fatalf("a snoozed row is still listed: %v", got)
	}
}

func TestBulkRefusesWhatItCannotDo(t *testing.T) {
	h := newEmailHarness(t)
	id := h.event(h.biz, "flow.task.assigned", 301, true)
	past, far := h.now.Add(-time.Minute), h.now.Add(31*24*time.Hour)
	tooMany := make([]int64, 201)
	for i := range tooMany {
		tooMany[i] = int64(i + 1)
	}
	cases := map[string]struct {
		action string
		ids    []int64
		until  *time.Time
	}{
		"no ids":          {domain.BulkRead, nil, nil},
		"too many":        {domain.BulkRead, tooMany, nil},
		"bad id":          {domain.BulkRead, []int64{id, 0}, nil},
		"unknown action":  {"delete", []int64{id}, nil},
		"snooze no time":  {domain.BulkSnooze, []int64{id}, nil},
		"snooze the past": {domain.BulkSnooze, []int64{id}, &past},
		"snooze too long": {domain.BulkSnooze, []int64{id}, &far},
	}
	for name, c := range cases {
		if _, err := h.svc.Bulk(h.ctx, h.biz, prefOwner, c.action, c.ids, c.until); !errors.Is(err, application.ErrInvalidPreference) {
			t.Errorf("%s: got %v, want ErrInvalidPreference", name, err)
		}
	}
	if s := h.state(id); s.read || s.snoozed || s.resolved {
		t.Fatalf("a refused action changed the row: %+v", s)
	}
}

func TestPauseHoldsEmailAndResumingReleasesIt(t *testing.T) {
	h := newEmailHarness(t)
	until := h.now.Add(2 * time.Hour)
	if err := h.svc.Pause(h.ctx, h.biz, prefOwner, &until); err != nil {
		t.Fatal(err)
	}
	prefs, err := h.svc.GetPreferences(h.ctx, h.biz, prefOwner)
	if err != nil {
		t.Fatal(err)
	}
	if p := prefs.Delivery.PausedUntil; p == nil || !p.Equal(until) {
		t.Fatalf("paused until %v, want %v", p, until)
	}

	id := h.event(h.biz, "flow.task.assigned", 401, true)
	h.at(10 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 0 || h.emailedAt(id).Valid {
		t.Fatal("an email went out during the pause")
	}
	// The bell still has it.
	if got := h.list(domain.ListFilter{}); !sameIDs(got, id) {
		t.Fatalf("the bell lost the row during the pause: %v", got)
	}

	if err := h.svc.Pause(h.ctx, h.biz, prefOwner, nil); err != nil {
		t.Fatal(err)
	}
	h.sendDue()
	if len(h.mail.sent) != 1 {
		t.Fatalf("after resuming sent %d emails, want 1", len(h.mail.sent))
	}
}

func TestResumingEarlyKeepsTheGrace(t *testing.T) {
	h := newEmailHarness(t)
	until := h.now.Add(time.Hour)
	if err := h.svc.Pause(h.ctx, h.biz, prefOwner, &until); err != nil {
		t.Fatal(err)
	}
	h.event(h.biz, "flow.task.assigned", 501, true)
	h.at(time.Minute)
	if err := h.svc.Pause(h.ctx, h.biz, prefOwner, nil); err != nil {
		t.Fatal(err)
	}
	h.sendDue()
	if len(h.mail.sent) != 0 {
		t.Fatal("resuming sent an email before its five minutes were up")
	}
	h.at(5 * time.Minute)
	h.sendDue()
	if len(h.mail.sent) != 1 {
		t.Fatalf("sent %d emails once the grace ended, want 1", len(h.mail.sent))
	}
}

func TestPauseHoldsPushToo(t *testing.T) {
	h := newPushHarness(t)
	if err := h.svc.SubscribePush(h.ctx, prefOwner, device(t, 1)); err != nil {
		t.Fatal(err)
	}
	until := h.now.Add(time.Hour)
	if err := h.svc.Pause(h.ctx, h.biz, prefOwner, &until); err != nil {
		t.Fatal(err)
	}
	h.event(h.biz, assignEvent, 601, true)
	h.at(2 * time.Minute)
	h.sendPushes()
	if len(h.push.sent) != 0 {
		t.Fatal("a push went out during the pause")
	}
	h.at(time.Hour)
	h.sendPushes()
	if len(h.push.sent) != 1 {
		t.Fatalf("after the pause sent %d pushes, want 1", len(h.push.sent))
	}
}

func TestPauseValidation(t *testing.T) {
	h := newEmailHarness(t)
	for name, until := range map[string]time.Time{
		"in the past": h.now.Add(-time.Minute),
		"too long":    h.now.Add(31 * 24 * time.Hour),
	} {
		if err := h.svc.Pause(h.ctx, h.biz, prefOwner, &until); !errors.Is(err, application.ErrInvalidPreference) {
			t.Errorf("%s: got %v, want ErrInvalidPreference", name, err)
		}
	}
	// Resuming when nothing is paused is fine.
	if err := h.svc.Pause(h.ctx, h.biz, prefOwner, nil); err != nil {
		t.Fatal(err)
	}
}
