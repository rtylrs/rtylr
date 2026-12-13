package infrastructure_test

import (
	"context"
	"database/sql"
	"fmt"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/onlineorders/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/onlineorders/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// seedOrderableProduct adds a product that does not track stock, so orders for
// it never touch the shared stock fixtures.
func seedOrderableProduct(t *testing.T, db *sql.DB, businessID int64, name string) int64 {
	t.Helper()
	ctx := context.Background()
	result, err := db.ExecContext(ctx, `
		INSERT INTO erp_products (owner_id, business_id, name, sku, sale_price, tax_rate, is_active, track_inventory)
		VALUES (?, ?, ?, ?, 5.00, 0, TRUE, FALSE)`,
		testutil.OwnerID, businessID, name, fmt.Sprintf("supply-order-%d", time.Now().UnixNano()))
	if err != nil {
		t.Fatalf("seed product: %v", err)
	}
	id, err := result.LastInsertId()
	if err != nil {
		t.Fatalf("seed product id: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM store_order_items WHERE product_id = ?", id)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_products WHERE id = ?", id)
	})
	return id
}

func createOrderFor(ctx context.Context, repo *infrastructure.Repository, db *sql.DB, t *testing.T, businessID, productID int64) (int64, error) {
	t.Helper()
	id, err := repo.Create(ctx, testutil.OwnerID, businessID, domain.StoreOrderInput{
		CustomerName: "Supply order fixture",
		Status:       "pending",
		Items:        []domain.OrderItemInput{{ProductID: productID, Quantity: 1}},
	})
	if err == nil {
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, "DELETE FROM store_order_items WHERE order_id = ?", id)
			_, _ = db.ExecContext(ctx, "DELETE FROM store_orders WHERE id = ?", id)
		})
	}
	return id, err
}

// TestStoreOrders_RefuseNewLinesForSupplies checks that a product Operations
// marks as a supply cannot go into a new online order, that an order taken
// before it became a supply still confirms, and that another business's
// product is unaffected.
func TestStoreOrders_RefuseNewLinesForSupplies(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	const otherBusinessID int64 = 9200181

	cups := seedOrderableProduct(t, db, testutil.BusinessID, "Paper cups")
	otherCups := seedOrderableProduct(t, db, otherBusinessID, "Paper cups")

	earlier, err := createOrderFor(ctx, repo, db, t, testutil.BusinessID, cups)
	if err != nil {
		t.Fatalf("order before it is a supply: %v", err)
	}

	if _, err := db.ExecContext(ctx, "UPDATE erp_products SET is_supply = TRUE WHERE id = ?", cups); err != nil {
		t.Fatal(err)
	}

	_, err = createOrderFor(ctx, repo, db, t, testutil.BusinessID, cups)
	if err == nil || !strings.Contains(err.Error(), "unavailable") {
		t.Fatalf("new order for a supply: error = %v, want unavailable", err)
	}
	if err := repo.Update(ctx, testutil.BusinessID, earlier, domain.StoreOrderInput{Status: "confirmed"}); err != nil {
		t.Fatalf("confirming an order taken before it became a supply: %v", err)
	}
	if _, err := createOrderFor(ctx, repo, db, t, otherBusinessID, otherCups); err != nil {
		t.Fatalf("the other business's product of the same name: %v", err)
	}
}
