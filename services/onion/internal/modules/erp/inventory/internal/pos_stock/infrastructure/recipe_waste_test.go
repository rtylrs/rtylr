package infrastructure_test

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/inventory/internal/pos_stock/domain"
	"github.com/voxire/onion/internal/testutil"
)

func (c *recipeCafe) waste(productID int64, quantity float64) (int64, error) {
	c.t.Helper()
	return c.repo.RecordWaste(context.Background(), domain.WasteStockInput{
		BusinessID: fixtureBusinessID, BranchID: c.branchID, ProductID: productID, Quantity: quantity,
	})
}

func TestRecipeWasteTakesIngredientsOut(t *testing.T) {
	cafe := newRecipeCafe(t)
	latte := cafe.product(fixtureBusinessID, "latte", true)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	beans := cafe.product(fixtureBusinessID, "beans", true)
	cup := cafe.product(fixtureBusinessID, "cup", false)
	cafe.receive(latte, 3)
	cafe.receive(milk, 10)
	cafe.receive(beans, 5)
	cafe.recipe(fixtureBusinessID, latte, 1, recipeLine{milk, "0.200"}, recipeLine{beans, "0.018"})
	cafe.recipe(fixtureBusinessID, latte, 2, recipeLine{milk, "0.250"}, recipeLine{beans, "0.018"}, recipeLine{cup, "1.000"})

	id, err := cafe.waste(latte, 2)
	if err != nil {
		t.Fatalf("RecordWaste: %v", err)
	}
	if id <= 0 {
		t.Fatalf("RecordWaste id = %d, want a ledger id", id)
	}
	cafe.expect(milk, 9.5, "milk")
	cafe.expect(beans, 4.964, "beans")
	cafe.expect(latte, 3, "latte (made from its recipe, not taken out itself)")
	if n := cafe.ledgerRows(cup); n != 0 {
		t.Fatalf("untracked cup has %d ledger rows, want 0", n)
	}
	var wasteRows int
	if err := cafe.db.QueryRow(`SELECT COUNT(*) FROM stock_ledger WHERE business_id = ? AND product_id IN (?, ?) AND entry_type = 'waste'`,
		fixtureBusinessID, milk, beans).Scan(&wasteRows); err != nil {
		t.Fatal(err)
	}
	if wasteRows != 2 {
		t.Fatalf("ingredient waste rows = %d, want 2", wasteRows)
	}
}

func TestRecipeWasteOfAProductThatDoesNotTrackItself(t *testing.T) {
	cafe := newRecipeCafe(t)
	// A latte is made to order: it tracks no stock of its own, its milk does.
	latte := cafe.product(fixtureBusinessID, "latte", false)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	cafe.receive(milk, 10)
	cafe.recipe(fixtureBusinessID, latte, 1, recipeLine{milk, "0.250"})

	if _, err := cafe.waste(latte, 2); err != nil {
		t.Fatalf("RecordWaste of an untracked recipe product: %v", err)
	}
	cafe.expect(milk, 9.5, "milk")
}

func TestWasteOfAnUntrackedProductWithoutARecipeIsStillRefused(t *testing.T) {
	cafe := newRecipeCafe(t)
	napkin := cafe.product(fixtureBusinessID, "napkin", false)
	if _, err := cafe.waste(napkin, 1); !errors.Is(err, domain.ErrInventoryNotFound) {
		t.Fatalf("RecordWaste of an untracked product = %v, want ErrInventoryNotFound", err)
	}
	if n := cafe.ledgerRows(napkin); n != 0 {
		t.Fatalf("untracked napkin has %d ledger rows, want 0", n)
	}
}

func TestRecipeWasteTakesOutADeactivatedIngredient(t *testing.T) {
	cafe := newRecipeCafe(t)
	latte := cafe.product(fixtureBusinessID, "latte", true)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	cafe.receive(milk, 10)
	cafe.recipe(fixtureBusinessID, latte, 1, recipeLine{milk, "0.250"})
	// Deactivated but still tracked: a sale still takes it out, so waste does too.
	if _, err := cafe.db.Exec(`UPDATE erp_products SET is_active = FALSE WHERE business_id = ? AND id = ?`, fixtureBusinessID, milk); err != nil {
		t.Fatal(err)
	}

	if _, err := cafe.waste(latte, 1); err != nil {
		t.Fatalf("RecordWaste with a deactivated ingredient: %v", err)
	}
	// The branch inventory view lists active products only, so read the ledger.
	var wasted string
	if err := cafe.db.QueryRow(`SELECT CAST(quantity_change AS CHAR) FROM stock_ledger WHERE business_id = ? AND product_id = ? AND entry_type = 'waste'`,
		fixtureBusinessID, milk).Scan(&wasted); err != nil {
		t.Fatalf("milk waste row: %v", err)
	}
	if wasted != "-0.250" {
		t.Fatalf("milk waste = %s, want -0.250", wasted)
	}
}

func TestRecipeWasteIsAllOrNothing(t *testing.T) {
	cafe := newRecipeCafe(t)
	latte := cafe.product(fixtureBusinessID, "latte", true)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	beans := cafe.product(fixtureBusinessID, "beans", true)
	cafe.receive(latte, 3)
	cafe.receive(milk, 10)
	cafe.receive(beans, 0.01)
	cafe.recipe(fixtureBusinessID, latte, 1, recipeLine{milk, "0.250"}, recipeLine{beans, "0.018"})

	if _, err := cafe.waste(latte, 1); !errors.Is(err, domain.ErrInsufficientStock) {
		t.Fatalf("RecordWaste with too few beans = %v, want ErrInsufficientStock", err)
	}
	cafe.expect(milk, 10, "milk after a refused waste")
	cafe.expect(beans, 0.01, "beans after a refused waste")
	cafe.expect(latte, 3, "latte after a refused waste")
}

func TestRecipeWasteWithoutARecipeIsUnchanged(t *testing.T) {
	cafe := newRecipeCafe(t)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	cafe.receive(milk, 10)
	// An empty current version means the recipe was removed.
	cafe.recipe(fixtureBusinessID, milk, 1)

	if _, err := cafe.waste(milk, 1.5); err != nil {
		t.Fatalf("RecordWaste: %v", err)
	}
	cafe.expect(milk, 8.5, "milk")
}

func TestRecipeWasteUsesOnlyItsOwnBusiness(t *testing.T) {
	cafe := newRecipeCafe(t)
	tea := cafe.product(fixtureBusinessID, "tea", true)
	milk := cafe.product(fixtureBusinessID, "milk", true)
	mocha := cafe.product(fixtureBusinessID, "mocha", true)
	foreignCocoa := cafe.product(testutil.OtherBusinessID, "cocoa", true)
	cafe.receive(tea, 5)
	cafe.receive(milk, 10)
	cafe.receive(mocha, 2)
	cafe.recipe(testutil.OtherBusinessID, tea, 1, recipeLine{milk, "1.000"})
	cafe.recipe(fixtureBusinessID, mocha, 1, recipeLine{foreignCocoa, "0.050"}, recipeLine{milk, "0.200"})

	if _, err := cafe.waste(tea, 1); err != nil {
		t.Fatalf("RecordWaste tea: %v", err)
	}
	if _, err := cafe.waste(mocha, 1); err != nil {
		t.Fatalf("RecordWaste mocha: %v", err)
	}
	cafe.expect(tea, 4, "tea (another business's recipe ignored)")
	cafe.expect(milk, 9.8, "milk (only the mocha's own line)")
	cafe.expect(mocha, 2, "mocha")
	if n := cafe.ledgerRows(foreignCocoa); n != 0 {
		t.Fatalf("another business's cocoa has %d ledger rows, want 0", n)
	}

	// Another business cannot waste this business's mocha at all.
	_, err := cafe.repo.RecordWaste(context.Background(), domain.WasteStockInput{
		BusinessID: testutil.OtherBusinessID, BranchID: cafe.branchID, ProductID: mocha, Quantity: 1,
	})
	if err == nil {
		t.Fatal("another business wasted this business's product")
	}
	cafe.expect(milk, 9.8, "milk after another business's attempt")
}
