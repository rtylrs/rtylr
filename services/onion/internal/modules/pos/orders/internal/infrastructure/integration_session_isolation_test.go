package infrastructure_test

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

func insertTestProductForBusiness(ctx context.Context, t *testing.T, db *sql.DB, businessID int64, name string, salePrice float64) int64 {
	t.Helper()
	result, err := db.ExecContext(ctx, `
		INSERT INTO erp_products (owner_id, business_id, name, sku, sale_price, is_active)
		VALUES (?, ?, ?, ?, ?, TRUE)
	`, businessID, businessID, name, fmt.Sprintf("TEST-%d-%s", businessID, name), salePrice)
	if err != nil {
		t.Fatalf("insert test product for business %d: %v", businessID, err)
	}
	productID, err := result.LastInsertId()
	if err != nil {
		t.Fatalf("test product id: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM erp_products WHERE id = ?`, productID)
	})
	return productID
}

func TestSessionIsolation_CreateOrderAndTotalsQueriesScopedByBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := configuredOrderRepository(db)
	ctx := context.WithoutCancel(context.Background())

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991099
		staffA    int64 = 4191
		staffB    int64 = 994192
	)

	locB, err := repo.CreateLocation(ctx, businessB, domain.LocationInput{Name: "IsoBranchB"})
	if err != nil {
		t.Fatalf("CreateLocation business B: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, locB)
	})

	productA := insertTestProductForBusiness(ctx, t, db, businessA, "IsoCoffeeA", 12.00)
	productB := insertTestProductForBusiness(ctx, t, db, businessB, "IsoCoffeeB", 20.00)

	sessionB, err := repo.OpenSession(ctx, businessB, staffB, locB, 100.00)
	if err != nil {
		t.Fatalf("OpenSession business B: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_refunds WHERE business_id IN (?, ?) AND order_id IN (SELECT id FROM pos_orders WHERE session_id = ?)`, businessA, businessB, sessionB)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_order_items WHERE order_id IN (SELECT id FROM pos_orders WHERE session_id = ?)`, sessionB)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_orders WHERE session_id = ?`, sessionB)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, sessionB)
	})

	orderB, err := repo.CreateOrder(ctx, businessB, staffB, fmt.Sprintf("TEST-ISO-B-%d", time.Now().UnixNano()), domain.OrderInput{
		SessionID: sessionB,
		Type:      domain.OrderTypeTakeaway,
		Items:     []domain.OrderItemInput{{MenuItemID: productB, Quantity: 1}},
	})
	if err != nil {
		t.Fatalf("CreateOrder business B: %v", err)
	}
	if err := repo.ProcessPayment(ctx, businessB, orderB, domain.PaymentInput{
		OrderID:       orderB,
		PaymentMethod: domain.PaymentMethodCash,
		AmountPaid:    20.00,
	}); err != nil {
		t.Fatalf("ProcessPayment business B: %v", err)
	}
	if err := repo.UpdateSessionTotals(ctx, businessB, sessionB, 20.00, 20.00, 0.00, 0.00, 1); err != nil {
		t.Fatalf("UpdateSessionTotals business B: %v", err)
	}

	// Business A cannot attach a new order to business B's session.
	_, err = repo.CreateOrder(ctx, businessA, staffA, fmt.Sprintf("TEST-ISO-A-%d", time.Now().UnixNano()), domain.OrderInput{
		SessionID: sessionB,
		Type:      domain.OrderTypeTakeaway,
		Items:     []domain.OrderItemInput{{MenuItemID: productA, Quantity: 1}},
	})
	if !errors.Is(err, domain.ErrSessionNotFound) {
		t.Fatalf("CreateOrder in A with B session = %v, want ErrSessionNotFound", err)
	}
	if inUse := db.Stats().InUse; inUse != 0 {
		t.Fatalf("%d connection(s) still in use after rejected CreateOrder", inUse)
	}

	// Business A cannot read business B's order session id.
	if _, err := repo.GetOrderSessionID(ctx, businessA, orderB); !errors.Is(err, sql.ErrNoRows) {
		t.Fatalf("GetOrderSessionID(A, orderB) = %v, want sql.ErrNoRows", err)
	}

	// Business A reading totals for B's session id sees zero (never reads B's paid orders).
	totalSales, cashSales, cardSales, onlineSales, totalOrders, err := repo.GetSessionTotals(ctx, businessA, sessionB)
	if err != nil {
		t.Fatalf("GetSessionTotals(A, sessionB): %v", err)
	}
	if totalSales != 0 || cashSales != 0 || cardSales != 0 || onlineSales != 0 || totalOrders != 0 {
		t.Fatalf("GetSessionTotals(A, sessionB) = (%.2f, %.2f, %.2f, %.2f, %d), want all zero",
			totalSales, cashSales, cardSales, onlineSales, totalOrders)
	}

	// Business A attempting to overwrite B's session totals or refunds must not affect B's row.
	if err := repo.UpdateSessionTotals(ctx, businessA, sessionB, 999.00, 999.00, 0, 0, 99); err != nil {
		t.Fatalf("UpdateSessionTotals(A, sessionB): %v", err)
	}
	if err := repo.UpdateSessionRefundTotals(ctx, businessA, sessionB, 15.00); err != nil {
		t.Fatalf("UpdateSessionRefundTotals(A, sessionB): %v", err)
	}

	sessB, err := repo.GetSessionByID(ctx, businessB, sessionB)
	if err != nil {
		t.Fatalf("GetSessionByID(B, sessionB): %v", err)
	}
	if sessB.TotalSales != 20.00 || sessB.TotalCashSales != 20.00 || sessB.TotalOrders != 1 || sessB.TotalRefunds != 0.00 {
		t.Fatalf("business B session mutated: sales=%.2f cash=%.2f orders=%d refunds=%.2f, want 20/20/1/0",
			sessB.TotalSales, sessB.TotalCashSales, sessB.TotalOrders, sessB.TotalRefunds)
	}
}
