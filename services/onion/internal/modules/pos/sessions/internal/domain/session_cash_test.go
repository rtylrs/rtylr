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

// A sale's cash in another currency joins that currency's figures when the
// drawer already holds some, and is added in order when it does not.
func TestAddOtherMergesAndKeepsCurrenciesSorted(t *testing.T) {
	cash := SessionCash{Currency: "USD", OtherCurrencies: []CurrencyCash{
		{Currency: "EUR", In: 5_000},
		{Currency: "LBP", In: 900_000_000, Out: 5_000_000},
	}}
	cash.AddOther("LBP", 1_000_000_000, 0)
	cash.AddOther("KWD", 3_075, 75)
	cash.AddOther("AED", 10_000, 0)

	want := []CurrencyCash{
		{Currency: "AED", In: 10_000},
		{Currency: "EUR", In: 5_000},
		{Currency: "KWD", In: 3_075, Out: 75},
		{Currency: "LBP", In: 1_900_000_000, Out: 5_000_000},
	}
	if len(cash.OtherCurrencies) != len(want) {
		t.Fatalf("currencies %+v", cash.OtherCurrencies)
	}
	for i, w := range want {
		if cash.OtherCurrencies[i] != w {
			t.Fatalf("currency %d = %+v, want %+v", i, cash.OtherCurrencies[i], w)
		}
	}
}
