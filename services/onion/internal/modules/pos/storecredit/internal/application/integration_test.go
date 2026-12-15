package application_test

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"sync"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/testutil"
)

const (
	businessA  int64 = 87331
	businessB  int64 = 87332
	customerA  int64 = 662331
	customerA2 int64 = 662332
	customerB  int64 = 662333
)

func setup(t *testing.T) (*application.Service, *sql.DB) {
	t.Helper()
	db := testutil.OpenDB(t)
	clean := func() {
		for _, table := range []string{"pos_store_credit_transactions", "pos_store_credit"} {
			if _, err := db.Exec("DELETE FROM "+table+" WHERE business_id IN (?, ?)", businessA, businessB); err != nil {
				t.Fatalf("clean %s: %v", table, err)
			}
		}
	}
	clean()
	t.Cleanup(clean)
	svc := application.NewService(infrastructure.NewRepository(db))
	known := map[[2]int64]bool{{businessA, customerA}: true, {businessA, customerA2}: true, {businessB, customerB}: true}
	svc.SetCustomerExistsReader(func(_ context.Context, businessID, customerID int64) (bool, error) {
		return known[[2]int64{businessID, customerID}], nil
	})
	return svc, db
}

func amount(t *testing.T, v string) currency.Amount {
	t.Helper()
	a, err := currency.ParseAmount(v)
	if err != nil {
		t.Fatal(err)
	}
	return a
}

func balance(t *testing.T, svc *application.Service, businessID, customerID int64, code string) currency.Amount {
	t.Helper()
	balances, err := svc.Balances(context.Background(), businessID, customerID)
	if err != nil {
		t.Fatal(err)
	}
	for _, b := range balances {
		if b.Currency == code {
			return b.Amount
		}
	}
	return 0
}

func deposit(customerID int64, code, value, ref string) application.DepositInput {
	return application.DepositInput{CustomerID: customerID, Currency: code, Amount: value, ClientRef: ref, CreatedBy: 7}
}

func TestStoreCredit_DepositIsOnceAndPerCurrency(t *testing.T) {
	svc, _ := setup(t)
	ctx := context.Background()

	first, replayed, err := svc.Deposit(ctx, businessA, deposit(customerA, "usd", "20.50", "till-1"))
	if err != nil || replayed {
		t.Fatalf("deposit = %v, replayed %v", err, replayed)
	}
	if first.Type != domain.TypeDeposit || first.Currency != "USD" || first.Amount != amount(t, "20.50") || first.BalanceAfter != amount(t, "20.50") {
		t.Fatalf("first deposit = %+v", first)
	}
	again, replayed, err := svc.Deposit(ctx, businessA, deposit(customerA, "USD", "20.50", "till-1"))
	if err != nil || !replayed || again.ID != first.ID {
		t.Fatalf("retry = %+v, replayed %v, %v; want the first deposit back", again, replayed, err)
	}
	if _, _, err := svc.Deposit(ctx, businessA, deposit(customerA, "USD", "99", "till-1")); !errors.Is(err, domain.ErrClientRefReused) {
		t.Fatalf("other deposit on a used reference = %v, want ErrClientRefReused", err)
	}
	if _, _, err := svc.Deposit(ctx, businessA, deposit(customerA, "LBP", "900000", "till-2")); err != nil {
		t.Fatal(err)
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != amount(t, "20.50") {
		t.Fatalf("USD balance = %s, want 20.500", got)
	}
	if got := balance(t, svc, businessA, customerA, "LBP"); got != amount(t, "900000") {
		t.Fatalf("LBP balance = %s, want 900000.000", got)
	}
	if got := balance(t, svc, businessA, customerA2, "USD"); got != 0 {
		t.Fatalf("a neighbour's balance moved to %s", got)
	}
}

func TestStoreCredit_RedeemNeverGoesBelowZero(t *testing.T) {
	svc, _ := setup(t)
	ctx := context.Background()
	if _, _, err := svc.Deposit(ctx, businessA, deposit(customerA, "USD", "10", "dep")); err != nil {
		t.Fatal(err)
	}
	spent, _, err := svc.Redeem(ctx, businessA, application.RedeemInput{CustomerID: customerA, Currency: "USD", Amount: "7.25", OrderID: 501, ClientRef: "r1"})
	if err != nil || spent.Amount != -amount(t, "7.25") || spent.BalanceAfter != amount(t, "2.75") {
		t.Fatalf("redeem = %+v, %v", spent, err)
	}
	if _, _, err := svc.Redeem(ctx, businessA, application.RedeemInput{CustomerID: customerA, Currency: "USD", Amount: "3", OrderID: 502, ClientRef: "r2"}); !errors.Is(err, domain.ErrInsufficientCredit) {
		t.Fatalf("redeem past the balance = %v, want ErrInsufficientCredit", err)
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != amount(t, "2.75") {
		t.Fatalf("balance after a refused redeem = %s, want 2.750", got)
	}
}

func TestStoreCredit_ReverseOnceAndOnlyWhatIsLeft(t *testing.T) {
	svc, _ := setup(t)
	ctx := context.Background()
	dep, _, err := svc.Deposit(ctx, businessA, deposit(customerA, "USD", "15", "dep"))
	if err != nil {
		t.Fatal(err)
	}
	rev, _, err := svc.Reverse(ctx, businessA, application.ReverseInput{TransactionID: dep.ID, ClientRef: "rev", CreatedBy: 7})
	if err != nil || rev.Type != domain.TypeReversal || rev.ReversesID != dep.ID || rev.Amount != -dep.Amount || rev.BalanceAfter != 0 {
		t.Fatalf("reverse = %+v, %v", rev, err)
	}
	if again, replayed, err := svc.Reverse(ctx, businessA, application.ReverseInput{TransactionID: dep.ID, ClientRef: "rev"}); err != nil || !replayed || again.ID != rev.ID {
		t.Fatalf("retried reversal = %+v, %v, %v; want the first reversal back", again, replayed, err)
	}
	if _, _, err := svc.Reverse(ctx, businessA, application.ReverseInput{TransactionID: dep.ID, ClientRef: "rev-2"}); !errors.Is(err, domain.ErrAlreadyReversed) {
		t.Fatalf("second reversal = %v, want ErrAlreadyReversed", err)
	}
	if _, _, err := svc.Reverse(ctx, businessA, application.ReverseInput{TransactionID: rev.ID, ClientRef: "rev-rev"}); !errors.Is(err, domain.ErrNotReversible) {
		t.Fatalf("reversing a reversal = %v, want ErrNotReversible", err)
	}

	spent, _, err := svc.Deposit(ctx, businessA, deposit(customerA, "USD", "8", "dep-2"))
	if err != nil {
		t.Fatal(err)
	}
	if _, _, err := svc.Redeem(ctx, businessA, application.RedeemInput{CustomerID: customerA, Currency: "USD", Amount: "5", OrderID: 9, ClientRef: "r"}); err != nil {
		t.Fatal(err)
	}
	if _, _, err := svc.Reverse(ctx, businessA, application.ReverseInput{TransactionID: spent.ID, ClientRef: "rev-3"}); !errors.Is(err, domain.ErrInsufficientCredit) {
		t.Fatalf("reversing a deposit already spent = %v, want ErrInsufficientCredit", err)
	}
	rows, more, err := svc.Transactions(ctx, businessA, customerA, 1, 50)
	if err != nil || more || len(rows) != 4 {
		t.Fatalf("history = %d rows, more %v, %v; want 4 and nothing deleted", len(rows), more, err)
	}
}

func TestStoreCredit_ConcurrentDepositsAllLand(t *testing.T) {
	svc, _ := setup(t)
	ctx := context.Background()
	var wg sync.WaitGroup
	errs := make(chan error, 20)
	for i := range 20 {
		wg.Add(1)
		go func() {
			defer wg.Done()
			ref := fmt.Sprintf("c-%d", i%10)
			if _, _, err := svc.Deposit(ctx, businessA, deposit(customerA, "USD", "1.5", ref)); err != nil {
				errs <- err
			}
		}()
	}
	wg.Wait()
	close(errs)
	for err := range errs {
		t.Fatal(err)
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != amount(t, "15") {
		t.Fatalf("balance after 10 deposits each sent twice = %s, want 15.000", got)
	}
}

func TestStoreCredit_StaysInsideTheBusiness(t *testing.T) {
	svc, _ := setup(t)
	ctx := context.Background()
	depA, _, err := svc.Deposit(ctx, businessA, deposit(customerA, "USD", "30", "shared-ref"))
	if err != nil {
		t.Fatal(err)
	}
	depB, replayed, err := svc.Deposit(ctx, businessB, deposit(customerB, "USD", "4", "shared-ref"))
	if err != nil || replayed || depB.ID == depA.ID {
		t.Fatalf("B's deposit on A's reference = %+v, replayed %v, %v; want its own row", depB, replayed, err)
	}
	if _, _, err := svc.Deposit(ctx, businessB, deposit(customerA, "USD", "1", "b-into-a")); !errors.Is(err, domain.ErrCustomerNotFound) {
		t.Fatalf("B depositing for A's customer = %v, want ErrCustomerNotFound", err)
	}
	if _, _, err := svc.Reverse(ctx, businessB, application.ReverseInput{TransactionID: depA.ID, ClientRef: "b-rev"}); !errors.Is(err, domain.ErrNotFound) {
		t.Fatalf("B reversing A's deposit = %v, want ErrNotFound", err)
	}
	if _, _, err := svc.Redeem(ctx, businessB, application.RedeemInput{CustomerID: customerA, Currency: "USD", Amount: "1", OrderID: 3, ClientRef: "b-spend"}); !errors.Is(err, domain.ErrInsufficientCredit) {
		t.Fatalf("B spending A's customer's credit = %v, want ErrInsufficientCredit", err)
	}
	if got := balance(t, svc, businessB, customerA, "USD"); got != 0 {
		t.Fatalf("B sees A's customer holding %s", got)
	}
	if rows, _, err := svc.Transactions(ctx, businessB, customerA, 1, 50); err != nil || len(rows) != 0 {
		t.Fatalf("B reads %d of A's rows, %v", len(rows), err)
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != amount(t, "30") {
		t.Fatalf("A's balance = %s, want 30.000", got)
	}
}

func TestStoreCredit_RefusesBadInput(t *testing.T) {
	svc, _ := setup(t)
	ctx := context.Background()
	for name, in := range map[string]application.DepositInput{
		"zero":           deposit(customerA, "USD", "0", "x"),
		"negative":       deposit(customerA, "USD", "-1", "x"),
		"too precise":    deposit(customerA, "USD", "1.001", "x"),
		"yen with cents": deposit(customerA, "JPY", "1.5", "x"),
		"not a currency": deposit(customerA, "ZZZ", "1", "x"),
		"no reference":   deposit(customerA, "USD", "1", " "),
		"no customer":    deposit(0, "USD", "1", "x"),
	} {
		if _, _, err := svc.Deposit(ctx, businessA, in); !errors.Is(err, domain.ErrInvalid) {
			t.Errorf("%s: %v, want ErrInvalid", name, err)
		}
	}
	if _, _, err := svc.Deposit(ctx, businessA, deposit(customerA, "KWD", "1.125", "kwd")); err != nil {
		t.Fatalf("three decimal dinar deposit = %v", err)
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != 0 {
		t.Fatalf("refused deposits moved the USD balance to %s", got)
	}
}
