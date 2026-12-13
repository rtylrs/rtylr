package infrastructure_test

import (
	"context"
	"database/sql"
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/testutil"
)

// TestRegisterOpenPurchaseOrders_SupplierLocationAndTenantScoped checks the
// Register's open purchase orders: sent, approved or partly received orders
// of the picked supplier, for this till's location or none, in the caller's
// business only, soonest expected first, with lines named from the same
// business.
func TestRegisterOpenPurchaseOrders_SupplierLocationAndTenantScoped(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	const businessA = testutil.BusinessID
	const businessB int64 = 9200202
	const till, otherTill int64 = 3001, 3002
	stamp := time.Now().UnixNano() % 1000000
	supplier := 931000000 + stamp
	otherSupplier := supplier + 1

	product := func(business int64, name, unit string) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, `INSERT INTO erp_products (owner_id, business_id, name, unit, is_active) VALUES (?, ?, ?, ?, TRUE)`, business, business, name, unit)
		if err != nil {
			t.Fatal(err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	order := func(business, supplierID int64, status string, location, expected any) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, `INSERT INTO erp_purchase_orders (owner_id, business_id, supplier_id, po_number, status, destination_location_id, expected_delivery) VALUES (?, ?, ?, ?, ?, ?, ?)`,
			business, business, supplierID, "PO-"+status, status, location, expected)
		if err != nil {
			t.Fatal(err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	line := func(orderID, productID int64, ordered, received string) {
		t.Helper()
		if _, err := db.ExecContext(ctx, `INSERT INTO erp_purchase_order_items (purchase_order_id, product_id, quantity_ordered, quantity_received, unit_cost, total_cost) VALUES (?, ?, ?, ?, 1, 1)`, orderID, productID, ordered, received); err != nil {
			t.Fatal(err)
		}
	}
	milk := product(businessA, "Whole milk", "l")
	theirProduct := product(businessB, "Their secret blend", "kg")

	partial := order(businessA, supplier, "partial", till, "2026-01-05")
	line(partial, milk, "10.000", "4.500")
	sent := order(businessA, supplier, "sent", nil, "2026-01-10")
	line(sent, milk, "12.000", "0.000")
	approved := order(businessA, supplier, "approved", nil, nil)
	line(approved, theirProduct, "3.000", "0.000")
	order(businessA, supplier, "approved", otherTill, "2026-01-01")
	order(businessA, supplier, "draft", nil, "2026-01-01")
	order(businessA, supplier, "received", nil, "2026-01-01")
	order(businessA, supplier, "cancelled", nil, "2026-01-01")
	order(businessA, otherSupplier, "sent", nil, "2026-01-01")
	theirs := order(businessB, supplier, "sent", nil, "2026-01-01")
	line(theirs, theirProduct, "1.000", "0.000")

	orders, more, err := repo.ListRegisterOpenPurchaseOrders(ctx, businessA, supplier, till, 20, 0)
	if err != nil {
		t.Fatal(err)
	}
	if more || len(orders) != 3 || orders[0].ID != partial || orders[1].ID != sent || orders[2].ID != approved {
		ids := make([]int64, 0, len(orders))
		for _, o := range orders {
			ids = append(ids, o.ID)
		}
		t.Fatalf("open orders = %v (more %t), want [%d %d %d]", ids, more, partial, sent, approved)
	}
	first := orders[0]
	if first.ExpectedDelivery == nil || first.ExpectedDelivery.Format(time.DateOnly) != "2026-01-05" || len(first.Items) != 1 {
		t.Fatalf("partial order = %+v", first)
	}
	if item := first.Items[0]; item.ProductName != "Whole milk" || item.Unit != "l" || item.QuantityOrdered != "10.000" || item.QuantityReceived != "4.500" {
		t.Fatalf("partial order line = %+v", item)
	}
	if orders[2].ExpectedDelivery != nil {
		t.Fatalf("an order with no expected day must come last with none, got %v", orders[2].ExpectedDelivery)
	}
	if name := orders[2].Items[0].ProductName; name != "" {
		t.Fatalf("a line naming another business's product leaked its name %q", name)
	}

	page, more, err := repo.ListRegisterOpenPurchaseOrders(ctx, businessA, supplier, till, 1, 0)
	if err != nil || !more || len(page) != 1 || page[0].ID != partial {
		t.Fatalf("first page = %+v (more %t, err %v)", page, more, err)
	}

	bOrders, _, err := repo.ListRegisterOpenPurchaseOrders(ctx, businessB, supplier, till, 20, 0)
	if err != nil || len(bOrders) != 1 || bOrders[0].ID != theirs {
		t.Fatalf("business B sees %+v (err %v), want only its own order %d", bOrders, err, theirs)
	}

	lines, err := sqlc.New(db).ListRegisterPurchaseOrderItems(ctx, sqlc.ListRegisterPurchaseOrderItemsParams{BusinessID: businessA, PurchaseOrderID: theirs})
	if err != nil && !errors.Is(err, sql.ErrNoRows) {
		t.Fatal(err)
	}
	if len(lines) != 0 {
		t.Fatalf("business A read %d lines of business B's order", len(lines))
	}
}
