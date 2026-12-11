package domain

import "testing"

func TestSessionCashExpected(t *testing.T) {
	cash := SessionCash{
		OpeningFloat: 10000, // 100.00
		CashSales:    4550,  // 45.50
		CashRefunds:  1000,  // 10.00
		Drops:        2000,  // 20.00
		PaidIns:      500,   // 5.00
		PaidOuts:     250,   // 2.50
	}
	// 100.00 + 45.50 + 5.00 - 10.00 - 20.00 - 2.50
	if got, want := cash.Expected(), int64(11800); int64(got) != want {
		t.Fatalf("Expected() = %d cents, want %d", got, want)
	}
}

// Cent sums stay exact where float64 would not: 0.10 + 0.20 is 0.30 here.
func TestSessionCashExpectedIsExactInCents(t *testing.T) {
	cash := SessionCash{CashSales: 10, PaidIns: 20}
	if got := cash.Expected(); got.String() != "0.30" {
		t.Fatalf("Expected() = %s, want 0.30", got.String())
	}
}
