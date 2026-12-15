package currency

import (
	"errors"
	"testing"
)

var (
	usdCode = Currency{Code: "USD", MinorUnits: 2}
	lbpCode = Currency{Code: "LBP", MinorUnits: 2}
	kwdCode = Currency{Code: "KWD", MinorUnits: 3}
)

func rateQuote(c Currency, rate string) Quote {
	return Quote{Base: usdCode, Currency: c, Accepted: true, Rate: rate, RateGapReviewPercent: "5"}
}

func TestDecideRateUsesTheServerRateWhenTheTillSendsNone(t *testing.T) {
	d, err := DecideRate(100_000_000, rateQuote(lbpCode, "89500"), "")
	if err != nil {
		t.Fatal(err)
	}
	if d.Rate != "89500" || d.ServerRate != "" || d.Flag != "" || d.BaseAmount == nil || *d.BaseAmount != 1_120 {
		t.Fatalf("decision %+v", d)
	}
}

func TestDecideRateKeepsTheTillRateAndFlagsAGapAboveTheThreshold(t *testing.T) {
	d, err := DecideRate(800_000_000, rateQuote(lbpCode, "89500"), "80000")
	if err != nil {
		t.Fatal(err)
	}
	if d.Rate != "80000" || d.ServerRate != "89500" || d.Flag != RateFlagGap || *d.BaseAmount != 10_000 {
		t.Fatalf("decision %+v", d)
	}
}

func TestDecideRateDoesNotFlagAGapExactlyAtTheThreshold(t *testing.T) {
	// 0.3 against 0.31578947... is not round; use 105 against 100: exactly 5%.
	q := rateQuote(kwdCode, "100")
	d, err := DecideRate(105_000, q, "105")
	if err != nil {
		t.Fatal(err)
	}
	if d.Flag != "" || d.ServerRate != "100" {
		t.Fatalf("exactly 5%% is not more than 5%%: %+v", d)
	}
	d, _ = DecideRate(105_001, q, "105.001")
	if d.Flag != RateFlagGap {
		t.Fatalf("just over 5%% is flagged: %+v", d)
	}
	// A gap below the reference counts the same as one above.
	d, _ = DecideRate(94_000, q, "94")
	if d.Flag != RateFlagGap {
		t.Fatalf("6%% below is flagged: %+v", d)
	}
}

func TestDecideRateFlagsATillRateWithNothingToCompare(t *testing.T) {
	d, err := DecideRate(2_900, rateQuote(kwdCode, ""), "0.29")
	if err != nil {
		t.Fatal(err)
	}
	if d.Rate != "0.29" || d.Flag != RateFlagNoServerRate || d.BaseAmount == nil || *d.BaseAmount != 10_000 {
		t.Fatalf("decision %+v", d)
	}
	d, _ = DecideRate(2_900, rateQuote(kwdCode, ""), "")
	if d.Rate != "" || d.BaseAmount != nil || d.Flag != RateFlagNoServerRate {
		t.Fatalf("no rate anywhere: %+v", d)
	}
}

func TestDecideRateRecordsTheBaseAtRateOneWhateverTheTillSays(t *testing.T) {
	d, err := DecideRate(12_340, rateQuote(usdCode, "1"), "1.5")
	if err != nil {
		t.Fatal(err)
	}
	if d.Rate != "1" || d.Flag != "" || d.ServerRate != "" || *d.BaseAmount != 12_340 {
		t.Fatalf("decision %+v", d)
	}
}

func TestDecideRateRoundsTheBaseToAThreeDecimalBase(t *testing.T) {
	q := Quote{Base: kwdCode, Currency: usdCode, Accepted: true, Rate: "3.25", RateGapReviewPercent: "5"}
	d, err := DecideRate(10_000, q, "")
	if err != nil {
		t.Fatal(err)
	}
	if *d.BaseAmount != 3_077 {
		t.Fatalf("10 USD at 3.25 = %d thousandths KWD, want 3077", *d.BaseAmount)
	}
}

func TestDecideRateFallsBackToTheDefaultThreshold(t *testing.T) {
	q := rateQuote(lbpCode, "89500")
	q.RateGapReviewPercent = "not a number"
	// 6% gap, over the 5% default.
	d, _ := DecideRate(1_000, q, "94870")
	if d.Flag != RateFlagGap {
		t.Fatalf("decision %+v", d)
	}
}

func TestParseTillRate(t *testing.T) {
	good := map[string]string{"89500.00": "89500", "0.3070": "0.307", " 1 ": "1", "007.5": "7.5", "": ""}
	for in, want := range good {
		got, err := ParseTillRate(in)
		if err != nil || got != want {
			t.Errorf("ParseTillRate(%q) = %q, %v; want %q", in, got, err, want)
		}
	}
	for _, bad := range []string{"0", "0.000", "-1", "1e5", "1.", ".5", "1.12345678901", "123456789012345", "abc"} {
		if _, err := ParseTillRate(bad); !errors.Is(err, ErrInvalidRate) {
			t.Errorf("ParseTillRate(%q) err = %v", bad, err)
		}
	}
}
