package api

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/accounts"
	"github.com/voxire/onion/internal/modules/finance/journal"
	"github.com/voxire/onion/internal/modules/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/testutil"
)

// heldBy33a stands in for the journal #1883 shipped: it posts two place
// amounts and acknowledges an amount with a third place without posting it.
type heldBy33a struct{ journal *journal.Module }

func (h heldBy33a) DispatchEvent(ctx context.Context, event eventbus.Event) error {
	if event.Type == poscontract.RegisterEntryRecordedType {
		raw, _ := event.Payload.([]byte)
		var entry poscontract.RecordedRegisterEntry
		if err := json.Unmarshal(raw, &entry); err != nil {
			return err
		}
		if dot := strings.IndexByte(entry.Amount, '.'); dot >= 0 && len(entry.Amount)-dot == 4 && !strings.HasSuffix(entry.Amount, "0") {
			return nil
		}
	}
	return h.journal.DispatchEvent(ctx, event)
}

// A release migrates the database, then replaces the worker. Facts the old
// worker held, before the release and while it still runs after the
// migration, are posted by the new worker's replay, each into its own
// business's accounts, exactly and once.
func TestFactsHeldBeforeTheReleaseArePostedByTheNewWorker(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	suffix := time.Now().UnixNano()
	businessA := int64(991_700_000) + suffix%100_000
	businessB := businessA + 100_000
	a := seedRegisterTenant(t, db, businessA, "USD")
	b := seedRegisterTenant(t, db, businessB, "USD")
	t.Cleanup(func() { cleanupFinance(db, businessA); cleanupFinance(db, businessB) })

	service := application.NewService(ctx, infrastructure.NewRepository(db), lebanonAndKuwait())
	service.SetFinancePosting(postingFor(businessA, businessB))
	cashAPI := NewCashAPI(service)
	cashAPI.History = &memoryHistory{}

	record := func(tenant registerTenant, code string, amount float64) int64 {
		t.Helper()
		res, err := cashAPI.CreateRegisterEntry(registerCtx(tenant, "pos:register:use"), entryIn(tenant, code, amount, ""))
		if err != nil {
			t.Fatalf("%s %v: %v", code, amount, err)
		}
		return res.GetEntry().GetId()
	}
	dollarsA := record(a, "USD", 4.5)
	dinarsA := record(a, "KWD", 1.235)
	dinarsB := record(b, "KWD", 2.345)

	newJournal := func() *journal.Module {
		accountsModule := accounts.NewModule(ctx, db)
		m := journal.NewModule(ctx, db)
		m.SetLedgerAccountProvider(accountsModule.LedgerAccountProvider())
		m.SetRegisterAccountProvider(accountsModule.RegisterAccountProvider())
		return m
	}
	oldWorker := eventbus.NewDispatcher(db, heldBy33a{journal: newJournal()}).WithSources(pos.Facts(db))
	for range 50 {
		if pending(t, db, businessA)+pending(t, db, businessB) == 0 {
			break
		}
		if _, err := oldWorker.DispatchBatch(ctx); err != nil {
			t.Logf("dispatch batch: %v", err)
		}
	}
	if n := pending(t, db, businessA) + pending(t, db, businessB); n != 0 {
		t.Fatalf("%d facts were not dispatched", n)
	}
	posted := func(business, entry int64) int {
		t.Helper()
		var n int
		if err := db.QueryRow(`SELECT COUNT(*) FROM finance_journal_entries WHERE business_id = ? AND source_type = 'pos_register_entry' AND source_id = ?`, business, entry).Scan(&n); err != nil {
			t.Fatal(err)
		}
		return n
	}
	if posted(businessA, dollarsA) != 1 || posted(businessA, dinarsA) != 0 || posted(businessB, dinarsB) != 0 {
		t.Fatal("the old worker should post the dollars and hold both dinar entries")
	}

	// They were held well before the release: two hours ago.
	for _, b := range []int64{businessA, businessB} {
		if _, err := db.Exec(`UPDATE platform_events SET dispatched_at = UTC_TIMESTAMP() - INTERVAL 2 HOUR WHERE business_id = ? AND dispatched_at IS NOT NULL`, b); err != nil {
			t.Fatal(err)
		}
	}

	// The migration has run on the test database; the new worker starts, and
	// its first run alone posts what was held.
	newWorker := newJournal()
	if err := newWorker.ReplayHeldRegisterFacts(ctx); err != nil {
		t.Fatalf("first replay: %v", err)
	}
	if posted(businessA, dinarsA) != 1 || posted(businessB, dinarsB) != 1 {
		t.Fatal("the first run must post both held entries")
	}
	if err := newWorker.ReplayHeldRegisterFacts(ctx); err != nil {
		t.Fatalf("second replay: %v", err)
	}
	if posted(businessA, dinarsA) != 1 || posted(businessB, dinarsB) != 1 || posted(businessA, dollarsA) != 1 {
		t.Fatal("each held entry must be posted once, and the dollars not again")
	}
	want := map[int64][]journalLine{
		businessA: {
			{dollarsA, "6000", "USD", "4.500", "0.000"},
			{dollarsA, fmt.Sprintf("1050-%d", a.branchID), "USD", "0.000", "4.500"},
			{dinarsA, "6000", "KWD", "1.235", "0.000"},
			{dinarsA, fmt.Sprintf("1050-%d", a.branchID), "KWD", "0.000", "1.235"},
		},
		businessB: {
			{dinarsB, "6000", "KWD", "2.345", "0.000"},
			{dinarsB, fmt.Sprintf("1050-%d", b.branchID), "KWD", "0.000", "2.345"},
		},
	}
	for business, lines := range want {
		if got := journalLines(t, db, business); fmt.Sprint(got) != fmt.Sprint(lines) {
			t.Fatalf("business %d lines\n got %v\nwant %v", business, got, lines)
		}
	}

	// The old worker still runs for a moment after the new one's first pass,
	// and holds one more: the next run of the job, in its narrower window,
	// posts it.
	lateA := record(a, "KWD", 0.125)
	for range 50 {
		if pending(t, db, businessA) == 0 {
			break
		}
		if _, err := oldWorker.DispatchBatch(ctx); err != nil {
			t.Logf("dispatch batch: %v", err)
		}
	}
	if posted(businessA, lateA) != 0 {
		t.Fatal("the old worker should hold the late dinar entry")
	}
	if err := newWorker.ReplayHeldRegisterFacts(ctx); err != nil {
		t.Fatalf("replay after the overlap: %v", err)
	}
	if posted(businessA, lateA) != 1 {
		t.Fatal("the late held entry must be posted by the next run")
	}
}
