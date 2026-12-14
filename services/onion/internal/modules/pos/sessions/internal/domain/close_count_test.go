package domain

import (
	"errors"
	"testing"

	"github.com/voxire/onion/internal/platform/currency"
)

func amount(t *testing.T, value string) currency.Amount {
	t.Helper()
	parsed, err := currency.ParseAmount(value)
	if err != nil {
		t.Fatalf("ParseAmount(%q): %v", value, err)
	}
	return parsed
}

// A drawer holding dollars, lira and dinars closes with one count per
// currency, each with its own expected, counted and difference, in its own
// decimals.
func TestBuildCloseCountsThreeCurrencies(t *testing.T) {
	cash := SessionCash{
		Currency:     "USD",
		OpeningFloat: 10000, // 100.00
		CashSales:    2550,  // 25.50
		SwapsIn:      1000,  // 10.00 bought from a customer for lira
		OtherCurrencies: []CurrencyCash{
			{Currency: "KWD", In: amount(t, "12.345"), Out: amount(t, "2.005")},
			{Currency: "LBP", In: amount(t, "900000"), Out: amount(t, "895000")},
		},
	}
	counts, err := BuildCloseCounts(cash, amount(t, "135.00"), []CurrencyCount{
		{Currency: "lbp", Counted: amount(t, "5000")},
		{Currency: "KWD", Counted: amount(t, "10.300")},
	})
	if err != nil {
		t.Fatalf("BuildCloseCounts: %v", err)
	}
	want := []struct{ code, expected, counted, difference string }{
		{"USD", "135.50", "135.00", "-0.50"},
		{"KWD", "10.340", "10.300", "-0.040"},
		{"LBP", "5000.00", "5000.00", "0.00"},
	}
	if len(counts) != len(want) {
		t.Fatalf("got %d counts, want %d: %+v", len(counts), len(want), counts)
	}
	for i, w := range want {
		c := counts[i]
		if c.Currency != w.code || c.Expected.Format(c.MinorUnits) != w.expected ||
			c.Counted == nil || c.Counted.Format(c.MinorUnits) != w.counted ||
			c.Difference == nil || c.Difference.Format(c.MinorUnits) != w.difference {
			t.Fatalf("count %d = %s expected %s counted %v difference %v, want %+v",
				i, c.Currency, c.Expected.Format(c.MinorUnits), c.Counted, c.Difference, w)
		}
	}
}

// A currency the drawer holds but the cashier did not count is recorded with
// no counted figure and no difference, never as counted zero.
func TestBuildCloseCountsLeavesAnUncountedCurrencyEmpty(t *testing.T) {
	cash := SessionCash{Currency: "USD", OtherCurrencies: []CurrencyCash{{Currency: "LBP", In: amount(t, "89500")}}}
	counts, err := BuildCloseCounts(cash, 0, nil)
	if err != nil {
		t.Fatalf("BuildCloseCounts: %v", err)
	}
	if len(counts) != 2 || counts[1].Counted != nil || counts[1].Difference != nil {
		t.Fatalf("counts = %+v, want LBP uncounted", counts)
	}
}

func TestBuildCloseCountsRefusals(t *testing.T) {
	cash := SessionCash{Currency: "USD", OtherCurrencies: []CurrencyCash{
		{Currency: "LBP", In: 1000}, {Currency: "KWD", In: 1000},
	}}
	cases := map[string][]CurrencyCount{
		"own currency":           {{Currency: "USD", Counted: 1000}},
		"not in the drawer":      {{Currency: "EUR", Counted: 1000}},
		"counted twice":          {{Currency: "LBP", Counted: 1000}, {Currency: "lbp", Counted: 1000}},
		"negative":               {{Currency: "LBP", Counted: -10}},
		"third decimal for lira": {{Currency: "LBP", Counted: amount(t, "1.005")}},
	}
	for name, counts := range cases {
		t.Run(name, func(t *testing.T) {
			if _, err := BuildCloseCounts(cash, 0, counts); !errors.Is(err, ErrInvalidClose) {
				t.Fatalf("err = %v, want ErrInvalidClose", err)
			}
		})
	}
	if _, err := BuildCloseCounts(cash, 0, []CurrencyCount{{Currency: "KWD", Counted: amount(t, "1.005")}}); err != nil {
		t.Fatalf("a third decimal for dinars is refused: %v", err)
	}
}

// Swaps move the session's own expected cash: in adds, out takes away.
func TestExpectedIncludesSwaps(t *testing.T) {
	cash := SessionCash{OpeningFloat: 10000, SwapsIn: 2000, SwapsOut: 500}
	if got := cash.Expected(); got != 11500 {
		t.Fatalf("Expected() = %d, want 11500", got)
	}
}

// A dinar session counts its own currency to the fils: three decimals are
// kept exactly, and a dollar session refuses a third decimal.
func TestBuildCloseCountsKeepsTheSessionCurrencysDecimals(t *testing.T) {
	kwd := SessionCash{Currency: "KWD", OpeningFloat: 1000} // 10.00
	counts, err := BuildCloseCounts(kwd, amount(t, "10.005"), nil)
	if err != nil {
		t.Fatalf("BuildCloseCounts for a dinar session: %v", err)
	}
	own := counts[0]
	if own.Counted == nil || own.Counted.Format(own.MinorUnits) != "10.005" ||
		own.Difference == nil || own.Difference.Format(own.MinorUnits) != "0.005" {
		t.Fatalf("dinar count = %v difference %v, want 10.005 and 0.005", own.Counted, own.Difference)
	}

	usd := SessionCash{Currency: "USD", OpeningFloat: 1000}
	if _, err := BuildCloseCounts(usd, amount(t, "10.005"), nil); !errors.Is(err, ErrInvalidClose) {
		t.Fatalf("a third decimal of dollars: err = %v, want ErrInvalidClose", err)
	}
}
