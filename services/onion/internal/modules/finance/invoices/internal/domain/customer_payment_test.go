package domain

import (
	"reflect"
	"testing"

	"github.com/voxire/onion/internal/platform/money"
)

func TestAllocatePayment(t *testing.T) {
	dues := []OpenDue{{InvoiceID: 1, Due: 1000}, {InvoiceID: 2, Due: 0}, {InvoiceID: 3, Due: 600}, {InvoiceID: 4, Due: 400}}
	for _, tc := range []struct {
		name      string
		amount    money.Amount
		want      []PaymentShare
		unapplied money.Amount
	}{
		{"part of the first", 250, []PaymentShare{{1, 250}}, 0},
		{"exactly the first", 1000, []PaymentShare{{1, 1000}}, 0},
		{"into the third, skipping one owing nothing", 1250, []PaymentShare{{1, 1000}, {3, 250}}, 0},
		{"everything", 2000, []PaymentShare{{1, 1000}, {3, 600}, {4, 400}}, 0},
		{"more than everything", 2050, []PaymentShare{{1, 1000}, {3, 600}, {4, 400}}, 50},
	} {
		t.Run(tc.name, func(t *testing.T) {
			got, left := AllocatePayment(tc.amount, dues)
			if !reflect.DeepEqual(got, tc.want) || left != tc.unapplied {
				t.Fatalf("AllocatePayment(%d) = %v, %d; want %v, %d", tc.amount, got, left, tc.want, tc.unapplied)
			}
		})
	}
	if got, left := AllocatePayment(500, nil); len(got) != 0 || left != 500 {
		t.Fatalf("no invoices = %v, %d; want nothing applied", got, left)
	}
}
