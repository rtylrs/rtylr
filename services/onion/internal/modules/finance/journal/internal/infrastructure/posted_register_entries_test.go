package infrastructure

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

func TestPostedRegisterEntriesAnswersForTheBusinessAlone(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := NewRepository(db)
	businessA := int64(991_800_000) + time.Now().UnixNano()%100_000
	businessB := businessA + 100_000
	t.Cleanup(func() {
		_, _ = db.Exec(`DELETE FROM finance_journal_entries WHERE business_id IN (?, ?)`, businessA, businessB)
	})
	mustExec(t, db, `INSERT INTO finance_journal_entries (owner_id, business_id, date, description, status, source_type, source_id)
		VALUES (?, ?, '2026-12-15', 'posted', 'posted', 'pos_register_entry', 702), (?, ?, '2026-12-15', 'expense', 'posted', 'expense', 703)`,
		businessA, businessA, businessA, businessA)

	got, err := repo.PostedRegisterEntries(context.Background(), businessA, []int64{701, 702, 703})
	if err != nil || fmt.Sprint(got) != "map[702:true]" {
		t.Fatalf("business A posted %v (%v), want only 702", got, err)
	}
	got, err = repo.PostedRegisterEntries(context.Background(), businessB, []int64{702})
	if err != nil || len(got) != 0 {
		t.Fatalf("business B posted %v (%v), want none: 702 is business A's", got, err)
	}
	if got, err := repo.PostedRegisterEntries(context.Background(), businessA, nil); err != nil || len(got) != 0 {
		t.Fatalf("no entries gave %v (%v)", got, err)
	}
}
