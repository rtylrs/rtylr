package domain

import "testing"

func TestRegisterPurchaseOrderItemQuantityExpected(t *testing.T) {
	for _, tc := range []struct {
		name              string
		ordered, received string
		want              string
	}{
		{"nothing received", "12.000", "0.000", "12.000"},
		{"part received, exact decimals", "12.000", "4.500", "7.500"},
		{"tenths that floats get wrong", "0.300", "0.100", "0.200"},
		{"fully received", "5.000", "5.000", "0.000"},
		{"more received than ordered", "5.000", "6.250", "0.000"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			got, err := RegisterPurchaseOrderItem{QuantityOrdered: tc.ordered, QuantityReceived: tc.received}.QuantityExpected()
			if err != nil {
				t.Fatal(err)
			}
			if got != tc.want {
				t.Fatalf("QuantityExpected = %q, want %q", got, tc.want)
			}
		})
	}
	if _, err := (RegisterPurchaseOrderItem{QuantityOrdered: "twelve", QuantityReceived: "0"}).QuantityExpected(); err == nil {
		t.Fatal("a malformed quantity must be an error, not a silent zero")
	}
}
