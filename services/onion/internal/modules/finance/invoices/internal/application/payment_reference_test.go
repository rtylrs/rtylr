package application

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
)

// A payment recorded by hand may not take a till's reference, or it would
// stand in for the money the till takes under it.
func TestRecordPayment_RefusesATillReference(t *testing.T) {
	svc := NewService(&mockRepo{generatedID: 1}, nil)
	for _, reference := range []string{"pos-register-830", " POS-REGISTER-830 "} {
		_, err := svc.RecordPayment(context.Background(), 1, domain.PaymentInput{
			InvoiceID: 5, Amount: 10, PaymentDate: "2026-12-15", Method: "cash", Reference: reference,
		})
		if !errors.Is(err, domain.ErrReservedPaymentReference) {
			t.Fatalf("reference %q: got %v, want ErrReservedPaymentReference", reference, err)
		}
	}
	if _, err := svc.RecordPayment(context.Background(), 1, domain.PaymentInput{
		InvoiceID: 5, Amount: 10, PaymentDate: "2026-12-15", Method: "cash", Reference: "cheque 1182",
	}); err != nil {
		t.Fatalf("an ordinary reference: %v", err)
	}
}
