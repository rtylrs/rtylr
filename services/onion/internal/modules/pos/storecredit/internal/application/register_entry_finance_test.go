package application_test

import (
	"context"
	"database/sql"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/invoices"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
)

type tabCustomers map[int64]int64

func (c tabCustomers) CustomerSnapshot(_ context.Context, businessID, customerID int64) (string, string, string, error) {
	if c[customerID] != businessID {
		return "", "", "", sql.ErrNoRows
	}
	return "Rania Haddad", "", "", nil
}

func cleanFinance(t *testing.T, db *sql.DB) {
	t.Helper()
	for _, q := range []string{
		`DELETE FROM finance_payments WHERE business_id = ?`,
		`DELETE FROM finance_customer_payments WHERE business_id = ?`,
		`DELETE it FROM finance_invoice_items it JOIN finance_invoices i ON i.id = it.invoice_id WHERE i.business_id = ?`,
		`DELETE FROM finance_invoices WHERE business_id = ?`,
	} {
		if _, err := db.Exec(q, businessA); err != nil {
			t.Fatalf("clean finance: %v", err)
		}
	}
}

// A dinar tab paid at the till, end to end: the Register writes the payment
// with three decimals, Finance keeps invoices in cents, and the payment must
// still settle the tab and keep the rest as credit.
func TestRegisterEntryHook_DinarPaymentSettlesARealTab(t *testing.T) {
	svc, db := setup(t)
	cleanFinance(t, db)
	t.Cleanup(func() { cleanFinance(t, db) })
	ctx := context.Background()
	finance := invoices.NewModule(ctx, db)
	finance.SetCustomerSnapshotProvider(tabCustomers{customerA: businessA})
	if err := finance.ChargePOSOrder(ctx, businessA, 88001, poscontract.ChargedOrder{
		CustomerID: customerA, LocationID: 3, OrderNumber: "KWD-TAB", Currency: "KWD", ChargedOn: "2026-12-14",
		Subtotal: "1.00", DiscountAmount: "0.00", TaxAmount: "0.00", Total: "1.00",
		Lines: []poscontract.ChargedOrderLine{{Description: "Latte", Quantity: "1.000", UnitPrice: "1.00", Total: "1.00"}},
	}); err != nil {
		t.Fatalf("charge the tab: %v", err)
	}

	hook := application.NewRegisterEntryHook(svc, finance)
	entry := customerEntry(businessA, customerA, 9101, poscontract.RegisterEntryCustomerPayment, "cash", "1.250")
	entry.Currency = "KWD"
	for attempt := range 2 {
		if err := hook.RegisterEntryRecorded(ctx, entry); err != nil {
			t.Fatalf("attempt %d: %v", attempt, err)
		}
	}

	var status, paid string
	if err := db.QueryRow(`SELECT status, amount_paid FROM finance_invoices WHERE business_id = ? AND source_id = 88001`, businessA).
		Scan(&status, &paid); err != nil {
		t.Fatalf("read the tab: %v", err)
	}
	if status != "paid" || paid != "1.00" {
		t.Errorf("tab = %s, %s paid; want paid, 1.00", status, paid)
	}
	if got := balance(t, svc, businessA, customerA, "KWD"); got != amount(t, "0.25") {
		t.Errorf("KWD credit = %s, want 0.25", got)
	}
}
