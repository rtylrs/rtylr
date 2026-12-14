package invoices_test

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/invoices"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/testutil"
)

const (
	chargeBusinessID      int64 = 86211
	chargeOtherBusinessID int64 = 86212
	chargeCustomerID      int64 = 552211
	chargeOrderID         int64 = 7700101
)

// businessCustomers is a customers module stand-in that knows which business
// each customer belongs to.
type businessCustomers map[int64]int64

func (c businessCustomers) CustomerSnapshot(_ context.Context, businessID, customerID int64) (string, string, string, error) {
	if c[customerID] != businessID {
		return "", "", "", errors.New("customer not in business")
	}
	return "Rami Haddad", "rami@example.test", "Hamra, Beirut", nil
}

func cleanCharges(t *testing.T, db *sql.DB) {
	t.Helper()
	for _, businessID := range []int64{chargeBusinessID, chargeOtherBusinessID} {
		for _, q := range []string{
			`DELETE it FROM finance_invoice_items it JOIN finance_invoices i ON i.id = it.invoice_id WHERE i.business_id = ?`,
			`DELETE FROM finance_invoices WHERE business_id = ?`,
		} {
			if _, err := db.Exec(q, businessID); err != nil {
				t.Fatalf("clean: %v", err)
			}
		}
	}
}

func tabCharge(customerID int64) poscontract.ChargedOrder {
	return poscontract.ChargedOrder{
		CustomerID: customerID, LocationID: 3, OrderNumber: "TAB-1", Currency: "LBP", ChargedOn: "2026-12-14",
		Subtotal: "900000.00", DiscountAmount: "100000.00", TaxAmount: "88000.00", Total: "888000.00",
		Lines: []poscontract.ChargedOrderLine{{Description: "Latte", Quantity: "2.000", UnitPrice: "450000.00", Total: "900000.00"}},
	}
}

type chargedInvoice struct {
	count                                                 int
	status, currency, total, due, tax, discount, subtotal string
	customerID                                            int64
	issued, dueDate, clientName                           string
	items                                                 int
}

func readCharged(t *testing.T, db *sql.DB, businessID, orderID int64) chargedInvoice {
	t.Helper()
	var c chargedInvoice
	if err := db.QueryRow(`SELECT COUNT(*) FROM finance_invoices WHERE business_id = ? AND source_type = 'pos_order' AND source_id = ?`,
		businessID, orderID).Scan(&c.count); err != nil {
		t.Fatalf("count: %v", err)
	}
	if c.count != 1 {
		return c
	}
	if err := db.QueryRow(`SELECT i.status, i.currency, i.total, i.amount_due, i.tax_amount, i.discount_amount, i.subtotal,
			i.customer_id, DATE_FORMAT(i.issue_date, '%Y-%m-%d'), DATE_FORMAT(i.due_date, '%Y-%m-%d'), i.client_name,
			(SELECT COUNT(*) FROM finance_invoice_items it WHERE it.invoice_id = i.id)
		FROM finance_invoices i WHERE i.business_id = ? AND i.source_type = 'pos_order' AND i.source_id = ?`,
		businessID, orderID).Scan(&c.status, &c.currency, &c.total, &c.due, &c.tax, &c.discount, &c.subtotal,
		&c.customerID, &c.issued, &c.dueDate, &c.clientName, &c.items); err != nil {
		t.Fatalf("read invoice: %v", err)
	}
	return c
}

// A POS order on account becomes one sent invoice for its customer, with the
// till's own amounts, whether the POS charges it or its fact does, and however
// many times either arrives.
func TestChargePOSOrder_InvoicesTheCustomerOnce(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	cleanCharges(t, db)
	t.Cleanup(func() { cleanCharges(t, db) })

	module := invoices.NewModule(ctx, db)
	module.SetCustomerSnapshotProvider(businessCustomers{chargeCustomerID: chargeBusinessID})

	if err := module.ChargePOSOrder(ctx, chargeBusinessID, chargeOrderID, tabCharge(chargeCustomerID)); err != nil {
		t.Fatalf("charge: %v", err)
	}
	payload, _ := json.Marshal(tabCharge(chargeCustomerID))
	fact := eventbus.Event{BusinessID: chargeBusinessID, Type: poscontract.OrderChargedToAccountType, SubjectType: "pos_order", SubjectID: chargeOrderID, Payload: payload}
	for range 2 {
		if err := module.DispatchEvent(ctx, fact); err != nil {
			t.Fatalf("charge again from the fact: %v", err)
		}
	}

	got := readCharged(t, db, chargeBusinessID, chargeOrderID)
	if got.count != 1 {
		t.Fatalf("invoices for the order = %d, want 1", got.count)
	}
	if got.status != "sent" || got.currency != "LBP" || got.customerID != chargeCustomerID || got.clientName != "Rami Haddad" {
		t.Errorf("invoice = %s %s customer %d %q, want sent LBP %d Rami Haddad", got.status, got.currency, got.customerID, got.clientName, chargeCustomerID)
	}
	if got.subtotal != "900000.00" || got.discount != "100000.00" || got.tax != "88000.00" || got.total != "888000.00" || got.due != "888000.00" {
		t.Errorf("amounts = %s - %s + %s = %s due %s, want the till's 900000.00 - 100000.00 + 88000.00 = 888000.00 all due",
			got.subtotal, got.discount, got.tax, got.total, got.due)
	}
	if got.issued != "2026-12-14" || got.dueDate != "2027-01-13" || got.items != 1 {
		t.Errorf("issued %s due %s items %d, want 2026-12-14, 30 days later 2027-01-13, 1 line", got.issued, got.dueDate, got.items)
	}
}

// A customer of another business is never charged, and one business's charge
// is invisible to the other.
func TestChargePOSOrder_StaysInsideTheBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	cleanCharges(t, db)
	t.Cleanup(func() { cleanCharges(t, db) })

	module := invoices.NewModule(ctx, db)
	module.SetCustomerSnapshotProvider(businessCustomers{chargeCustomerID: chargeBusinessID})

	if err := module.ChargePOSOrder(ctx, chargeOtherBusinessID, chargeOrderID, tabCharge(chargeCustomerID)); err == nil {
		t.Fatal("charged another business's customer")
	}
	if got := readCharged(t, db, chargeOtherBusinessID, chargeOrderID); got.count != 0 {
		t.Errorf("foreign invoices = %d, want 0", got.count)
	}

	// The same order id in two businesses is two different orders.
	module.SetCustomerSnapshotProvider(businessCustomers{chargeCustomerID: chargeBusinessID, chargeCustomerID + 1: chargeOtherBusinessID})
	if err := module.ChargePOSOrder(ctx, chargeBusinessID, chargeOrderID, tabCharge(chargeCustomerID)); err != nil {
		t.Fatalf("charge: %v", err)
	}
	if err := module.ChargePOSOrder(ctx, chargeOtherBusinessID, chargeOrderID, tabCharge(chargeCustomerID+1)); err != nil {
		t.Fatalf("charge in the other business: %v", err)
	}
	if a, b := readCharged(t, db, chargeBusinessID, chargeOrderID), readCharged(t, db, chargeOtherBusinessID, chargeOrderID); a.count != 1 || b.count != 1 || a.customerID == b.customerID {
		t.Errorf("per business invoices = %d (customer %d) and %d (customer %d), want one each for its own customer", a.count, a.customerID, b.count, b.customerID)
	}
}

// A charge the till could not have made is refused without an invoice.
func TestChargePOSOrder_RefusesABadCharge(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	cleanCharges(t, db)
	t.Cleanup(func() { cleanCharges(t, db) })

	module := invoices.NewModule(ctx, db)
	module.SetCustomerSnapshotProvider(businessCustomers{chargeCustomerID: chargeBusinessID})

	zero := tabCharge(chargeCustomerID)
	zero.Total = "0.00"
	noCustomer := tabCharge(0)
	badDate := tabCharge(chargeCustomerID)
	badDate.ChargedOn = "14/12/2026"
	for name, charge := range map[string]poscontract.ChargedOrder{"zero total": zero, "no customer": noCustomer, "bad date": badDate} {
		if err := module.ChargePOSOrder(ctx, chargeBusinessID, chargeOrderID, charge); err == nil {
			t.Errorf("%s: charged", name)
		}
	}
	if got := readCharged(t, db, chargeBusinessID, chargeOrderID); got.count != 0 {
		t.Errorf("invoices = %d, want 0", got.count)
	}
}
