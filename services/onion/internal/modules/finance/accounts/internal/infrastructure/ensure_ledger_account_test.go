package infrastructure_test

import (
	"context"
	"fmt"
	"sync"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/accounts/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// The API and the worker can both create a business's first Register account
// at once. They must end up with one account, and both use it.
func TestEnsureLedgerAccountCreatesOneAccountUnderConcurrentCallers(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	business := 996_000_000 + time.Now().UnixNano()%1_000_000
	t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM finance_accounts WHERE business_id = ?`, business) })

	const callers = 20
	ids := make([]int64, callers)
	errs := make([]error, callers)
	var wg sync.WaitGroup
	start := make(chan struct{})
	for i := range callers {
		wg.Add(1)
		go func() {
			defer wg.Done()
			<-start
			ids[i], _, errs[i] = repo.EnsureLedgerAccount(context.Background(), business, business, "1050-7", "Register drawer: Hamra", "asset", "USD")
		}()
	}
	close(start)
	wg.Wait()

	for i, err := range errs {
		if err != nil {
			t.Fatalf("caller %d: %v", i, err)
		}
		if ids[i] != ids[0] {
			t.Fatalf("callers got accounts %d and %d", ids[0], ids[i])
		}
	}
	var n int
	if err := db.QueryRow(`SELECT COUNT(*) FROM finance_accounts WHERE business_id = ? AND code = '1050-7'`, business).Scan(&n); err != nil {
		t.Fatal(err)
	}
	if n != 1 {
		t.Fatalf("created %d accounts, want 1", n)
	}

	// Another business's account under the same code is its own.
	other := business + 1
	t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM finance_accounts WHERE business_id = ?`, other) })
	otherID, created, err := repo.EnsureLedgerAccount(context.Background(), other, other, "1050-7", "Register drawer: Hamra", "asset", "USD")
	if err != nil || !created || otherID == ids[0] {
		t.Fatal(fmt.Sprintf("other business: id %d created %v err %v", otherID, created, err))
	}
}

// The account list reads the journal's three decimal places: 1.235 and 0.001
// dinars make 1.236, where rounding each line would show 1.24.
func TestAccountBalancesKeepTheJournalsThirdDecimalPlace(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	business := 996_100_000 + time.Now().UnixNano()%100_000
	t.Cleanup(func() {
		_, _ = db.Exec(`DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id = l.entry_id WHERE e.business_id = ?`, business)
		_, _ = db.Exec(`DELETE FROM finance_journal_entries WHERE business_id = ?`, business)
		_, _ = db.Exec(`DELETE FROM finance_accounts WHERE business_id = ?`, business)
	})
	safe, _, err := repo.EnsureLedgerAccount(ctx, business, business, "1060-1", "Safe", "asset", "KWD")
	if err != nil {
		t.Fatal(err)
	}
	for _, amount := range []string{"1.235", "0.001"} {
		res, err := db.Exec(`INSERT INTO finance_journal_entries (owner_id, business_id, date, description, status, posted_at)
			VALUES (?, ?, '2026-12-14', 'dinars', 'posted', CURRENT_TIMESTAMP)`, business, business)
		if err != nil {
			t.Fatal(err)
		}
		entry, _ := res.LastInsertId()
		if _, err := db.Exec(`INSERT INTO finance_journal_lines (entry_id, account_id, debit, credit) VALUES (?, ?, ?, '0')`, entry, safe, amount); err != nil {
			t.Fatal(err)
		}
	}
	accounts, err := repo.List(ctx, business, 50, 0)
	if err != nil || len(accounts) != 1 {
		t.Fatalf("accounts %+v (%v)", accounts, err)
	}
	if accounts[0].CurrentBalance != 1.236 {
		t.Fatalf("balance %v, want 1.236", accounts[0].CurrentBalance)
	}
}
