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
		{name: "an even split may be recorded as cash", total: 100, method: PaymentMethodCash, cash: amount(50), want: 50},
		{name: "an even split may be recorded as card", total: 100, method: PaymentMethodCard, cash: amount(50), want: 50},
		{name: "a cash payment with no cash is refused", total: 100, method: PaymentMethodCash, cash: amount(0), wantErr: ErrCashContradictsMethod},
		{name: "a three-way split led by cash may hold under half in cash", total: 100, method: PaymentMethodCash, cash: amount(40), want: 40},
		{name: "a card payment with mostly cash is refused", total: 100, method: PaymentMethodCard, cash: amount(90), wantErr: ErrCashContradictsMethod},
		{name: "an order on account keeps no cash", total: 100, method: PaymentMethodOnAccount, want: 0},
		{name: "an order on account sent a zero cash part keeps none", total: 100, method: PaymentMethodOnAccount, cash: amount(0), want: 0},
		{name: "an order on account with any cash part is refused", total: 100, method: PaymentMethodOnAccount, cash: amount(2), wantErr: ErrCashContradictsMethod},
		{name: "an order on account owing nothing is refused", total: 0, method: PaymentMethodOnAccount, wantErr: ErrOnAccountNothingOwed},
		{name: "an order on account with a negative total is refused", total: -5, method: PaymentMethodOnAccount, wantErr: ErrOnAccountNothingOwed},
		{name: "an order on account owing one cent is taken", total: 0.01, method: PaymentMethodOnAccount, want: 0},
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
