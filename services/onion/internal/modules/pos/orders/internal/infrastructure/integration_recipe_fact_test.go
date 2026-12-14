package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/inventory"
	"github.com/voxire/onion/internal/modules/pos"
	"github.com/voxire/onion/internal/modules/pos/locations"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/testutil"
)

// A paid POS order for a product with a recipe reaches ERP stock as its
// ingredients, end to end: order, payment, the outbox fact and the dispatcher.
func TestPaidRecipeOrderTakesItsIngredientsOutOfStock(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	repo := configuredOrderRepository(db)
	suffix := time.Now().UnixNano()
	latte := insertTestProduct(ctx, t, db, fmt.Sprintf("recipe-latte-%d", suffix), 4)
	milk := insertTestProduct(ctx, t, db, fmt.Sprintf("recipe-milk-%d", suffix), 1)
	if _, err := db.ExecContext(ctx, "UPDATE erp_products SET track_inventory = TRUE WHERE id IN (?, ?)", latte, milk); err != nil {
		t.Fatal(err)
	}
	res, err := db.ExecContext(ctx, `INSERT INTO erp_recipes (business_id, product_id, version, created_by) VALUES (?, ?, 1, 1)`, testutil.BusinessID, latte)
	if err != nil {
		t.Fatal(err)
	}
	recipeID, err := res.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	if _, err := db.ExecContext(ctx, `INSERT INTO erp_recipe_lines (business_id, recipe_id, ingredient_product_id, quantity, position) VALUES (?, ?, ?, '0.250', 0)`,
		testutil.BusinessID, recipeID, milk); err != nil {
		t.Fatal(err)
	}

	orderID, err := repo.CreateOrder(ctx, testutil.BusinessID, 4101, fmt.Sprintf("RECIPE-%d", suffix), domain.OrderInput{
		SessionID: 3201, LocationID: 3001, Type: domain.OrderTypeTakeaway,
		Items: []domain.OrderItemInput{{MenuItemID: latte, Name: "latte", Quantity: 3, UnitPrice: 4}},
	})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM pos_outbox WHERE subject_type IN ('order', 'pos_order') AND subject_id = ?", orderID)
		_, _ = db.ExecContext(ctx, "DELETE FROM platform_events WHERE subject_type IN ('order', 'pos_order') AND subject_id = ?", orderID)
		for _, productID := range []int64{latte, milk} {
			_, _ = db.ExecContext(ctx, "DELETE FROM inventory_cost_layers WHERE product_id = ?", productID)
			_, _ = db.ExecContext(ctx, "DELETE FROM stock_ledger WHERE product_id = ?", productID)
			_, _ = db.ExecContext(ctx, "DELETE FROM stock_levels WHERE product_id = ?", productID)
		}
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_recipe_lines WHERE recipe_id = ?", recipeID)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_recipes WHERE id = ?", recipeID)
		_, _ = db.ExecContext(ctx, "DELETE FROM pos_order_items WHERE order_id = ?", orderID)
		_, _ = db.ExecContext(ctx, "DELETE FROM pos_orders WHERE id = ?", orderID)
	})
	if err := repo.ProcessPayment(ctx, testutil.BusinessID, orderID, domain.PaymentInput{AmountPaid: 12, PaymentMethod: domain.PaymentMethodCash}); err != nil {
		t.Fatal(err)
	}
	consumer := inventory.NewModule(ctx, db).WithPOSBranchReader(locations.NewModule(ctx, db).StockBranchExists)
	dispatcher := eventbus.NewDispatcher(db, consumer).WithSources(pos.Facts(db))
	if _, err := dispatcher.DispatchBatch(ctx); err != nil {
		t.Fatal(err)
	}

	onHand := func(productID int64) float64 {
		t.Helper()
		var quantity float64
		if err := db.QueryRowContext(ctx, "SELECT COALESCE(SUM(on_hand), 0) FROM stock_levels WHERE business_id = ? AND product_id = ?", testutil.BusinessID, productID).Scan(&quantity); err != nil {
			t.Fatal(err)
		}
		return quantity
	}
	if got := onHand(milk); got != -0.75 {
		t.Fatalf("milk on hand = %v, want -0.75 (three lattes of 0.25)", got)
	}
	if got := onHand(latte); got != 0 {
		t.Fatalf("latte on hand = %v, want 0 (made from its recipe)", got)
	}
}
