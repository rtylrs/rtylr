package infrastructure_test

import (
	"context"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/bills/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// TestRegisterOpenBills_SupplierScopedAndTenantSafe checks the Register's
// open bills: only the picked supplier's unpaid bills in the caller's
// business, oldest due first, with the exact amount owed, paged.
func TestRegisterOpenBills_SupplierScopedAndTenantSafe(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	const businessA = testutil.BusinessID
	const businessB int64 = 9200201
	supplier := 930000000 + time.Now().UnixNano()%1000000
	otherSupplier := supplier + 1

	insert := func(business, supplierID int64, amount, due, status, description string) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, `INSERT INTO finance_bills (owner_id, business_id, supplier_id, amount, currency, due_date, status, description) VALUES (?, ?, ?, ?, 'USD', ?, ?, ?)`,
			business, business, supplierID, amount, due, status, description)
		if err != nil {
			t.Fatal(err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		return id
	}
	late := insert(businessA, supplier, "80.00", "2026-01-05", "overdue", "INV-LATE")
	soon := insert(businessA, supplier, "120.50", "2026-02-01", "pending", "INV-SOON")
	insert(businessA, supplier, "10.00", "2026-01-01", "paid", "PAID")
	insert(businessA, otherSupplier, "15.00", "2026-01-01", "pending", "OTHER-SUPPLIER")
	otherBusiness := insert(businessB, supplier, "999.99", "2026-01-01", "pending", "OTHER-BUSINESS")

	bills, more, err := repo.ListRegisterOpenBills(ctx, businessA, supplier, 100, 0)
	if err != nil {
		t.Fatal(err)
	}
	if more || len(bills) != 2 || bills[0].ID != late || bills[1].ID != soon {
		t.Fatalf("open bills = %+v (more %t), want [%d %d]", bills, more, late, soon)
	}
	if got := bills[1].AmountOwed.String(); got != "120.50" {
		t.Fatalf("amount owed = %q, want 120.50", got)
	}
	if bills[0].Description != "INV-LATE" || bills[0].Status != "overdue" || bills[0].Currency != "USD" {
		t.Fatalf("first bill = %+v", bills[0])
	}

	page, more, err := repo.ListRegisterOpenBills(ctx, businessA, supplier, 1, 0)
	if err != nil || !more || len(page) != 1 || page[0].ID != late {
		t.Fatalf("first page = %+v (more %t, err %v), want [%d] with more", page, more, err, late)
	}
	page, more, err = repo.ListRegisterOpenBills(ctx, businessA, supplier, 1, 1)
	if err != nil || more || len(page) != 1 || page[0].ID != soon {
		t.Fatalf("second page = %+v (more %t, err %v), want [%d]", page, more, err, soon)
	}

	theirs, _, err := repo.ListRegisterOpenBills(ctx, businessB, supplier, 100, 0)
	if err != nil {
		t.Fatal(err)
	}
	if len(theirs) != 1 || theirs[0].ID != otherBusiness {
		t.Fatalf("business B sees %+v, want only its own bill %d", theirs, otherBusiness)
	}
}
