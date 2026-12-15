package domain

import (
	"errors"
	"testing"
)

func TestApplyRefusesABalanceBelowZero(t *testing.T) {
	if after, err := Apply(5000, -5000); err != nil || after != 0 {
		t.Fatalf("spending all of it = %d, %v; want 0", after, err)
	}
	if _, err := Apply(5000, -5001); !errors.Is(err, ErrInsufficientCredit) {
		t.Fatalf("spending a thousandth more = %v, want ErrInsufficientCredit", err)
	}
	if after, err := Apply(0, 1500); err != nil || after != 1500 {
		t.Fatalf("first deposit = %d, %v", after, err)
	}
}

func TestAmountForFollowsTheCurrencyDecimals(t *testing.T) {
	for _, tc := range []struct {
		code, value, wantCode string
		ok                    bool
	}{
		{" usd ", "12.5", "USD", true},
		{"USD", "12.505", "", false},
		{"KWD", "1.125", "KWD", true},
		{"JPY", "100", "JPY", true},
		{"JPY", "100.5", "", false},
		{"LBP", "0", "", false},
		{"LBP", "-5", "", false},
		{"XXX", "5", "", false},
		{"USD", "five", "", false},
	} {
		code, _, err := AmountFor(tc.code, tc.value)
		if tc.ok != (err == nil) || code != tc.wantCode {
			t.Errorf("AmountFor(%q, %q) = %q, %v; want ok %v", tc.code, tc.value, code, err, tc.ok)
		}
	}
}

func TestMatchesOnlyTheSameChange(t *testing.T) {
	stored := Transaction{CustomerID: 1, Type: TypeDeposit, Currency: "USD", Amount: 2000}
	same := Change{CustomerID: 1, Type: TypeDeposit, Currency: "USD", Amount: 2000, Note: "notes may differ"}
	if !stored.Matches(same) {
		t.Fatal("a retry of the same deposit did not match")
	}
	for name, c := range map[string]Change{
		"other customer": {CustomerID: 2, Type: TypeDeposit, Currency: "USD", Amount: 2000},
		"other amount":   {CustomerID: 1, Type: TypeDeposit, Currency: "USD", Amount: 2001},
		"other currency": {CustomerID: 1, Type: TypeDeposit, Currency: "LBP", Amount: 2000},
		"other type":     {CustomerID: 1, Type: TypeRedeem, Currency: "USD", Amount: 2000},
	} {
		if stored.Matches(c) {
			t.Errorf("%s matched", name)
		}
	}
}
