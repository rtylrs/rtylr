package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/erp/inventory"
	"github.com/voxire/onion/internal/modules/pos"
	"github.com/voxire/onion/internal/modules/pos/locations"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/application"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/settings"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/testutil"
)

func TestPOSSaleAndRefundRouteToMatchingCafeWarehouses(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	repo := configuredOrderRepository(db)

	suffix := time.Now().UnixNano()
	hamraName := fmt.Sprintf("Hamra Cafe %d", suffix)
	marMikhaelName := fmt.Sprintf("Mar Mikhael Cafe %d", suffix)
	explicitWhName := fmt.Sprintf("Central Roastery %d", suffix)

	insertPOSLocation := func(businessID int64, name string, warehouseID *int64) int64 {
		t.Helper()
		var wh any
		if warehouseID != nil {
			wh = *warehouseID
		}
		res, err := db.ExecContext(ctx,
			`INSERT INTO pos_locations (owner_id, business_id, warehouse_id, name, is_active) VALUES (?, ?, ?, ?, TRUE)`,
			businessID, businessID, wh, name)
		if err != nil {
			t.Fatalf("insert pos_location %q: %v", name, err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM stock_locations WHERE business_id = ? AND source_table = 'pos_locations' AND source_id = ?`, businessID, id)
			_, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, id)
		})
		return id
	}

	insertWarehouse := func(businessID int64, name string) (warehouseID, stockLocID int64) {
		t.Helper()
		res, err := db.ExecContext(ctx,
			`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
			businessID, businessID, name)
		if err != nil {
			t.Fatalf("insert erp_warehouse %q: %v", name, err)
		}
		warehouseID, err = res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		res, err = db.ExecContext(ctx,
			`INSERT INTO stock_locations (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active)
			 VALUES (?, ?, 'warehouse', 'erp_warehouses', ?, ?, FALSE, TRUE)`,
			businessID, businessID, warehouseID, name)
		if err != nil {
			t.Fatalf("insert stock_location %q: %v", name, err)
		}
		stockLocID, err = res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM stock_ledger WHERE location_id = ?`, stockLocID)
			_, _ = db.ExecContext(ctx, `DELETE FROM stock_levels WHERE location_id = ?`, stockLocID)
			_, _ = db.ExecContext(ctx, `DELETE FROM inventory_cost_layers WHERE location_id = ?`, stockLocID)
			_, _ = db.ExecContext(ctx, `DELETE FROM stock_locations WHERE id = ?`, stockLocID)
			_, _ = db.ExecContext(ctx, `DELETE FROM erp_warehouses WHERE id = ?`, warehouseID)
		})
		return warehouseID, stockLocID
	}

	hamraLocID := insertPOSLocation(testutil.BusinessID, hamraName, nil)
	marMikhaelLocID := insertPOSLocation(testutil.BusinessID, marMikhaelName, nil)
	hamraWhID, hamraStockLocID := insertWarehouse(testutil.BusinessID, hamraName)
	_, marMikhaelStockLocID := insertWarehouse(testutil.BusinessID, marMikhaelName)
	explicitWhID, explicitStockLocID := insertWarehouse(testutil.BusinessID, explicitWhName)
	popUpLocID := insertPOSLocation(testutil.BusinessID, fmt.Sprintf("Pop-up Stand %d", suffix), &explicitWhID)

	// Use an isolated session so service-level payment/refund totals never mutate shared fixture session 3201.
	sessRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, status, opening_cash, total_sales, total_orders)
		 VALUES (?, ?, ?, 4101, 'open', 0, 0, 0)`,
		testutil.BusinessID, testutil.BusinessID, hamraLocID)
	if err != nil {
		t.Fatalf("insert test session: %v", err)
	}
	testSessionID, err := sessRes.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, testSessionID)
	})

	espressoID := insertTestProduct(ctx, t, db, fmt.Sprintf("espresso-%d", suffix), 4.00)
	serviceFeeID := insertTestProduct(ctx, t, db, fmt.Sprintf("untracked-%d", suffix), 2.00)
	nullTrackID := insertTestProduct(ctx, t, db, fmt.Sprintf("null-track-%d", suffix), 3.00)
	if _, err := db.ExecContext(ctx, `UPDATE erp_products SET track_inventory = TRUE, stock_quantity = 82 WHERE id = ?`, espressoID); err != nil {
		t.Fatal(err)
	}
	if _, err := db.ExecContext(ctx, `UPDATE erp_products SET track_inventory = FALSE, stock_quantity = 0 WHERE id = ?`, serviceFeeID); err != nil {
		t.Fatal(err)
	}
	if _, err := db.ExecContext(ctx, `UPDATE erp_products SET track_inventory = NULL, stock_quantity = 5 WHERE id = ?`, nullTrackID); err != nil {
		t.Fatal(err)
	}
	for _, seed := range []struct {
		locID     int64
		productID int64
		qty       float64
	}{
		{hamraStockLocID, espressoID, 42},
		{marMikhaelStockLocID, espressoID, 30},
		{explicitStockLocID, espressoID, 10},
		{hamraStockLocID, nullTrackID, 5},
	} {
		if _, err := db.ExecContext(ctx,
			`INSERT INTO stock_levels (owner_id, business_id, location_id, product_id, on_hand) VALUES (?, ?, ?, ?, ?)`,
			testutil.BusinessID, testutil.BusinessID, seed.locID, seed.productID, seed.qty); err != nil {
			t.Fatal(err)
		}
	}
	t.Cleanup(func() {
		for _, pid := range []int64{espressoID, serviceFeeID, nullTrackID} {
			_, _ = db.ExecContext(ctx, `DELETE FROM inventory_cost_layers WHERE product_id = ?`, pid)
			_, _ = db.ExecContext(ctx, `DELETE FROM stock_ledger WHERE product_id = ?`, pid)
			_, _ = db.ExecContext(ctx, `DELETE FROM stock_levels WHERE product_id = ?`, pid)
		}
	})

	cleanupOrder := func(businessID, orderID int64) {
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM pos_outbox WHERE business_id = ? AND subject_id = ?`, businessID, orderID)
			_, _ = db.ExecContext(ctx, `DELETE FROM platform_events WHERE business_id = ? AND subject_id = ?`, businessID, orderID)
			_, _ = db.ExecContext(ctx, `DELETE FROM pos_refunds WHERE order_id = ?`, orderID)
			_, _ = db.ExecContext(ctx, `DELETE FROM pos_order_items WHERE order_id = ?`, orderID)
			_, _ = db.ExecContext(ctx, `DELETE FROM pos_orders WHERE id = ?`, orderID)
		})
	}

	warehouseOnHand := func(businessID, stockLocID, productID int64) float64 {
		t.Helper()
		var qty float64
		if err := db.QueryRowContext(ctx,
			`SELECT COALESCE(on_hand, 0) FROM stock_levels WHERE business_id = ? AND location_id = ? AND product_id = ?`,
			businessID, stockLocID, productID).Scan(&qty); err != nil {
			t.Fatalf("read stock_levels biz=%d loc=%d prod=%d: %v", businessID, stockLocID, productID, err)
		}
		return qty
	}

	locModule := locations.NewModule(ctx, db)
	consumer := inventory.NewModule(ctx, db).WithPOSBranchInfoReader(locModule.StockBranchInfo)
	dispatcher := eventbus.NewDispatcher(db, consumer).WithSources(pos.Facts(db))
	svc := application.NewService(repo, settings.NewService(ctx, db)).WithStockEventHook(consumer.DispatchEvent)

	// 1. Cash sale of 1 Espresso + 1 untracked item + 1 NULL track_inventory item at Hamra Cafe.
	// Using the application service verifies immediate post-commit deduction AND idempotency on worker replay.
	hamraOrderID, err := repo.CreateOrder(ctx, testutil.BusinessID, 4101, fmt.Sprintf("HAMRA-%d", suffix), domain.OrderInput{
		SessionID: testSessionID, LocationID: hamraLocID, Type: domain.OrderTypeTakeaway,
		Items: []domain.OrderItemInput{
			{MenuItemID: espressoID, Name: "Espresso", Quantity: 1, UnitPrice: 4.00},
			{MenuItemID: serviceFeeID, Name: "Cup Sleeve", Quantity: 1, UnitPrice: 2.00},
			{MenuItemID: nullTrackID, Name: "House Syrup", Quantity: 1, UnitPrice: 3.00},
		},
	})
	if err != nil {
		t.Fatalf("CreateOrder Hamra: %v", err)
	}
	cleanupOrder(testutil.BusinessID, hamraOrderID)

	if err := svc.ProcessPayment(ctx, testutil.BusinessID, domain.PaymentInput{
		OrderID: hamraOrderID, AmountPaid: 9.00, PaymentMethod: domain.PaymentMethodCash,
	}); err != nil {
		t.Fatalf("ProcessPayment Hamra: %v", err)
	}

	// Immediate deduction without waiting for worker cron.
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, espressoID); got != 41 {
		t.Fatalf("Hamra Cafe Espresso stock immediately after sale = %v, want 41", got)
	}
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, nullTrackID); got != 5 {
		t.Fatalf("Hamra Cafe NULL-track product stock after sale = %v, want 5 (untracked, no scan error)", got)
	}
	if got := warehouseOnHand(testutil.BusinessID, marMikhaelStockLocID, espressoID); got != 30 {
		t.Fatalf("Mar Mikhael Cafe Espresso stock after Hamra sale = %v, want 30", got)
	}

	// Worker outbox relay/dispatch must be an exact idempotent no-op (no double deduction).
	if _, err := dispatcher.DispatchBatch(ctx); err != nil {
		t.Fatalf("DispatchBatch after Hamra sale: %v", err)
	}
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, espressoID); got != 41 {
		t.Fatalf("Hamra Cafe Espresso stock after worker replay = %v, want 41", got)
	}

	// No phantom pos_branch stock_location was created for Hamra Cafe.
	var phantomCount int
	if err := db.QueryRowContext(ctx,
		`SELECT COUNT(*) FROM stock_locations WHERE business_id = ? AND source_table = 'pos_locations' AND source_id = ?`,
		testutil.BusinessID, hamraLocID).Scan(&phantomCount); err != nil {
		t.Fatal(err)
	}
	if phantomCount != 0 {
		t.Fatalf("phantom pos_branch stock_locations for Hamra Cafe = %d, want 0", phantomCount)
	}

	// 2. Cash sale of 2 Espressos at Mar Mikhael Cafe (via outbox + worker path).
	mmOrderID, err := repo.CreateOrder(ctx, testutil.BusinessID, 4101, fmt.Sprintf("MM-%d", suffix), domain.OrderInput{
		SessionID: testSessionID, LocationID: marMikhaelLocID, Type: domain.OrderTypeTakeaway,
		Items: []domain.OrderItemInput{
			{MenuItemID: espressoID, Name: "Espresso", Quantity: 2, UnitPrice: 4.00},
		},
	})
	if err != nil {
		t.Fatalf("CreateOrder Mar Mikhael: %v", err)
	}
	cleanupOrder(testutil.BusinessID, mmOrderID)

	if err := repo.ProcessPayment(ctx, testutil.BusinessID, mmOrderID, domain.PaymentInput{
		AmountPaid: 8.00, PaymentMethod: domain.PaymentMethodCash,
	}); err != nil {
		t.Fatalf("ProcessPayment Mar Mikhael: %v", err)
	}
	if _, err := dispatcher.DispatchBatch(ctx); err != nil {
		t.Fatalf("DispatchBatch after Mar Mikhael sale: %v", err)
	}
	if got := warehouseOnHand(testutil.BusinessID, marMikhaelStockLocID, espressoID); got != 28 {
		t.Fatalf("Mar Mikhael Cafe Espresso stock after sale = %v, want 28", got)
	}
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, espressoID); got != 41 {
		t.Fatalf("Hamra Cafe Espresso stock after Mar Mikhael sale = %v, want 41", got)
	}

	// 3. Explicit pos_locations.warehouse_id routes even when branch name != warehouse name.
	popUpOrderID, err := repo.CreateOrder(ctx, testutil.BusinessID, 4101, fmt.Sprintf("POP-%d", suffix), domain.OrderInput{
		SessionID: testSessionID, LocationID: popUpLocID, Type: domain.OrderTypeTakeaway,
		Items: []domain.OrderItemInput{
			{MenuItemID: espressoID, Name: "Espresso", Quantity: 3, UnitPrice: 4.00},
		},
	})
	if err != nil {
		t.Fatalf("CreateOrder Pop-up: %v", err)
	}
	cleanupOrder(testutil.BusinessID, popUpOrderID)

	if err := svc.ProcessPayment(ctx, testutil.BusinessID, domain.PaymentInput{
		OrderID: popUpOrderID, AmountPaid: 12.00, PaymentMethod: domain.PaymentMethodCash,
	}); err != nil {
		t.Fatalf("ProcessPayment Pop-up: %v", err)
	}
	if got := warehouseOnHand(testutil.BusinessID, explicitStockLocID, espressoID); got != 7 {
		t.Fatalf("Central Roastery stock after explicit-link Pop-up sale = %v, want 7", got)
	}

	// 4. Full refund of Hamra Cafe order restores Espresso stock to 42 immediately and is idempotent on replay,
	// even if an order item was marked cancelled after payment and even if the branch's warehouse_id changes before refund.
	if _, err := db.ExecContext(ctx, `UPDATE pos_order_items SET status = 'cancelled' WHERE order_id = ? AND menu_item_id = ?`, hamraOrderID, espressoID); err != nil {
		t.Fatal(err)
	}
	if _, err := db.ExecContext(ctx, `UPDATE pos_locations SET warehouse_id = ? WHERE id = ?`, explicitWhID, hamraLocID); err != nil {
		t.Fatal(err)
	}
	if _, err := svc.ProcessRefund(ctx, testutil.BusinessID, 4101, domain.RefundInput{
		OrderID: hamraOrderID, Amount: 9.00, Reason: "customer changed mind",
	}); err != nil {
		t.Fatalf("ProcessRefund Hamra: %v", err)
	}
	// Restore hamraLocID.warehouse_id back to NULL for subsequent assertions.
	if _, err := db.ExecContext(ctx, `UPDATE pos_locations SET warehouse_id = NULL WHERE id = ?`, hamraLocID); err != nil {
		t.Fatal(err)
	}
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, espressoID); got != 42 {
		t.Fatalf("Hamra Cafe Espresso stock immediately after refund = %v, want 42 (reversed original sale warehouse)", got)
	}
	if got := warehouseOnHand(testutil.BusinessID, explicitStockLocID, espressoID); got != 7 {
		t.Fatalf("Central Roastery stock must be untouched by Hamra refund = %v, want 7", got)
	}
	if _, err := dispatcher.DispatchBatch(ctx); err != nil {
		t.Fatalf("DispatchBatch after Hamra refund: %v", err)
	}
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, espressoID); got != 42 {
		t.Fatalf("Hamra Cafe Espresso stock after refund replay = %v, want 42", got)
	}
	if got := warehouseOnHand(testutil.BusinessID, marMikhaelStockLocID, espressoID); got != 28 {
		t.Fatalf("Mar Mikhael Cafe Espresso stock after Hamra refund = %v, want 28", got)
	}

	// 5. Sale of an item with no stock product (deleted/missing erp_products row) succeeds cleanly.
	if err := consumer.DispatchEvent(ctx, eventbus.Event{
		BusinessID:  testutil.BusinessID,
		Type:        poscontract.OrderPaidType,
		SubjectType: "pos_order",
		SubjectID:   suffix % 1_000_000_000,
		Payload: poscontract.PaidOrder{
			BranchID: hamraLocID,
			Items:    []poscontract.OrderItem{{ProductID: 999999991, Quantity: 1}},
		},
	}); err != nil {
		t.Fatalf("DispatchEvent for item with no stock product should succeed cleanly, got: %v", err)
	}

	// 6. Refund on a negative-stock POS location succeeds (never rejected with ErrInsufficientStock).
	negProductID := insertTestProduct(ctx, t, db, fmt.Sprintf("neg-stock-%d", suffix), 5.00)
	if _, err := db.ExecContext(ctx, `UPDATE erp_products SET track_inventory = TRUE, stock_quantity = 0 WHERE id = ?`, negProductID); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM inventory_cost_layers WHERE product_id = ?`, negProductID)
		_, _ = db.ExecContext(ctx, `DELETE FROM stock_ledger WHERE product_id = ?`, negProductID)
		_, _ = db.ExecContext(ctx, `DELETE FROM stock_levels WHERE product_id = ?`, negProductID)
	})
	negOrderID, err := repo.CreateOrder(ctx, testutil.BusinessID, 4101, fmt.Sprintf("NEG-%d", suffix), domain.OrderInput{
		SessionID: testSessionID, LocationID: hamraLocID, Type: domain.OrderTypeTakeaway,
		Items: []domain.OrderItemInput{{MenuItemID: negProductID, Name: "Oversold Item", Quantity: 3, UnitPrice: 5.00}},
	})
	if err != nil {
		t.Fatalf("CreateOrder negative stock: %v", err)
	}
	cleanupOrder(testutil.BusinessID, negOrderID)
	if err := svc.ProcessPayment(ctx, testutil.BusinessID, domain.PaymentInput{
		OrderID: negOrderID, AmountPaid: 15.00, PaymentMethod: domain.PaymentMethodCash,
	}); err != nil {
		t.Fatalf("ProcessPayment negative stock: %v", err)
	}
	// Push stock even deeper (-5) so refunding +3 still ends negative (-2).
	if _, err := db.ExecContext(ctx,
		`UPDATE stock_levels SET on_hand = -5 WHERE business_id = ? AND location_id = ? AND product_id = ?`,
		testutil.BusinessID, hamraStockLocID, negProductID); err != nil {
		t.Fatal(err)
	}
	if _, err := svc.ProcessRefund(ctx, testutil.BusinessID, 4101, domain.RefundInput{
		OrderID: negOrderID, Amount: 15.00, Reason: "oversold refund",
	}); err != nil {
		t.Fatalf("ProcessRefund on negative stock: %v", err)
	}
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, negProductID); got != -2 {
		t.Fatalf("negative stock after +3 refund = %v, want -2", got)
	}

	// 6b. Order created with location_id = 0 falls back via session_id -> pos_sessions.location_id (Hamra Cafe).
	sessFallbackOrderID, err := repo.CreateOrder(ctx, testutil.BusinessID, 4101, fmt.Sprintf("SESS-%d", suffix), domain.OrderInput{
		SessionID: testSessionID, LocationID: 0, Type: domain.OrderTypeTakeaway,
		Items: []domain.OrderItemInput{{MenuItemID: espressoID, Name: "Espresso", Quantity: 1, UnitPrice: 4.00}},
	})
	if err != nil {
		t.Fatalf("CreateOrder session fallback: %v", err)
	}
	cleanupOrder(testutil.BusinessID, sessFallbackOrderID)
	if err := repo.ProcessPayment(ctx, testutil.BusinessID, sessFallbackOrderID, domain.PaymentInput{
		AmountPaid: 4.00, PaymentMethod: domain.PaymentMethodCash,
	}); err != nil {
		t.Fatalf("ProcessPayment session fallback: %v", err)
	}
	if _, err := dispatcher.DispatchBatch(ctx); err != nil {
		t.Fatalf("DispatchBatch session fallback: %v", err)
	}
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, espressoID); got != 41 {
		t.Fatalf("Hamra Cafe stock after session-fallback sale = %v, want 41", got)
	}
	// Restore Hamra back to 42 via refund so final checks below stay clear.
	if _, err := svc.ProcessRefund(ctx, testutil.BusinessID, 4101, domain.RefundInput{
		OrderID: sessFallbackOrderID, Amount: 4.00, Reason: "cleanup",
	}); err != nil {
		t.Fatalf("ProcessRefund session fallback: %v", err)
	}
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, espressoID); got != 42 {
		t.Fatalf("Hamra Cafe stock after session-fallback refund = %v, want 42", got)
	}

	// 7. Two-business isolation: another business's POS location named "Hamra Cafe" or pointing to
	// Business A's Hamra Cafe warehouse_id cannot touch Business A's warehouse stock.
	otherHamraLocID := insertPOSLocation(testutil.OtherBusinessID, hamraName, nil)
	otherHijackLocID := insertPOSLocation(testutil.OtherBusinessID, fmt.Sprintf("Hijack %d", suffix), &hamraWhID)

	res, err := db.ExecContext(ctx,
		`INSERT INTO erp_products (owner_id, business_id, name, sale_price, is_active, track_inventory)
		 VALUES (?, ?, ?, 4.00, TRUE, TRUE)`,
		testutil.OtherBusinessID, testutil.OtherBusinessID, fmt.Sprintf("other-espresso-%d", suffix))
	if err != nil {
		t.Fatal(err)
	}
	otherProductID, err := res.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM inventory_cost_layers WHERE business_id = ? AND product_id = ?`, testutil.OtherBusinessID, otherProductID)
		_, _ = db.ExecContext(ctx, `DELETE FROM stock_ledger WHERE business_id = ? AND product_id = ?`, testutil.OtherBusinessID, otherProductID)
		_, _ = db.ExecContext(ctx, `DELETE FROM stock_levels WHERE business_id = ? AND product_id = ?`, testutil.OtherBusinessID, otherProductID)
		_, _ = db.ExecContext(ctx, `DELETE FROM erp_products WHERE id = ?`, otherProductID)
	})

	// Same name in Business B must not resolve to Business A's warehouse.
	if err := consumer.DispatchEvent(ctx, eventbus.Event{
		BusinessID:  testutil.OtherBusinessID,
		Type:        poscontract.OrderPaidType,
		SubjectType: "pos_order",
		SubjectID:   (suffix % 1_000_000_000) + 1,
		Payload: poscontract.PaidOrder{
			BranchID: otherHamraLocID,
			Items:    []poscontract.OrderItem{{ProductID: otherProductID, Quantity: 2}},
		},
	}); err != nil {
		t.Fatalf("Business B sale at its own location failed: %v", err)
	}
	if got := warehouseOnHand(testutil.BusinessID, hamraStockLocID, espressoID); got != 42 {
		t.Fatalf("Business A Hamra Cafe stock changed after Business B sale: got %v, want 42", got)
	}

	// Foreign warehouse_id on Business B's POS location must be refused loudly (never silent).
	err = consumer.DispatchEvent(ctx, eventbus.Event{
		BusinessID:  testutil.OtherBusinessID,
		Type:        poscontract.OrderPaidType,
		SubjectType: "pos_order",
		SubjectID:   (suffix % 1_000_000_000) + 2,
		Payload: poscontract.PaidOrder{
			BranchID: otherHijackLocID,
			Items:    []poscontract.OrderItem{{ProductID: otherProductID, Quantity: 1}},
		},
	})
	if err == nil {
		t.Fatal("expected error when Business B POS location references Business A warehouse_id, got nil")
	}

	// Foreign branch_id in event must also fail loudly (never silent) and remain undispatched in platform_events for retry.
	badOrderID := (suffix % 1_000_000_000) + 3
	err = consumer.DispatchEvent(ctx, eventbus.Event{
		BusinessID:  testutil.OtherBusinessID,
		Type:        poscontract.OrderPaidType,
		SubjectType: "pos_order",
		SubjectID:   badOrderID,
		Payload: poscontract.PaidOrder{
			BranchID: hamraLocID, // belongs to Business A!
			Items:    []poscontract.OrderItem{{ProductID: otherProductID, Quantity: 1}},
		},
	})
	if err == nil {
		t.Fatal("expected error when Business B event references Business A branch_id, got nil")
	}

	// Product scalar cache (erp_products.stock_quantity) matches total movements:
	// started at 82, -1 Hamra, -2 Mar Mikhael, -3 Pop-up, +1 Hamra refund = 77.
	var productStock float64
	if err := db.QueryRowContext(ctx,
		`SELECT stock_quantity FROM erp_products WHERE business_id = ? AND id = ?`,
		testutil.BusinessID, espressoID).Scan(&productStock); err != nil {
		t.Fatal(err)
	}
	if productStock != 77 {
		t.Fatalf("erp_products.stock_quantity = %v, want 77", productStock)
	}
}
