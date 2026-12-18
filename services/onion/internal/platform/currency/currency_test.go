package currency

import "testing"

func TestLookupKnowsEachCurrencysDecimals(t *testing.T) {
	cases := map[string]int{
		"USD": 2, "LBP": 2, "EUR": 2, "AED": 2, "SAR": 2,
		"KWD": 3, "BHD": 3, "OMR": 3, "JOD": 3,
		"JPY": 0, "KRW": 0,
	}
	for code, want := range cases {
		got, ok := Lookup(code)
		if !ok {
			t.Fatalf("%s: not found", code)
		}
		if got.Code != code || got.MinorUnits != want {
			t.Fatalf("%s: got %+v, want %d decimals", code, got, want)
		}
	}
}

func TestLookupNormalizesTheCode(t *testing.T) {
	got, ok := Lookup("  kwd ")
	if !ok || got.Code != "KWD" || got.MinorUnits != 3 {
		t.Fatalf("got %+v %v", got, ok)
	}
}

func TestLookupRefusesWhatIsNotCash(t *testing.T) {
	for _, code := range []string{"", "US", "USDD", "XAU", "XTS", "XXX", "BGN", "ANG", "HRK", "123"} {
		if c, ok := Lookup(code); ok {
			t.Fatalf("%q: want unknown, got %+v", code, c)
		}
	}
}

func TestAllIsSortedAndComplete(t *testing.T) {
	all := All()
	if len(all) != len(codes) {
		t.Fatalf("got %d currencies, want %d", len(all), len(codes))
	}
	for i := 1; i < len(all); i++ {
		if all[i-1].Code >= all[i].Code {
			t.Fatalf("not sorted at %d: %s then %s", i, all[i-1].Code, all[i].Code)
		}
	}
	seen := map[string]bool{}
	for _, code := range codes {
		if seen[code] {
			t.Fatalf("duplicate code %s", code)
		}
		seen[code] = true
	}
	for _, code := range append(append([]string{}, noDecimals...), threeDecimals...) {
		if !seen[code] {
			t.Fatalf("exception %s is not in the code list", code)
		}
	}
}
