package recipe_test

import (
	"context"
	"errors"
	"fmt"
	"reflect"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/internal/recipe"
	"github.com/voxire/onion/internal/testutil"
)

func TestExpandReadsOnlyTheBusinessesOwnRecipesAndIngredients(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	suffix := time.Now().UnixNano()
	var products []int64
	product := func(businessID int64, name string) int64 {
		res, err := db.ExecContext(ctx,
			`INSERT INTO erp_products (owner_id, business_id, name, track_inventory, is_active) VALUES (?, ?, ?, TRUE, TRUE)`,
			businessID, businessID, fmt.Sprintf("%s-%d", name, suffix))
		if err != nil {
			t.Fatal(err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		products = append(products, id)
		return id
	}
	recipeOf := func(businessID, productID int64, version int, lines map[int64]string) {
		res, err := db.ExecContext(ctx,
			`INSERT INTO erp_recipes (business_id, product_id, version, created_by) VALUES (?, ?, ?, 1)`,
			businessID, productID, version)
		if err != nil {
			t.Fatal(err)
		}
		recipeID, err := res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		position := 0
		for ingredientID, quantity := range lines {
			if _, err := db.ExecContext(ctx,
				`INSERT INTO erp_recipe_lines (business_id, recipe_id, ingredient_product_id, quantity, position) VALUES (?, ?, ?, ?, ?)`,
				businessID, recipeID, ingredientID, quantity, position); err != nil {
				t.Fatal(err)
			}
			position++
		}
	}
	t.Cleanup(func() {
		for _, id := range products {
			_, _ = db.ExecContext(ctx, "DELETE l FROM erp_recipe_lines l JOIN erp_recipes r ON r.id = l.recipe_id WHERE r.product_id = ?", id)
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_recipes WHERE product_id = ?", id)
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_products WHERE id = ?", id)
		}
	})

	mocha := product(testutil.BusinessID, "mocha")
	milk := product(testutil.BusinessID, "milk")
	tea := product(testutil.BusinessID, "tea")
	foreignCocoa := product(testutil.OtherBusinessID, "cocoa")
	// Rows the API refuses, written straight to the tables.
	recipeOf(testutil.BusinessID, mocha, 1, map[int64]string{milk: "0.200", foreignCocoa: "0.050"})
	recipeOf(testutil.OtherBusinessID, tea, 1, map[int64]string{milk: "1.000"})

	got, err := recipe.Expand(ctx, db, testutil.BusinessID, []recipe.Item{
		{ProductID: mocha, Quantity: 3000},
		{ProductID: tea, Quantity: 1000},
	})
	if err != nil {
		t.Fatalf("Expand: %v", err)
	}
	// Three mochas take 0.6 of milk and none of the other business's cocoa;
	// the tea has no recipe of this business, so it is taken out itself.
	want := []recipe.Item{{ProductID: milk, Quantity: 600}, {ProductID: tea, Quantity: 1000}}
	if tea < milk {
		want[0], want[1] = want[1], want[0]
	}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("Expand = %+v, want %+v (milk %d, tea %d, foreign cocoa %d)", got, want, milk, tea, foreignCocoa)
	}
}

func TestExpandRefusesADeductionPastTheStockColumn(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	suffix := time.Now().UnixNano()
	res, err := db.ExecContext(ctx,
		`INSERT INTO erp_products (owner_id, business_id, name, track_inventory, is_active) VALUES (?, ?, ?, TRUE, TRUE)`,
		testutil.BusinessID, testutil.BusinessID, fmt.Sprintf("bulk-%d", suffix))
	if err != nil {
		t.Fatal(err)
	}
	productID, err := res.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	res, err = db.ExecContext(ctx,
		`INSERT INTO erp_products (owner_id, business_id, name, track_inventory, is_active) VALUES (?, ?, ?, TRUE, TRUE)`,
		testutil.BusinessID, testutil.BusinessID, fmt.Sprintf("bulk-flour-%d", suffix))
	if err != nil {
		t.Fatal(err)
	}
	ingredientID, err := res.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	res, err = db.ExecContext(ctx, `INSERT INTO erp_recipes (business_id, product_id, version, created_by) VALUES (?, ?, 1, 1)`, testutil.BusinessID, productID)
	if err != nil {
		t.Fatal(err)
	}
	recipeID, err := res.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_recipe_lines WHERE recipe_id = ?", recipeID)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_recipes WHERE id = ?", recipeID)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_products WHERE id IN (?, ?)", productID, ingredientID)
	})
	if _, err := db.ExecContext(ctx,
		`INSERT INTO erp_recipe_lines (business_id, recipe_id, ingredient_product_id, quantity, position) VALUES (?, ?, ?, '99999999999.999', 0)`,
		testutil.BusinessID, recipeID, ingredientID); err != nil {
		t.Fatal(err)
	}
	// One unit fits the column; two do not.
	if _, err := recipe.Expand(ctx, db, testutil.BusinessID, []recipe.Item{{ProductID: productID, Quantity: 1000}}); err != nil {
		t.Fatalf("Expand of one unit: %v", err)
	}
	if _, err := recipe.Expand(ctx, db, testutil.BusinessID, []recipe.Item{{ProductID: productID, Quantity: 2000}}); !errors.Is(err, recipe.ErrQuantityTooLarge) {
		t.Fatalf("Expand of two units = %v, want ErrQuantityTooLarge", err)
	}
}

func TestExpandRefusesATotalPastTheStockColumn(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	suffix := time.Now().UnixNano()
	var products, recipes []int64
	t.Cleanup(func() {
		for _, id := range recipes {
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_recipe_lines WHERE recipe_id = ?", id)
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_recipes WHERE id = ?", id)
		}
		for _, id := range products {
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_products WHERE id = ?", id)
		}
	})
	product := func(name string) int64 {
		res, err := db.ExecContext(ctx,
			`INSERT INTO erp_products (owner_id, business_id, name, track_inventory, is_active) VALUES (?, ?, ?, TRUE, TRUE)`,
			testutil.BusinessID, testutil.BusinessID, fmt.Sprintf("%s-%d", name, suffix))
		if err != nil {
			t.Fatal(err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		products = append(products, id)
		return id
	}
	madeOf := func(productID, ingredientID int64, quantity string) {
		res, err := db.ExecContext(ctx, `INSERT INTO erp_recipes (business_id, product_id, version, created_by) VALUES (?, ?, 1, 1)`, testutil.BusinessID, productID)
		if err != nil {
			t.Fatal(err)
		}
		recipeID, err := res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		recipes = append(recipes, recipeID)
		if _, err := db.ExecContext(ctx,
			`INSERT INTO erp_recipe_lines (business_id, recipe_id, ingredient_product_id, quantity, position) VALUES (?, ?, ?, ?, 0)`,
			testutil.BusinessID, recipeID, ingredientID, quantity); err != nil {
			t.Fatal(err)
		}
	}
	flour := product("total-flour")
	bread := product("total-bread")
	cake := product("total-cake")
	madeOf(bread, flour, "60000000000.000")
	madeOf(cake, flour, "60000000000.000")
	const sixtyBillion = recipe.Quantity(60_000_000_000_000)

	for _, tc := range []struct {
		name  string
		items []recipe.Item
	}{
		{"two recipes sharing an ingredient", []recipe.Item{{ProductID: bread, Quantity: 1000}, {ProductID: cake, Quantity: 1000}}},
		{"an ingredient sold directly and through a recipe", []recipe.Item{{ProductID: flour, Quantity: sixtyBillion}, {ProductID: bread, Quantity: 1000}}},
		{"the same product on two lines", []recipe.Item{{ProductID: flour, Quantity: sixtyBillion}, {ProductID: flour, Quantity: sixtyBillion}}},
	} {
		if _, err := recipe.Expand(ctx, db, testutil.BusinessID, tc.items); !errors.Is(err, recipe.ErrQuantityTooLarge) {
			t.Errorf("%s: Expand = %v, want ErrQuantityTooLarge", tc.name, err)
		}
	}
	// Each alone fits.
	if _, err := recipe.Expand(ctx, db, testutil.BusinessID, []recipe.Item{{ProductID: bread, Quantity: 1000}}); err != nil {
		t.Fatalf("Expand of one bread: %v", err)
	}
}
