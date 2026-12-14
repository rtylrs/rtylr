package infrastructure_test

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/currency"
)

// swap records the two legs of a currency swap in a drawer the way the cash
// service writes them: out goes from the drawer to the exchange, in comes from
// the exchange into the drawer.
func (f cashFixture) swap(businessID, sessionID int64, key, outCurrency, outAmount, inCurrency, inAmount string) {
	f.exec(`INSERT INTO pos_cash_movements (business_id, branch_id, session_id, employee_id, swap_key, type, amount,
		currency, from_place, from_place_id, to_place, to_place_id)
		VALUES (?, 1, ?, 1, ?, 'swap_out', ?, ?, 'drawer', ?, 'exchange', NULL)`,
		businessID, sessionID, key, outAmount, outCurrency, sessionID)
	f.exec(`INSERT INTO pos_cash_movements (business_id, branch_id, session_id, employee_id, swap_key, type, amount,
		currency, from_place, from_place_id, to_place, to_place_id)
		VALUES (?, 1, ?, 1, ?, 'swap_in', ?, ?, 'exchange', NULL, 'drawer', ?)`,
		businessID, sessionID, key, inAmount, inCurrency, sessionID)
}

// Swaps keep every per-currency count right: the dollars that left are off
// the session's own expected cash, kept apart from paid outs, and the lira and
// dinars that came in are expected in the drawer. A swap of another business
// on the same session id never reaches it.
func TestSessionCash_SwapsMoveEachCurrencysExpectedCash(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db, usdBase)

	s := f.sessionAt("USD", "100.00")
	f.swap(cashBusinessID, s, "swap-usd-lbp-1", "USD", "10.000", "LBP", "895000.000")
	f.swap(cashBusinessID, s, "swap-usd-kwd-1", "USD", "10.000", "KWD", "3.075")
	f.swap(cashBusinessID, s, "swap-lbp-usd-1", "LBP", "89500.000", "USD", "1.000")
	f.swap(cashBusinessID+1, s, "swap-other-biz", "USD", "50.000", "LBP", "4475000.000")
	t.Cleanup(func() { _, _ = f.db.Exec(`DELETE FROM pos_cash_movements WHERE business_id = ?`, cashBusinessID+1) })

	cash := expectedOf(t, repo, s)
	if cash.SwapsOut.String() != "20.00" || cash.SwapsIn.String() != "1.00" || cash.PaidOuts != 0 || cash.PaidIns != 0 {
		t.Fatalf("swaps out %s in %s, paid outs %s ins %s", cash.SwapsOut, cash.SwapsIn, cash.PaidOuts, cash.PaidIns)
	}
	if got := cash.Expected().String(); got != "81.00" {
		t.Fatalf("expected USD = %s, want 81.00", got)
	}
	want := map[string]string{"KWD": "3.075", "LBP": "805500.000"}
	if len(cash.OtherCurrencies) != len(want) {
		t.Fatalf("other currencies %+v", cash.OtherCurrencies)
	}
	for _, other := range cash.OtherCurrencies {
		if got := other.Expected().String(); got != want[other.Currency] {
			t.Fatalf("expected %s = %s, want %s", other.Currency, got, want[other.Currency])
		}
	}
}

// A close stores each currency's expected, counted and difference, and reads
// them back the same way; another business reads none of them.
func TestClose_StoresThreeCurrenciesAndKeepsThemInTheBusiness(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db, usdBase)
	ctx := context.Background()

	s := f.sessionAt("USD", "100.00")
	f.swap(cashBusinessID, s, "swap-close-lbp", "USD", "10.000", "LBP", "895000.000")
	f.swap(cashBusinessID, s, "swap-close-kwd", "USD", "10.000", "KWD", "3.075")
	cash := expectedOf(t, repo, s)

	counts, err := domain.BuildCloseCounts(cash, currency.Amount(79500), []domain.CurrencyCount{
		{Currency: "LBP", Counted: mustAmount(t, "890000")},
		{Currency: "KWD", Counted: mustAmount(t, "3.075")},
	})
	if err != nil {
		t.Fatal(err)
	}
	if err := repo.Close(ctx, domain.CloseSessionInput{
		ID: s, OwnerID: cashBusinessID, BusinessID: cashBusinessID, StaffID: 1,
		ClosingFloat: 79.5, ExpectedCash: cash.Expected(), CloseCounts: counts,
	}); err != nil {
		t.Fatalf("Close: %v", err)
	}

	stored, err := repo.CloseCounts(ctx, cashBusinessID, s, 1)
	if err != nil {
		t.Fatal(err)
	}
	want := []struct{ code, expected, counted, difference string }{
		{"USD", "80.00", "79.50", "-0.50"},
		{"KWD", "3.075", "3.075", "0.000"},
		{"LBP", "895000.00", "890000.00", "-5000.00"},
	}
	if len(stored) != len(want) {
		t.Fatalf("stored %+v", stored)
	}
	for i, w := range want {
		c := stored[i]
		if c.Currency != w.code || c.Expected.Format(c.MinorUnits) != w.expected || c.Counted == nil ||
			c.Counted.Format(c.MinorUnits) != w.counted || c.Difference == nil || c.Difference.Format(c.MinorUnits) != w.difference {
			t.Fatalf("stored %d = %+v, want %+v", i, c, w)
		}
	}

	if other, err := repo.CloseCounts(ctx, cashBusinessID+1, s, 0); err != nil || len(other) != 0 {
		t.Fatalf("another business read %+v (%v)", other, err)
	}
	if other, err := repo.CloseCounts(ctx, cashBusinessID, s, 2); err != nil || len(other) != 0 {
		t.Fatalf("another staff member read %+v (%v)", other, err)
	}
	// A second close of the same session changes nothing.
	if err := repo.Close(ctx, domain.CloseSessionInput{
		ID: s, OwnerID: cashBusinessID, BusinessID: cashBusinessID, StaffID: 1, ClosingFloat: 1, CloseCounts: counts,
	}); !errors.Is(err, domain.ErrSessionNotFound) {
		t.Fatalf("second close: %v, want ErrSessionNotFound", err)
	}
	var rows int
	if err := f.db.QueryRow(`SELECT COUNT(*) FROM pos_session_close_counts WHERE business_id = ? AND session_id = ?`, cashBusinessID, s).Scan(&rows); err != nil || rows != 3 {
		t.Fatalf("stored %d count rows (%v), want 3", rows, err)
	}
}

func mustAmount(t *testing.T, value string) currency.Amount {
	t.Helper()
	parsed, err := currency.ParseAmount(value)
	if err != nil {
		t.Fatal(err)
	}
	return parsed
}
