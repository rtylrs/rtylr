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
