package domain

import (
	"errors"
	"testing"
)

func TestDrawerCash(t *testing.T) {
	amount := func(v float64) *float64 { return &v }
	cases := []struct {
		name    string
		total   float64
		method  PaymentMethod
		cash    *float64
		want    float64
		wantErr error
	}{
		{name: "cash sale keeps its total", total: 30, method: PaymentMethodCash, want: 30},
		{name: "card sale keeps no cash", total: 20, method: PaymentMethodCard, want: 0},
		{name: "online sale keeps no cash", total: 20, method: PaymentMethodOnline, want: 0},
		{name: "card-led split keeps its cash share", total: 100, method: PaymentMethodCard, cash: amount(40), want: 40},
		{name: "cash-led split keeps only its cash share", total: 100, method: PaymentMethodCash, cash: amount(70), want: 70},
		{name: "split with no cash keeps none", total: 100, method: PaymentMethodCard, cash: amount(0), want: 0},
		{name: "tender rounding within half a cent is accepted", total: 33.33, method: PaymentMethodCash, cash: amount(33.334), want: 33.334},
		{name: "more cash than the total is refused", total: 25, method: PaymentMethodCash, cash: amount(30), wantErr: ErrCashExceedsTotal},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			got, err := DrawerCash(tc.total, tc.method, tc.cash)
			if tc.wantErr != nil {
				if !errors.Is(err, tc.wantErr) {
					t.Fatalf("err = %v, want %v", err, tc.wantErr)
				}
				return
			}
			if err != nil {
				t.Fatalf("unexpected error: %v", err)
			}
			if got != tc.want {
				t.Errorf("DrawerCash = %g, want %g", got, tc.want)
			}
		})
	}

	if _, err := DrawerCash(10, PaymentMethodCash, amount(-1)); err == nil {
		t.Error("a negative cash part was accepted")
	}
}
