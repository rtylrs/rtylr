package eventbus_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/testutil"
)

func TestListDispatchedReadsOneTypeInItsWindowAfterTheCursor(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	businessA := int64(991_900_000) + time.Now().UnixNano()%100_000
	businessB := businessA + 100_000
	t.Cleanup(func() {
		_, _ = db.Exec(`DELETE FROM platform_events WHERE business_id IN (?, ?)`, businessA, businessB)
	})
	insert := func(business int64, kind string, subject int64, dispatched string) uint64 {
		t.Helper()
		res, err := db.Exec(`INSERT INTO platform_events (business_id, event_type, subject_type, subject_id, payload, dedupe_key, dispatched_at)
			VALUES (?, ?, 'pos_register_entry', ?, '{"amount":"1.235"}', ?, `+dispatched+`)`, business, kind, subject, fmt.Sprintf("rd-%d-%d-%s", business, subject, kind))
		if err != nil {
			t.Fatal(err)
		}
		id, _ := res.LastInsertId()
		return uint64(id)
	}
	first := insert(businessA, "pos_register_entry_recorded", 1, "UTC_TIMESTAMP()")
	insert(businessA, "pos_order_completed", 2, "UTC_TIMESTAMP()")                          // another type
	insert(businessA, "pos_register_entry_recorded", 3, "NULL")                             // not dispatched
	insert(businessA, "pos_register_entry_recorded", 4, "UTC_TIMESTAMP() - INTERVAL 1 DAY") // before the window
	second := insert(businessB, "pos_register_entry_recorded", 5, "UTC_TIMESTAMP()")        // another business

	since := time.Now().Add(-time.Hour)
	ours := func(events []eventbus.DispatchedEvent) []string {
		var out []string
		for _, e := range events {
			if e.BusinessID == businessA || e.BusinessID == businessB {
				out = append(out, fmt.Sprintf("%d:%d:%d", e.ID, e.BusinessID, e.SubjectID))
				if raw, _ := e.Payload.([]byte); string(raw) != `{"amount": "1.235"}` && string(raw) != `{"amount":"1.235"}` {
					t.Errorf("payload %q", raw)
				}
				if e.DispatchedAt.IsZero() {
					t.Errorf("event %d has no dispatch time", e.ID)
				}
			}
		}
		return out
	}
	events, err := eventbus.NewSQLReader(db).ListDispatched(ctx, "pos_register_entry_recorded", since, 0, 1000)
	if err != nil {
		t.Fatal(err)
	}
	want := []string{fmt.Sprintf("%d:%d:1", first, businessA), fmt.Sprintf("%d:%d:5", second, businessB)}
	if got := ours(events); fmt.Sprint(got) != fmt.Sprint(want) {
		t.Fatalf("dispatched %v, want %v", got, want)
	}
	events, err = eventbus.NewSQLReader(db).ListDispatched(ctx, "pos_register_entry_recorded", since, first, 1000)
	if err != nil {
		t.Fatal(err)
	}
	if got := ours(events); fmt.Sprint(got) != fmt.Sprint(want[1:]) {
		t.Fatalf("after the cursor %v, want %v", got, want[1:])
	}
}
