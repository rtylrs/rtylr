package application_test

import (
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
)

// Finance keeps an invoice's currency as it was typed, so one customer can
// have "usd" and "USD" invoices. They are one account.
func TestStatement_OneAccountHoweverTheCurrencyIsTyped(t *testing.T) {
	s := newTill(t)
	s.order(businessA, customerA, 8800501, "2026-11-11", "usd", "10.00")
	s.order(businessA, customerA, 8800502, "2026-11-10", "USD", "20.00")
	// Settles the invoice due first, the one typed in capitals.
	s.entry(businessA, customerA, 880511, poscontract.RegisterEntryCustomerPayment, "cash", "5.00", time.Date(2026, 11, 12, 10, 0, 0, 0, time.UTC))

	got := s.read(businessA, customerA, "2026-12-01", "")
	if len(got) != 1 || got[0].Opening != amount(t, "25") || got[0].Owed != amount(t, "25") {
		t.Fatalf("statements = %+v, want one opening on the 25.00 still owed", got)
	}
}
