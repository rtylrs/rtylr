package journal

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/platform/eventbus"
	platformjobs "github.com/voxire/onion/internal/platform/jobs"
	"github.com/voxire/onion/internal/testutil"
)

func TestTheWorkerRunsTheHeldFactReplay(t *testing.T) {
	registry := platformjobs.NewRegistry()
	(&Module{replay: &heldReplay{}}).RegisterJobs(context.Background(), registry)
	job, ok := registry.Get(ReplayHeldRegisterFactsJob)
	if !ok || job.Handler == nil || job.Schedule != replayHeldSchedule {
		t.Fatalf("job %+v registered %v, want the replay every ten minutes", job, ok)
	}
}

// The replay reads only Register facts about Register entries: a fact of the
// Register type about anything else is not posted as one.
func TestTheReplayReadsOnlyRegisterEntryFacts(t *testing.T) {
	db := testutil.OpenDB(t)
	business := int64(992_000_000) + time.Now().UnixNano()%100_000
	t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM platform_events WHERE business_id = ?`, business) })
	for i, subject := range []string{"pos_register_entry", "pos_order"} {
		if _, err := db.Exec(`INSERT INTO platform_events (business_id, event_type, subject_type, subject_id, payload, dedupe_key, dispatched_at)
			VALUES (?, 'pos_register_entry_recorded', ?, ?, '{}', ?, UTC_TIMESTAMP())`, business, subject, 500+i, fmt.Sprintf("subject-%d", i)); err != nil {
			t.Fatal(err)
		}
	}
	facts, err := registerFacts{events: eventbus.NewSQLReader(db)}.DispatchedRegisterFacts(context.Background(), time.Now().Add(-time.Hour), 0, 1000)
	if err != nil {
		t.Fatal(err)
	}
	var ours []int64
	for _, f := range facts {
		if f.BusinessID == business {
			ours = append(ours, f.EntryID)
		}
	}
	if fmt.Sprint(ours) != "[500]" {
		t.Fatalf("read entries %v, want only the Register entry 500", ours)
	}
}
