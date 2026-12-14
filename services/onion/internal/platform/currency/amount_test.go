package currency

import (
	"errors"
	"testing"
)

func TestParseAmountKeepsUpToThreeDecimalsExactly(t *testing.T) {
	cases := map[string]Amount{
		"89500000": 89_500_000_000,
		"12.5":     12_500,
		"1.250":    1_250,
		"0.001":    1,
		"+3":       3_000,
		"-2.25":    -2_250,
	}
	for in, want := range cases {
		got, err := ParseAmount(in)
		if err != nil || got != want {
			t.Errorf("ParseAmount(%q) = %d, %v; want %d", in, got, err, want)
		}
	}
	for _, bad := range []string{"", "-", ".", "1.", "1.0001", "1e3", "abc", "1.2.3", "99999999999999999"} {
		if _, err := ParseAmount(bad); !errors.Is(err, ErrInvalidAmount) {
			t.Errorf("ParseAmount(%q) err = %v, want ErrInvalidAmount", bad, err)
		}
	}
}

func TestAmountFromFloat64ReadsWhatATillSends(t *testing.T) {
	got, err := AmountFromFloat64(1.005)
	if err != nil || got != 1_005 {
		t.Fatalf("1.005 = %d, %v", got, err)
	}
	got, err = AmountFromFloat64(89_500_000)
	if err != nil || got != 89_500_000_000 {
		t.Fatalf("89500000 = %d, %v", got, err)
	}
	if _, err := AmountFromFloat64(0.0001); err == nil {
		t.Fatal("a fourth decimal must be refused, not rounded")
	}
}

func TestFitsFollowsTheCurrencyDecimals(t *testing.T) {
	kwd := Amount(1_005)  // 1.005
	usd := Amount(12_500) // 12.50
	lira := Amount(89_500_000_000)
	if !kwd.Fits(3) || kwd.Fits(2) {
		t.Fatal("1.005 fits KWD (3) and not USD (2)")
	}
	if !usd.Fits(2) || usd.Fits(0) {
		t.Fatal("12.50 fits 2 decimals and not 0")
	}
	if !lira.Fits(0) {
		t.Fatal("a whole lira amount fits 0 decimals")
	}
}

func TestFormatWritesTheCurrencyDecimals(t *testing.T) {
	if got := Amount(1_250).Format(3); got != "1.250" {
		t.Fatalf("KWD = %q", got)
	}
	if got := Amount(12_500).Format(2); got != "12.50" {
		t.Fatalf("USD = %q", got)
	}
	if got := Amount(89_500_000_000).Format(0); got != "89500000" {
		t.Fatalf("whole = %q", got)
	}
	if got := Amount(1_005).Format(2); got != "1.01" {
		t.Fatalf("rounding half away = %q", got)
	}
	if got := Amount(-1_005).Format(2); got != "-1.01" {
		t.Fatalf("negative rounding = %q", got)
	}
}

func TestToBaseDividesByTheRateAndRoundsToTheBaseDecimals(t *testing.T) {
	cases := []struct {
		name   string
		amount Amount
		rate   string
		units  int
		want   Amount
	}{
		// 1 USD buys 89500 LBP: 89,500,000 LBP is exactly 1,000 USD.
		{"LBP exact", 89_500_000_000, "89500", 2, 1_000_000},
		// 100,000 LBP / 89500 = 1.11731... USD, rounds to 1.12.
		{"LBP rounds", 100_000_000, "89500", 2, 1_120},
		// 44,750 LBP / 89500 = 0.5 exactly; no rounding.
		{"LBP half dollar", 44_750_000, "89500", 2, 500},
		// 1 USD buys 0.307 KWD: 1 KWD is 3.2573... USD, rounds to 3.26.
		{"KWD into USD", 1_000, "0.307", 2, 3_260},
		// A KWD base: 1 KWD buys 3.25 USD, so 10 USD is 3.0769... KWD -> 3.077.
		{"USD into KWD base", 10_000, "3.25", 3, 3_077},
		// Half away from zero: 0.005 USD at rate 1 into a 2 decimal base.
		{"half rounds up", 5, "1", 2, 10},
		{"base rate 1", 12_340, "1", 2, 12_340},
	}
	for _, c := range cases {
		got, err := ToBase(c.amount, c.rate, c.units)
		if err != nil || got != c.want {
			t.Errorf("%s: ToBase(%d, %s, %d) = %d, %v; want %d", c.name, c.amount, c.rate, c.units, got, err, c.want)
		}
	}
	for _, bad := range []string{"", "0", "-1", "1e3", "abc"} {
		if _, err := ToBase(1_000, bad, 2); !errors.Is(err, ErrInvalidRate) {
			t.Errorf("rate %q err = %v", bad, err)
		}
	}
}

func TestRateGapPercentIsRelativeToTheReference(t *testing.T) {
	gap, err := RateGapPercent("94975", "89500")
	if err != nil {
		t.Fatal(err)
	}
	// (94975 - 89500) / 89500 = 6.117...%
	if gap.FloatString(3) != "6.117" {
		t.Fatalf("gap = %s", gap.FloatString(3))
	}
	gap, _ = RateGapPercent("0.290", "0.307")
	if gap.FloatString(3) != "5.537" {
		t.Fatalf("KWD gap = %s", gap.FloatString(3))
	}
	if _, err := RateGapPercent("1", "0"); err == nil {
		t.Fatal("a zero reference must be refused")
	}
}

func TestAmountScansDecimalColumns(t *testing.T) {
	var a Amount
	if err := a.Scan([]byte("1.250")); err != nil || a != 1_250 {
		t.Fatalf("scan = %d, %v", a, err)
	}
	if err := a.Scan(nil); err != nil || a != 0 {
		t.Fatalf("nil = %d, %v", a, err)
	}
	if v, _ := Amount(12_500).Value(); v != "12.500" {
		t.Fatalf("value = %v", v)
	}
}
