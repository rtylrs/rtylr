package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// TestRegisterOpenInvoices_CustomerScopedAndTenantSafe checks the Register's
// open invoices: only the picked customer's sent invoices that still owe, in
// the caller's business, oldest due first, with the exact amount due, paged.
func TestRegisterOpenInvoices_CustomerScopedAndTenantSafe(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	const businessA = testutil.BusinessID
	const businessB int64 = 9200203
	stamp := time.Now().UnixNano() % 1000000
	customer := 932000000 + stamp
	otherCustomer := customer + 1

	n := 0
	insert := func(business, customerID int64, status, due, amountDue string) int64 {
		t.Helper()
		n++
		res, err := db.ExecContext(ctx, `INSERT INTO finance_invoices (owner_id, business_id, invoice_number, client_name, customer_id, status, issue_date, due_date, currency, total, amount_due) VALUES (?, ?, ?, 'Client', ?, ?, '2026-11-01', ?, 'USD', ?, ?)`,
			business, business, fmt.Sprintf("REG-%d-%d", stamp, n), customerID, status, due, amountDue, amountDue)
		if err != nil {
			t.Fatal(err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		return id
	}
	late := insert(businessA, customer, "overdue", "2026-11-20", "45.00")
	part := insert(businessA, customer, "partial", "2026-12-05", "12.35")
	sent := insert(businessA, customer, "sent", "2026-12-30", "200.00")
	viewed := insert(businessA, customer, "viewed", "2027-01-15", "7.50")
	insert(businessA, customer, "draft", "2026-11-01", "10.00")
	insert(businessA, customer, "paid", "2026-11-01", "0.00")
	insert(businessA, customer, "void", "2026-11-01", "10.00")
	insert(businessA, customer, "sent", "2026-11-01", "0.00")
	insert(businessA, otherCustomer, "sent", "2026-11-01", "15.00")
	theirs := insert(businessB, customer, "sent", "2026-11-01", "999.99")

	invoices, more, err := repo.ListRegisterOpenInvoices(ctx, businessA, customer, 100, 0)
	if err != nil {
		t.Fatal(err)
	}
	if more || len(invoices) != 4 || invoices[0].ID != late || invoices[1].ID != part || invoices[2].ID != sent || invoices[3].ID != viewed {
		t.Fatalf("open invoices = %+v (more %t), want [%d %d %d %d]", invoices, more, late, part, sent, viewed)
	}
	if got := invoices[1]; got.AmountDue.String() != "12.35" || got.Status != "partial" || got.Currency != "USD" {
		t.Fatalf("part-paid invoice = %+v, want 12.35 USD partial", got)
	}

	first, more, err := repo.ListRegisterOpenInvoices(ctx, businessA, customer, 1, 0)
	if err != nil || !more || len(first) != 1 || first[0].ID != late {
		t.Fatalf("one-row first page = %+v (more %t, err %v), want [%d] with more", first, more, err, late)
	}
	page, more, err := repo.ListRegisterOpenInvoices(ctx, businessA, customer, 2, 2)
	if err != nil || more || len(page) != 2 || page[0].ID != sent || page[1].ID != viewed {
		t.Fatalf("last page = %+v (more %t, err %v), want [%d %d] without more", page, more, err, sent, viewed)
	}

	bInvoices, _, err := repo.ListRegisterOpenInvoices(ctx, businessB, customer, 100, 0)
	if err != nil || len(bInvoices) != 1 || bInvoices[0].ID != theirs {
		t.Fatalf("business B sees %+v (err %v), want only its own invoice %d", bInvoices, err, theirs)
	}
}
