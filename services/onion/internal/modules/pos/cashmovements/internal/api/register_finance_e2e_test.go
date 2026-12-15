package api

import (
	"context"
	"database/sql"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/accounts"
	"github.com/voxire/onion/internal/modules/finance/journal"
	"github.com/voxire/onion/internal/modules/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/testutil"
)

type journalLine struct {
	entry    int64
	code     string
	currency string
	debit    string
	credit   string
}

// End to end, as the worker runs it: entries recorded through the API publish
// their facts to the POS outbox, the dispatcher relays them to the journal
// module, and each posts once into the business's accounts in its currency.
func TestRegisterEntriesReachTheJournalThroughTheOutboxAndTheDispatcher(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	business := int64(991_300_000) + time.Now().UnixNano()%100_000
	a := seedRegisterTenant(t, db, business, "USD")
	t.Cleanup(func() { cleanupFinance(db, business) })

	service := application.NewService(ctx, infrastructure.NewRepository(db), lebanonAndKuwait())
	service.SetFinancePosting(postingFor(business))
	cashAPI := NewCashAPI(service)
	cashAPI.History = &memoryHistory{}
	rctx := registerCtx(a, "pos:register:use")
	suffix := time.Now().UnixNano()

	drop, err := cashAPI.CreateRegisterEntry(rctx, entryRequest(a, fmt.Sprintf("e2e-drop-%d", suffix), "drop", 40.25))
	if err != nil {
		t.Fatalf("drop: %v", err)
	}
	swap, err := cashAPI.CreateCurrencySwap(rctx, swapRequest(a, "USD", 10, "LBP", 895000))
	if err != nil {
		t.Fatalf("swap: %v", err)
	}
	// A dinar amount with fils in the third place is held: it never posts
	// rounded, and it does not block the others.
	held, err := cashAPI.CreateRegisterEntry(rctx, entryIn(a, "KWD", 1.235, ""))
	if err != nil {
		t.Fatalf("held: %v", err)
	}
	dropID, outID, inID, heldID := drop.GetEntry().GetId(), swap.GetSwap().GetOutLeg().GetId(), swap.GetSwap().GetInLeg().GetId(), held.GetEntry().GetId()

	accountsModule := accounts.NewModule(ctx, db)
	journalModule := journal.NewModule(ctx, db)
	journalModule.SetLedgerAccountProvider(accountsModule.LedgerAccountProvider())
	journalModule.SetRegisterAccountProvider(accountsModule.RegisterAccountProvider())
	dispatcher := eventbus.NewDispatcher(db, journalModule).WithSources(pos.Facts(db))

	// Facts left by other tests share the queue, so drain until ours are in.
	for range 50 {
		if pending(t, db, business) == 0 {
			break
		}
		if _, err := dispatcher.DispatchBatch(ctx); err != nil {
			t.Logf("dispatch batch: %v", err)
		}
	}
	if n := pending(t, db, business); n != 0 {
		t.Fatalf("%d facts of this business were not dispatched", n)
	}

	got := journalLines(t, db, business)
	loc := a.branchID
	want := []journalLine{
		{dropID, fmt.Sprintf("1060-%d", loc), "USD", "40.25", "0.00"},
		{dropID, fmt.Sprintf("1050-%d", loc), "USD", "0.00", "40.25"},
		{outID, "1090", "USD", "10.00", "0.00"},
		{outID, fmt.Sprintf("1050-%d", loc), "USD", "0.00", "10.00"},
		{inID, fmt.Sprintf("1050-%d", loc), "LBP", "895000.00", "0.00"},
		{inID, "1090", "LBP", "0.00", "895000.00"},
	}
	if fmt.Sprint(got) != fmt.Sprint(want) {
		t.Fatalf("journal lines\n got %v\nwant %v", got, want)
	}
	for _, line := range got {
		if line.entry == heldID {
			t.Fatalf("the held dinar entry %d was posted: %v", heldID, line)
		}
	}

	// The drawer in dollars and the drawer in lira are two accounts.
	var drawers int
	if err := db.QueryRow(`SELECT COUNT(DISTINCT id) FROM finance_accounts WHERE business_id = ? AND code = ?`,
		business, fmt.Sprintf("1050-%d", loc)).Scan(&drawers); err != nil {
		t.Fatal(err)
	}
	if drawers != 2 {
		t.Fatalf("%d drawer accounts, want one per currency", drawers)
	}
}

// A customer's payment reaches Finance as an invoice payment, which Finance
// posts itself. Its Register entry is delivered and posts nothing: posting it
// too would count the cash twice, and book a card payment, which goes from
// outside to outside, as an expense.
func TestMoneyFromACustomerIsNotPostedByItsRegisterEntry(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	business := int64(991_500_000) + time.Now().UnixNano()%100_000
	a := seedRegisterTenant(t, db, business, "USD")
	t.Cleanup(func() { cleanupFinance(db, business) })

	service := application.NewService(ctx, infrastructure.NewRepository(db), lebanonAndKuwait())
	service.SetFinancePosting(postingFor(business))
	service.SetCustomerExistsReader(func(context.Context, int64, int64) (bool, error) { return true, nil })
	cashAPI := NewCashAPI(service)
	cashAPI.History = &memoryHistory{}

	customer := int64(7)
	for i, sent := range []struct{ kind, method string }{
		{"customer_payment", "cash"}, {"customer_payment", "card"}, {"customer_deposit", "cash"}, {"customer_deposit", "whish"},
	} {
		req := entryRequest(a, fmt.Sprintf("e2e-customer-%d-%d", i, time.Now().UnixNano()), sent.kind, 25)
		req.CustomerId, req.PaymentMethod = &customer, &sent.method
		if _, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req); err != nil {
			t.Fatalf("%s by %s: %v", sent.kind, sent.method, err)
		}
	}
	var published int
	if err := db.QueryRow(`SELECT COUNT(*) FROM pos_outbox WHERE business_id = ?`, business).Scan(&published); err != nil {
		t.Fatal(err)
	}
	if published != 4 {
		t.Fatalf("%d facts published, want all four for Finance to act on later", published)
	}

	accountsModule := accounts.NewModule(ctx, db)
	journalModule := journal.NewModule(ctx, db)
	journalModule.SetLedgerAccountProvider(accountsModule.LedgerAccountProvider())
	journalModule.SetRegisterAccountProvider(accountsModule.RegisterAccountProvider())
	dispatcher := eventbus.NewDispatcher(db, journalModule).WithSources(pos.Facts(db))
	for range 50 {
		if pending(t, db, business) == 0 {
			break
		}
		if _, err := dispatcher.DispatchBatch(ctx); err != nil {
			t.Logf("dispatch batch: %v", err)
		}
	}
	if n := pending(t, db, business); n != 0 {
		t.Fatalf("%d facts were not dispatched", n)
	}
	if lines := journalLines(t, db, business); len(lines) != 0 {
		t.Fatalf("money from a customer posted %v", lines)
	}
}

// pending counts this business's Register facts not yet through both hops.
func pending(t *testing.T, db *sql.DB, business int64) int {
	t.Helper()
	var outbox, events int
	if err := db.QueryRow(`SELECT COUNT(*) FROM pos_outbox WHERE business_id = ? AND relayed_at IS NULL`, business).Scan(&outbox); err != nil {
		t.Fatal(err)
	}
	if err := db.QueryRow(`SELECT COUNT(*) FROM platform_events WHERE business_id = ? AND dispatched_at IS NULL`, business).Scan(&events); err != nil {
		t.Fatal(err)
	}
	return outbox + events
}

func journalLines(t *testing.T, db *sql.DB, business int64) []journalLine {
	t.Helper()
	rows, err := db.Query(`
		SELECT e.source_id, a.code, a.currency, l.debit, l.credit
		FROM finance_journal_entries e
		JOIN finance_journal_lines l ON l.entry_id = e.id
		JOIN finance_accounts a ON a.id = l.account_id AND a.business_id = e.business_id
		WHERE e.business_id = ? AND e.source_type = 'pos_register_entry' AND e.status = 'posted'
		ORDER BY e.source_id, l.debit DESC`, business)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = rows.Close() }()
	var out []journalLine
	for rows.Next() {
		var line journalLine
		if err := rows.Scan(&line.entry, &line.code, &line.currency, &line.debit, &line.credit); err != nil {
			t.Fatal(err)
		}
		out = append(out, line)
	}
	if err := rows.Err(); err != nil {
		t.Fatal(err)
	}
	return out
}

func cleanupFinance(db *sql.DB, business int64) {
	_, _ = db.Exec(`DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id = l.entry_id WHERE e.business_id = ?`, business)
	_, _ = db.Exec(`DELETE FROM finance_journal_entries WHERE business_id = ?`, business)
	_, _ = db.Exec(`DELETE FROM finance_accounts WHERE business_id = ?`, business)
	_, _ = db.Exec(`DELETE FROM platform_events WHERE business_id = ?`, business)
	_, _ = db.Exec(`DELETE FROM pos_outbox WHERE business_id = ?`, business)
}
