package notifications_test

import (
	"context"
	"database/sql"
	"fmt"
	"sync/atomic"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/modules/organization/scopes"
	"github.com/voxire/onion/internal/testutil"
)

// Fixture identities: user 1001 owns businesses 1 and 1001, and user 1002 is
// an active member of business 1.
const (
	fixtureBusiness   int64 = 1
	otherBusiness     int64 = 1001
	fixtureOwner      int64 = 1001
	fixtureMember     int64 = 1002
	nonMember         int64 = 975199
	notificationLimit int32 = 50
)

// appSequence keeps app values distinct when the clock has not moved between
// two calls, which happens on Windows.
var appSequence atomic.Int64

// testApp gives each test its own app value, so rows from other tests or
// earlier runs never leak into the counts, and cleans them up afterwards.
func testApp(t *testing.T, db *sql.DB) string {
	t.Helper()
	app := fmt.Sprintf("t%d", (time.Now().UnixNano()+appSequence.Add(1))%1_000_000_000_000)
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(), "DELETE FROM hub_notifications WHERE app = ?", app)
	})
	return app
}

func newModule(db *sql.DB) *notifications.Module {
	return notifications.NewModule(context.Background(), db).WithMembers(scopes.NewReader(db))
}

func TestNotifyStoresOneRowPerEligibleRecipient(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	app := testApp(t, db)
	module := newModule(db)

	created, err := module.Notify(ctx, notifications.Event{
		BusinessID: fixtureBusiness, App: app, EventType: app + ".task.assigned", Type: "assigned",
		ActorID: fixtureOwner, SubjectType: "task", SubjectID: 42, SubjectTitle: "Fix the till",
		ContextLabel: "Launch", ContextColor: "#0e4d3b", Title: "Assigned to you", Body: "Due Friday",
		Link: "https://portal.rtylr.com/flow/task/42",
		// The actor, a member listed twice, and someone outside the business.
		Recipients: []int64{fixtureOwner, fixtureMember, fixtureMember, nonMember},
	})
	if err != nil {
		t.Fatalf("Notify: %v", err)
	}
	if created != 1 {
		t.Fatalf("created %d rows, want 1 (only the member)", created)
	}

	rows, total, err := module.ListApp(ctx, fixtureBusiness, fixtureMember, app, notificationLimit, 0)
	if err != nil {
		t.Fatalf("ListApp: %v", err)
	}
	if total != 1 || len(rows) != 1 {
		t.Fatalf("member sees %d rows (total %d), want 1", len(rows), total)
	}
	got := rows[0]
	if got.ActorID != fixtureOwner || got.SubjectType != "task" || got.SubjectID != 42 || got.SubjectTitle != "Fix the till" ||
		got.ContextLabel != "Launch" || got.ContextColor != "#0e4d3b" || got.Body != "Due Friday" || got.IsRead || got.CreatedAt.IsZero() {
		t.Errorf("stored row = %+v", got)
	}

	for _, user := range []int64{fixtureOwner, nonMember} {
		if rows, _, err := module.ListApp(ctx, fixtureBusiness, user, app, notificationLimit, 0); err != nil || len(rows) != 0 {
			t.Errorf("user %d got %d rows (err %v), want none", user, len(rows), err)
		}
	}
}

func TestNotifyReadsBackRowsWithoutActorOrSubject(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	app := testApp(t, db)
	module := newModule(db)

	if _, err := module.Notify(ctx, notifications.Event{
		BusinessID: fixtureBusiness, App: app, EventType: app + ".digest", Title: "System notice",
		Recipients: []int64{fixtureMember},
	}); err != nil {
		t.Fatalf("Notify: %v", err)
	}
	rows, _, err := module.ListApp(ctx, fixtureBusiness, fixtureMember, app, notificationLimit, 0)
	if err != nil || len(rows) != 1 {
		t.Fatalf("ListApp = %d rows, %v", len(rows), err)
	}
	if got := rows[0]; got.ActorID != 0 || got.SubjectID != 0 || got.SubjectType != "" || got.Body != "" || got.Link != "" || got.Type != "info" {
		t.Errorf("nullable fields read back as %+v", got)
	}
}

func TestNotifyStoresARepeatedDedupeKeyOnce(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	app := testApp(t, db)
	module := newModule(db)
	event := notifications.Event{
		BusinessID: fixtureBusiness, App: app, EventType: app + ".overdue", Title: "Overdue",
		DedupeKey: "overdue:42:2026-11-28", Recipients: []int64{fixtureMember},
	}

	for attempt, want := range []int{1, 0} {
		created, err := module.Notify(ctx, event)
		if err != nil || created != want {
			t.Fatalf("attempt %d: created %d, %v; want %d", attempt, created, err, want)
		}
	}
	if _, total, _ := module.ListApp(ctx, fixtureBusiness, fixtureMember, app, notificationLimit, 0); total != 1 {
		t.Fatalf("total = %d after a retried event, want 1", total)
	}
}

func TestNotificationsStayInsideTheirBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	app := testApp(t, db)
	module := newModule(db)

	if _, err := module.Notify(ctx, notifications.Event{
		BusinessID: fixtureBusiness, App: app, EventType: app + ".mentioned", Title: "Mentioned",
		Recipients: []int64{fixtureOwner}, ActorID: fixtureMember,
	}); err != nil {
		t.Fatalf("Notify: %v", err)
	}
	rows, _, err := module.ListApp(ctx, fixtureBusiness, fixtureOwner, app, notificationLimit, 0)
	if err != nil || len(rows) != 1 {
		t.Fatalf("owner sees %d rows in the right business, %v", len(rows), err)
	}

	if other, total, err := module.ListApp(ctx, otherBusiness, fixtureOwner, app, notificationLimit, 0); err != nil || total != 0 || len(other) != 0 {
		t.Fatalf("the same user sees %d rows (total %d) from another business, %v", len(other), total, err)
	}
	if err := module.MarkRead(ctx, otherBusiness, fixtureOwner, rows[0].ID); err != nil {
		t.Fatalf("MarkRead: %v", err)
	}
	if err := module.MarkAllAppRead(ctx, otherBusiness, fixtureOwner, app); err != nil {
		t.Fatalf("MarkAllAppRead: %v", err)
	}
	if after, _, _ := module.ListApp(ctx, fixtureBusiness, fixtureOwner, app, notificationLimit, 0); after[0].IsRead {
		t.Fatal("marking read from another business changed this business's row")
	}
}

func TestListAppPagesOneAppAndMarkAllReadStaysInIt(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	app := testApp(t, db)
	otherApp := testApp(t, db)
	module := newModule(db)

	for i := range 5 {
		if _, err := module.Notify(ctx, notifications.Event{
			BusinessID: fixtureBusiness, App: app, EventType: app + ".commented",
			Title: fmt.Sprintf("Comment %d", i), Recipients: []int64{fixtureMember},
		}); err != nil {
			t.Fatalf("Notify %d: %v", i, err)
		}
	}
	if _, err := module.Notify(ctx, notifications.Event{
		BusinessID: fixtureBusiness, App: otherApp, EventType: otherApp + ".paid", Title: "Invoice paid",
		Recipients: []int64{fixtureMember},
	}); err != nil {
		t.Fatalf("Notify other app: %v", err)
	}

	seen := map[int64]bool{}
	for _, offset := range []int32{0, 2, 4} {
		page, total, err := module.ListApp(ctx, fixtureBusiness, fixtureMember, app, 2, offset)
		if err != nil {
			t.Fatalf("ListApp offset %d: %v", offset, err)
		}
		if total != 5 {
			t.Fatalf("total = %d, want 5 (the other app's row must not count)", total)
		}
		for _, row := range page {
			if seen[row.ID] {
				t.Fatalf("row %d appeared on two pages", row.ID)
			}
			seen[row.ID] = true
		}
	}
	if len(seen) != 5 {
		t.Fatalf("paged through %d rows, want 5", len(seen))
	}

	if err := module.MarkAllAppRead(ctx, fixtureBusiness, fixtureMember, app); err != nil {
		t.Fatalf("MarkAllAppRead: %v", err)
	}
	rows, _, _ := module.ListApp(ctx, fixtureBusiness, fixtureMember, otherApp, notificationLimit, 0)
	if len(rows) != 1 || rows[0].IsRead {
		t.Fatal("marking one app read touched another app's notification")
	}
}

type rowState struct{ needsAction, read, resolved bool }

func stateOf(t *testing.T, db *sql.DB, app string, userID int64, eventType string) rowState {
	t.Helper()
	var s rowState
	err := db.QueryRowContext(context.Background(),
		"SELECT needs_action, is_read, resolved_at IS NOT NULL FROM hub_notifications WHERE app = ? AND user_id = ? AND event_type = ?",
		app, userID, eventType).Scan(&s.needsAction, &s.read, &s.resolved)
	if err != nil {
		t.Fatalf("read %s row for user %d: %v", eventType, userID, err)
	}
	return s
}

func TestResolveSubjectSettlesOnlyTheMatchingOpenRows(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	app := testApp(t, db)
	module := newModule(db)
	notify := func(eventType string, needsAction bool, recipients ...int64) {
		t.Helper()
		if _, err := module.Notify(ctx, notifications.Event{
			BusinessID: fixtureBusiness, App: app, EventType: eventType, Title: eventType,
			SubjectType: "task", SubjectID: 77, NeedsAction: needsAction, Recipients: recipients,
		}); err != nil {
			t.Fatalf("Notify %s: %v", eventType, err)
		}
	}
	notify(app+".assigned", true, fixtureMember)
	notify(app+".mentioned", true, fixtureMember, fixtureOwner)
	notify(app+".commented", false, fixtureMember)

	if err := module.ResolveSubject(ctx, notifications.Resolution{
		BusinessID: fixtureBusiness, App: app, SubjectType: "task", SubjectID: 77,
		UserID: fixtureMember, EventType: app + ".mentioned",
	}); err != nil {
		t.Fatalf("ResolveSubject: %v", err)
	}
	if s := stateOf(t, db, app, fixtureMember, app+".mentioned"); !s.resolved || !s.read {
		t.Errorf("the member's mention = %+v, want resolved and read", s)
	}
	if s := stateOf(t, db, app, fixtureOwner, app+".mentioned"); s.resolved {
		t.Error("resolving one recipient settled another recipient's row")
	}
	if s := stateOf(t, db, app, fixtureMember, app+".assigned"); s.resolved {
		t.Error("resolving one event type settled another")
	}

	// Another business's resolution touches nothing here.
	if err := module.ResolveSubject(ctx, notifications.Resolution{
		BusinessID: otherBusiness, App: app, SubjectType: "task", SubjectID: 77,
	}); err != nil {
		t.Fatalf("ResolveSubject other business: %v", err)
	}
	if s := stateOf(t, db, app, fixtureOwner, app+".mentioned"); s.resolved {
		t.Error("another business resolved this business's row")
	}

	if err := module.ResolveSubject(ctx, notifications.Resolution{
		BusinessID: fixtureBusiness, App: app, SubjectType: "task", SubjectID: 77,
	}); err != nil {
		t.Fatalf("ResolveSubject all: %v", err)
	}
	for _, check := range []struct {
		user  int64
		event string
	}{{fixtureMember, app + ".assigned"}, {fixtureOwner, app + ".mentioned"}} {
		if s := stateOf(t, db, app, check.user, check.event); !s.resolved {
			t.Errorf("%s for user %d is still open", check.event, check.user)
		}
	}
	if s := stateOf(t, db, app, fixtureMember, app+".commented"); s.resolved || s.needsAction || s.read {
		t.Errorf("a plain update was changed by resolution: %+v", s)
	}
}

func TestMarkDoneOnlyAffectsTheRecipientsNeedsActionRow(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	app := testApp(t, db)
	module := newModule(db)
	for _, ev := range []struct {
		eventType   string
		needsAction bool
	}{{app + ".assigned", true}, {app + ".commented", false}} {
		if _, err := module.Notify(ctx, notifications.Event{
			BusinessID: fixtureBusiness, App: app, EventType: ev.eventType, Title: ev.eventType,
			NeedsAction: ev.needsAction, Recipients: []int64{fixtureMember},
		}); err != nil {
			t.Fatalf("Notify: %v", err)
		}
	}
	rows, _, err := module.ListApp(ctx, fixtureBusiness, fixtureMember, app, notificationLimit, 0)
	if err != nil || len(rows) != 2 {
		t.Fatalf("ListApp = %d rows, %v", len(rows), err)
	}
	ids := map[string]int64{}
	for _, r := range rows {
		ids[r.EventType] = r.ID
	}

	// Someone else, and the same person in another business, cannot finish it.
	if err := module.MarkDone(ctx, fixtureBusiness, fixtureOwner, ids[app+".assigned"]); err != nil {
		t.Fatalf("MarkDone as another user: %v", err)
	}
	if err := module.MarkDone(ctx, otherBusiness, fixtureMember, ids[app+".assigned"]); err != nil {
		t.Fatalf("MarkDone from another business: %v", err)
	}
	if s := stateOf(t, db, app, fixtureMember, app+".assigned"); s.resolved || s.read {
		t.Fatalf("another user or business changed the row: %+v", s)
	}

	if err := module.MarkDone(ctx, fixtureBusiness, fixtureMember, ids[app+".assigned"]); err != nil {
		t.Fatalf("MarkDone: %v", err)
	}
	if s := stateOf(t, db, app, fixtureMember, app+".assigned"); !s.resolved || !s.read {
		t.Errorf("done row = %+v, want resolved and read", s)
	}
	// Done only applies to rows that asked for action.
	if err := module.MarkDone(ctx, fixtureBusiness, fixtureMember, ids[app+".commented"]); err != nil {
		t.Fatalf("MarkDone on an update: %v", err)
	}
	if s := stateOf(t, db, app, fixtureMember, app+".commented"); s.resolved {
		t.Error("an update without needs-action was marked done")
	}
}
