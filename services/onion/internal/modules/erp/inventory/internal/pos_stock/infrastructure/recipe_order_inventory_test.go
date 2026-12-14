package infrastructure_test

import (
	"context"
	"database/sql"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/inventory/internal/pos_stock/domain"
	"github.com/voxire/onion/internal/modules/erp/inventory/internal/pos_stock/infrastructure"
	"github.com/voxire/onion/internal/modules/pos/locations"
	"github.com/voxire/onion/internal/testutil"
)

// recipeCafe is one POS branch selling from its own ERP warehouse, with the
// products and recipes a test adds, all removed when the test ends.
type recipeCafe struct {
	t        *testing.T
	db       *sql.DB
	repo     *infrastructure.Repository
	branchID int64
	products []int64
	suffix   int64
}

func newRecipeCafe(t *testing.T) *recipeCafe {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	suffix := time.Now().UnixNano()
	name := fmt.Sprintf("Recipe Cafe %d", suffix)

	whRes, err := db.ExecContext(ctx,
		`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, ?, TRUE)`,
		fixtureBusinessID, fixtureBusinessID, name)
	if err != nil {
		t.Fatal(err)
	}
	whID, err := whRes.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	locRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_locations (owner_id, business_id, warehouse_id, name, is_active) VALUES (?, ?, ?, ?, TRUE)`,
		fixtureOwnerID, fixtureBusinessID, whID, name)
	if err != nil {
		t.Fatal(err)
	}
	branchID, err := locRes.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	cafe := &recipeCafe{
		t:        t,
		db:       db,
		repo:     infrastructure.NewRepository(db).WithBranchInfoReader(locations.NewModule(ctx, db).StockBranchInfo),
		branchID: branchID,
		suffix:   suffix,
	}
	t.Cleanup(func() {
		for _, productID := range cafe.products {
			for _, q := range []string{
				"DELETE FROM inventory_cost_layers WHERE business_id IN (?, ?) AND product_id = ?",
				"DELETE FROM stock_ledger WHERE business_id IN (?, ?) AND product_id = ?",
				"DELETE FROM stock_levels WHERE business_id IN (?, ?) AND product_id = ?",
				"DELETE l FROM erp_recipe_lines l JOIN erp_recipes r ON r.id = l.recipe_id WHERE r.business_id IN (?, ?) AND r.product_id = ?",
				"DELETE FROM erp_recipes WHERE business_id IN (?, ?) AND product_id = ?",
			} {
				_, _ = db.ExecContext(ctx, q, fixtureBusinessID, testutil.OtherBusinessID, productID)
			}
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_products WHERE id = ?", productID)
		}
		_, _ = db.ExecContext(ctx, "DELETE FROM stock_locations WHERE business_id = ? AND source_table = 'erp_warehouses' AND source_id = ?", fixtureBusinessID, whID)
		_, _ = db.ExecContext(ctx, "DELETE FROM pos_locations WHERE id = ?", branchID)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_warehouses WHERE id = ?", whID)
	})
	return cafe
}

func (c *recipeCafe) product(businessID int64, name string, tracks bool) int64 {
	c.t.Helper()
	res, err := c.db.ExecContext(context.Background(),
		`INSERT INTO erp_products (owner_id, business_id, name, cost_price, track_inventory, is_active) VALUES (?, ?, ?, 1.00, ?, TRUE)`,
		businessID, businessID, fmt.Sprintf("%s-%d", name, c.suffix), tracks)
	if err != nil {
		c.t.Fatal(err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		c.t.Fatal(err)
	}
	c.products = append(c.products, id)
	return id
}

type recipeLine struct {
	ingredientID int64
	quantity     string
}

func (c *recipeCafe) recipe(businessID, productID int64, version int, lines ...recipeLine) {
	c.t.Helper()
	ctx := context.Background()
	res, err := c.db.ExecContext(ctx,
		`INSERT INTO erp_recipes (business_id, product_id, version, created_by) VALUES (?, ?, ?, 1)`,
		businessID, productID, version)
	if err != nil {
		c.t.Fatal(err)
	}
	recipeID, err := res.LastInsertId()
	if err != nil {
		c.t.Fatal(err)
	}
	for i, line := range lines {
		if _, err := c.db.ExecContext(ctx,
			`INSERT INTO erp_recipe_lines (business_id, recipe_id, ingredient_product_id, quantity, position) VALUES (?, ?, ?, ?, ?)`,
			businessID, recipeID, line.ingredientID, line.quantity, i); err != nil {
			c.t.Fatal(err)
		}
	}
}

func (c *recipeCafe) receive(productID int64, quantity float64) {
	c.t.Helper()
	if _, err := c.repo.ReceiveStock(context.Background(), domain.ReceiveStockInput{
		BusinessID: fixtureBusinessID, BranchID: c.branchID, ProductID: productID, Quantity: quantity,
	}); err != nil {
		c.t.Fatalf("ReceiveStock: %v", err)
	}
}

func (c *recipeCafe) order(orderID int64, refund bool, items ...domain.OrderInventoryItem) {
	c.t.Helper()
	if err := c.repo.ApplyRecordedOrderInventory(context.Background(), domain.RecordedOrderInventory{
		BusinessID:   fixtureBusinessID,
		SourceType:   "pos_order",
		SourceID:     orderID,
		LocationKind: "pos_branch",
		LocationID:   c.branchID,
		Channel:      "pos",
		Return:       refund,
		Items:        items,
	}); err != nil {
		c.t.Fatalf("ApplyRecordedOrderInventory(refund=%v): %v", refund, err)
	}
}

func (c *recipeCafe) onHand(productID int64) float64 {
	c.t.Helper()
	item, err := c.repo.GetInventoryItem(context.Background(), fixtureBusinessID, c.branchID, productID)
	if err != nil {
		c.t.Fatalf("GetInventoryItem(%d): %v", productID, err)
	}
	return item.Quantity
}

func (c *recipeCafe) ledgerRows(productID int64) int {
	c.t.Helper()
	var n int
	if err := c.db.QueryRowContext(context.Background(),
		`SELECT COUNT(*) FROM stock_ledger WHERE product_id = ?`, productID).Scan(&n); err != nil {
		c.t.Fatal(err)
	}
	return n
}

func (c *recipeCafe) expect(productID int64, want float64, label string) {
	c.t.Helper()
	if got := c.onHand(productID); got != want {
		c.t.Fatalf("%s on hand = %v, want %v", label, got, want)
	}
}

func TestRecipeSaleTakesIngredientsOutAndRefundPutsThemBack(t *testing.T) {
	cafe := newRecipeCafe(t)
	latte := cafe.product(fixtureBusinessID, "latte", true)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	beans := cafe.product(fixtureBusinessID, "beans", true)
	cup := cafe.product(fixtureBusinessID, "cup", false)
	cafe.receive(latte, 3)
	cafe.receive(milk, 10)
	cafe.receive(beans, 5)
	// Version 1 is replaced by version 2; only the current one is used.
	cafe.recipe(fixtureBusinessID, latte, 1, recipeLine{milk, "0.200"}, recipeLine{beans, "0.018"})
	cafe.recipe(fixtureBusinessID, latte, 2, recipeLine{milk, "0.250"}, recipeLine{beans, "0.018"}, recipeLine{cup, "1.000"})

	orderID := cafe.suffix % 1_000_000_000
	// Two lattes and a glass of milk on one order: the milk comes out once.
	cafe.order(orderID, false,
		domain.OrderInventoryItem{ProductID: latte, Quantity: 2},
		domain.OrderInventoryItem{ProductID: milk, Quantity: 1})

	cafe.expect(milk, 8.5, "milk")
	cafe.expect(beans, 4.964, "beans")
	cafe.expect(latte, 3, "latte (made from its recipe, not taken out itself)")
	if n := cafe.ledgerRows(cup); n != 0 {
		t.Fatalf("untracked cup has %d ledger rows, want 0", n)
	}
	var milkSales int
	if err := cafe.db.QueryRow(`SELECT COUNT(*) FROM stock_ledger WHERE business_id = ? AND product_id = ? AND entry_type = 'sale' AND reference_id = ?`,
		fixtureBusinessID, milk, orderID).Scan(&milkSales); err != nil {
		t.Fatal(err)
	}
	if milkSales != 1 {
		t.Fatalf("milk sale rows = %d, want 1", milkSales)
	}

	// The recipe changes before the refund; the refund still returns exactly
	// what the sale took.
	cafe.recipe(fixtureBusinessID, latte, 3, recipeLine{milk, "0.400"})
	cafe.order(orderID, true,
		domain.OrderInventoryItem{ProductID: latte, Quantity: 2},
		domain.OrderInventoryItem{ProductID: milk, Quantity: 1})

	cafe.expect(milk, 10, "milk after refund")
	cafe.expect(beans, 5, "beans after refund")
	cafe.expect(latte, 3, "latte after refund")
}

func TestRecipeSaleRedeliveredAfterARecipeEditTakesNothingMore(t *testing.T) {
	cafe := newRecipeCafe(t)
	latte := cafe.product(fixtureBusinessID, "latte", true)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	beans := cafe.product(fixtureBusinessID, "beans", true)
	cafe.receive(milk, 10)
	cafe.receive(beans, 5)
	cafe.recipe(fixtureBusinessID, latte, 1, recipeLine{milk, "0.250"})

	orderID := cafe.suffix % 1_000_000_000
	latteSold := domain.OrderInventoryItem{ProductID: latte, Quantity: 1}
	cafe.order(orderID, false, latteSold)
	cafe.expect(milk, 9.75, "milk")

	// The paid-order fact is delivered again after the recipe gained beans,
	// as after a crash between the inventory commit and marking the event
	// dispatched. The sale already happened: nothing more comes out.
	cafe.recipe(fixtureBusinessID, latte, 2, recipeLine{milk, "0.250"}, recipeLine{beans, "0.018"})
	cafe.order(orderID, false, latteSold)

	cafe.expect(milk, 9.75, "milk after redelivery")
	cafe.expect(beans, 5, "beans after redelivery")
	if n := cafe.ledgerRows(beans); n != 1 {
		t.Fatalf("beans ledger rows = %d, want 1 (the receipt only)", n)
	}
}

func TestRecipeSaleUsesOnlyItsOwnBusinessRecipes(t *testing.T) {
	cafe := newRecipeCafe(t)
	tea := cafe.product(fixtureBusinessID, "tea", true)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	mocha := cafe.product(fixtureBusinessID, "mocha", true)
	foreignCocoa := cafe.product(testutil.OtherBusinessID, "cocoa", true)
	cafe.receive(tea, 5)
	cafe.receive(milk, 10)
	cafe.receive(mocha, 2)
	// Rows the API would refuse, written straight to the tables: another
	// business's recipe for this business's tea, and a recipe of this business
	// that names another business's product.
	cafe.recipe(testutil.OtherBusinessID, tea, 1, recipeLine{milk, "1.000"})
	cafe.recipe(fixtureBusinessID, mocha, 1, recipeLine{foreignCocoa, "0.050"}, recipeLine{milk, "0.200"})

	cafe.order(cafe.suffix%1_000_000_000, false,
		domain.OrderInventoryItem{ProductID: tea, Quantity: 1},
		domain.OrderInventoryItem{ProductID: mocha, Quantity: 1})

	cafe.expect(tea, 4, "tea (another business's recipe ignored)")
	cafe.expect(milk, 9.8, "milk (only the mocha's own line)")
	cafe.expect(mocha, 2, "mocha")
	if n := cafe.ledgerRows(foreignCocoa); n != 0 {
		t.Fatalf("another business's cocoa has %d ledger rows, want 0", n)
	}
}

func TestRecipeSaleSkipsADeletedIngredient(t *testing.T) {
	cafe := newRecipeCafe(t)
	latte := cafe.product(fixtureBusinessID, "latte", true)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	syrup := cafe.product(fixtureBusinessID, "syrup", true)
	tonic := cafe.product(fixtureBusinessID, "tonic", true)
	gone := cafe.product(fixtureBusinessID, "gone", true)
	cafe.receive(latte, 3)
	cafe.receive(milk, 10)
	cafe.receive(tonic, 4)
	cafe.recipe(fixtureBusinessID, latte, 1, recipeLine{milk, "0.250"}, recipeLine{syrup, "0.020"})
	// Every ingredient of the tonic is deleted: it still is not taken out itself.
	cafe.recipe(fixtureBusinessID, tonic, 1, recipeLine{gone, "1.000"})
	for _, id := range []int64{syrup, gone} {
		if _, err := cafe.db.Exec("DELETE FROM erp_products WHERE business_id = ? AND id = ?", fixtureBusinessID, id); err != nil {
			t.Fatal(err)
		}
	}

	cafe.order(cafe.suffix%1_000_000_000, false,
		domain.OrderInventoryItem{ProductID: latte, Quantity: 1},
		domain.OrderInventoryItem{ProductID: tonic, Quantity: 1})

	cafe.expect(milk, 9.75, "milk")
	cafe.expect(latte, 3, "latte")
	cafe.expect(tonic, 4, "tonic")
	for _, id := range []int64{syrup, gone} {
		if n := cafe.ledgerRows(id); n != 0 {
			t.Fatalf("deleted ingredient %d has %d ledger rows, want 0", id, n)
		}
	}
}
