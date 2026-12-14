package infrastructure_test

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/recipes/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/recipes/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

type recipeFixture struct {
	db  *sql.DB
	ctx context.Context
}

func newRecipeFixture(t *testing.T) recipeFixture {
	t.Helper()
	return recipeFixture{db: testutil.OpenDB(t), ctx: context.Background()}
}

func (f recipeFixture) product(t *testing.T, businessID int64, name, unit string, tracks bool) int64 {
	t.Helper()
	result, err := f.db.ExecContext(f.ctx, `
		INSERT INTO erp_products (owner_id, business_id, name, unit, track_inventory)
		VALUES (?, ?, ?, ?, ?)`, businessID, businessID, fmt.Sprintf("%s %d", name, time.Now().UnixNano()), unit, tracks)
	if err != nil {
		t.Fatal(err)
	}
	id, err := result.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_, _ = f.db.ExecContext(f.ctx, `
			DELETE l FROM erp_recipe_lines l JOIN erp_recipes r ON r.id = l.recipe_id
			WHERE r.business_id = ? AND r.product_id = ?`, businessID, id)
		_, _ = f.db.ExecContext(f.ctx, "DELETE FROM erp_recipes WHERE business_id = ? AND product_id = ?", businessID, id)
		_, _ = f.db.ExecContext(f.ctx, "DELETE FROM erp_products WHERE id = ?", id)
	})
	return id
}

func TestRecipeSaveKeepsEveryVersionAndReadsTheCurrentOne(t *testing.T) {
	f := newRecipeFixture(t)
	repo := infrastructure.NewRepository(f.db)
	business := testutil.BusinessID
	latte := f.product(t, business, "Latte", "cup", false)
	milk := f.product(t, business, "Milk", "l", true)
	coffee := f.product(t, business, "Coffee beans", "kg", true)

	empty, err := repo.Get(f.ctx, business, latte)
	if err != nil {
		t.Fatalf("Get before any save: %v", err)
	}
	if empty.Version != 0 || len(empty.Lines) != 0 || empty.UpdatedAt != nil {
		t.Fatalf("no recipe yet = %+v, want version 0 and no lines", empty)
	}

	first, err := repo.Save(f.ctx, domain.SaveInput{BusinessID: business, ProductID: latte, UserID: 7, Lines: []domain.SaveLine{
		{IngredientProductID: milk, Quantity: 200},
		{IngredientProductID: coffee, Quantity: 18},
	}})
	if err != nil {
		t.Fatalf("first save: %v", err)
	}
	if first.Version != 1 || len(first.Lines) != 2 || first.UpdatedAt == nil {
		t.Fatalf("first save = %+v, want version 1 with two lines", first)
	}
	if first.Lines[0].IngredientProductID != milk || first.Lines[0].Quantity != 200 ||
		first.Lines[0].IngredientUnit != "l" || !first.Lines[0].IngredientTracksInventory {
		t.Fatalf("first line = %+v, want 0.200 l of tracked milk first", first.Lines[0])
	}

	second, err := repo.Save(f.ctx, domain.SaveInput{BusinessID: business, ProductID: latte, UserID: 8, BaseVersion: 1, Lines: []domain.SaveLine{
		{IngredientProductID: coffee, Quantity: 20},
	}})
	if err != nil {
		t.Fatalf("second save: %v", err)
	}
	if second.Version != 2 || len(second.Lines) != 1 || second.Lines[0].Quantity != 20 {
		t.Fatalf("second save = %+v, want version 2 with 0.020 kg coffee only", second)
	}

	var versions, lines int
	if err := f.db.QueryRowContext(f.ctx, `
		SELECT COUNT(DISTINCT r.id), COUNT(l.id) FROM erp_recipes r
		LEFT JOIN erp_recipe_lines l ON l.recipe_id = r.id
		WHERE r.business_id = ? AND r.product_id = ?`, business, latte).Scan(&versions, &lines); err != nil {
		t.Fatal(err)
	}
	if versions != 2 || lines != 3 {
		t.Fatalf("stored %d versions with %d lines, want 2 and 3: an earlier version was changed", versions, lines)
	}

	removed, err := repo.Save(f.ctx, domain.SaveInput{BusinessID: business, ProductID: latte, UserID: 7, BaseVersion: 2})
	if err != nil {
		t.Fatalf("remove: %v", err)
	}
	if removed.Version != 3 || len(removed.Lines) != 0 {
		t.Fatalf("removed = %+v, want version 3 with no lines", removed)
	}
}

func TestRecipeSaveRefusesAStaleVersion(t *testing.T) {
	f := newRecipeFixture(t)
	repo := infrastructure.NewRepository(f.db)
	business := testutil.BusinessID
	latte := f.product(t, business, "Latte", "cup", false)
	milk := f.product(t, business, "Milk", "l", true)
	line := []domain.SaveLine{{IngredientProductID: milk, Quantity: 200}}

	if _, err := repo.Save(f.ctx, domain.SaveInput{BusinessID: business, ProductID: latte, UserID: 7, Lines: line}); err != nil {
		t.Fatal(err)
	}
	if _, err := repo.Save(f.ctx, domain.SaveInput{BusinessID: business, ProductID: latte, UserID: 8, BaseVersion: 0, Lines: line}); !errors.Is(err, domain.ErrVersionConflict) {
		t.Fatalf("save from version 0 after version 1 = %v, want a conflict", err)
	}
}

func TestRecipesStayOneLevelDeep(t *testing.T) {
	f := newRecipeFixture(t)
	repo := infrastructure.NewRepository(f.db)
	business := testutil.BusinessID
	latte := f.product(t, business, "Latte", "cup", false)
	shot := f.product(t, business, "Espresso shot", "shot", true)
	coffee := f.product(t, business, "Coffee beans", "kg", true)

	if _, err := repo.Save(f.ctx, domain.SaveInput{
		BusinessID: business, ProductID: latte, UserID: 7,
		Lines: []domain.SaveLine{{IngredientProductID: shot, Quantity: 2000}},
	}); err != nil {
		t.Fatal(err)
	}
	_, err := repo.Save(f.ctx, domain.SaveInput{
		BusinessID: business, ProductID: shot, UserID: 7,
		Lines: []domain.SaveLine{{IngredientProductID: coffee, Quantity: 9}},
	})
	if !errors.Is(err, domain.ErrUsedAsIngredient) {
		t.Fatalf("recipe on an ingredient = %v, want ErrUsedAsIngredient", err)
	}

	cortado := f.product(t, business, "Cortado", "cup", false)
	_, err = repo.Save(f.ctx, domain.SaveInput{
		BusinessID: business, ProductID: cortado, UserID: 7,
		Lines: []domain.SaveLine{{IngredientProductID: latte, Quantity: 1000}},
	})
	if !errors.Is(err, domain.ErrIngredientHasRecipe) {
		t.Fatalf("recipe using a product with a recipe = %v, want ErrIngredientHasRecipe", err)
	}

	// Once the latte's recipe is removed, the shot is free to get its own.
	if _, err := repo.Save(f.ctx, domain.SaveInput{BusinessID: business, ProductID: latte, UserID: 7, BaseVersion: 1}); err != nil {
		t.Fatal(err)
	}
	if _, err := repo.Save(f.ctx, domain.SaveInput{
		BusinessID: business, ProductID: shot, UserID: 7,
		Lines: []domain.SaveLine{{IngredientProductID: coffee, Quantity: 9}},
	}); err != nil {
		t.Fatalf("recipe on a former ingredient: %v", err)
	}
}

func TestRecipesAreScopedToTheirBusiness(t *testing.T) {
	f := newRecipeFixture(t)
	repo := infrastructure.NewRepository(f.db)
	mine, other := testutil.BusinessID, testutil.OtherBusinessID
	latte := f.product(t, mine, "Latte", "cup", false)
	milk := f.product(t, mine, "Milk", "l", true)
	foreignMilk := f.product(t, other, "Milk", "l", true)
	foreignLatte := f.product(t, other, "Latte", "cup", false)

	if _, err := repo.Save(f.ctx, domain.SaveInput{
		BusinessID: mine, ProductID: latte, UserID: 7,
		Lines: []domain.SaveLine{{IngredientProductID: milk, Quantity: 200}},
	}); err != nil {
		t.Fatal(err)
	}

	if _, err := repo.Get(f.ctx, other, latte); !errors.Is(err, domain.ErrProductNotFound) {
		t.Fatalf("other business reading my recipe = %v, want product not found", err)
	}
	if _, err := repo.Save(f.ctx, domain.SaveInput{
		BusinessID: other, ProductID: latte, UserID: 9, BaseVersion: 1,
		Lines: []domain.SaveLine{{IngredientProductID: foreignMilk, Quantity: 1}},
	}); !errors.Is(err, domain.ErrProductNotFound) {
		t.Fatalf("other business saving my recipe = %v, want product not found", err)
	}
	if _, err := repo.Save(f.ctx, domain.SaveInput{
		BusinessID: mine, ProductID: latte, UserID: 7, BaseVersion: 1,
		Lines: []domain.SaveLine{{IngredientProductID: foreignMilk, Quantity: 1}},
	}); !errors.Is(err, domain.ErrIngredientNotFound) {
		t.Fatalf("my recipe using another business's product = %v, want ingredient not found", err)
	}
	if _, err := repo.Save(f.ctx, domain.SaveInput{
		BusinessID: other, ProductID: foreignLatte, UserID: 9,
		Lines: []domain.SaveLine{{IngredientProductID: foreignMilk, Quantity: 300}},
	}); err != nil {
		t.Fatalf("other business's own recipe: %v", err)
	}

	got, err := repo.Get(f.ctx, mine, latte)
	if err != nil {
		t.Fatal(err)
	}
	if got.Version != 1 || len(got.Lines) != 1 || got.Lines[0].IngredientProductID != milk {
		t.Fatalf("my recipe after the other business's writes = %+v, want version 1 with my milk", got)
	}
}

func TestRecipeKeepsALineWhoseIngredientWasDeleted(t *testing.T) {
	f := newRecipeFixture(t)
	repo := infrastructure.NewRepository(f.db)
	business := testutil.BusinessID
	latte := f.product(t, business, "Latte", "cup", false)
	syrup := f.product(t, business, "Syrup", "ml", true)

	if _, err := repo.Save(f.ctx, domain.SaveInput{
		BusinessID: business, ProductID: latte, UserID: 7,
		Lines: []domain.SaveLine{{IngredientProductID: syrup, Quantity: 15000}},
	}); err != nil {
		t.Fatal(err)
	}
	if _, err := f.db.ExecContext(f.ctx, "DELETE FROM erp_products WHERE id = ?", syrup); err != nil {
		t.Fatal(err)
	}
	got, err := repo.Get(f.ctx, business, latte)
	if err != nil {
		t.Fatal(err)
	}
	if len(got.Lines) != 1 || got.Lines[0].IngredientName != "" || got.Lines[0].IngredientTracksInventory {
		t.Fatalf("lines = %+v, want the deleted syrup kept with no name and not tracked", got.Lines)
	}
}
