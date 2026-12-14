package recipe

import (
	"context"
	"database/sql"
	"fmt"
	"sort"
	"strings"
)

// Item is a product and a quantity taken out of stock.
type Item struct {
	ProductID int64
	Quantity  Quantity
}

// Querier is the part of a *sql.DB or *sql.Tx this package reads with.
type Querier interface {
	QueryContext(ctx context.Context, query string, args ...any) (*sql.Rows, error)
}

// Expand replaces every product that has a current recipe with its
// ingredients and adds up repeated products, so a latte and a cappuccino in
// one order take their milk out in one movement. Products without a recipe,
// or whose current version has no lines, are kept as they are. An ingredient
// whose product was deleted is left out, and its recipe product still is not
// taken out itself. The result is sorted by product id, the order stock rows
// are locked in.
func Expand(ctx context.Context, db Querier, businessID int64, items []Item) ([]Item, error) {
	ids := make([]int64, 0, len(items))
	seen := make(map[int64]bool, len(items))
	for _, item := range items {
		if !seen[item.ProductID] {
			seen[item.ProductID] = true
			ids = append(ids, item.ProductID)
		}
	}
	lines, err := currentLines(ctx, db, businessID, ids)
	if err != nil {
		return nil, err
	}

	totals := make(map[int64]Quantity, len(items))
	for _, item := range items {
		ingredients, hasRecipe := lines[item.ProductID]
		if !hasRecipe {
			if err := add(totals, item.ProductID, item.Quantity); err != nil {
				return nil, err
			}
			continue
		}
		for _, line := range ingredients {
			used, err := line.Quantity.Times(item.Quantity)
			if err != nil {
				return nil, err
			}
			if err := add(totals, line.ProductID, used); err != nil {
				return nil, err
			}
		}
	}
	out := make([]Item, 0, len(totals))
	for productID, quantity := range totals {
		if quantity != 0 {
			out = append(out, Item{ProductID: productID, Quantity: quantity})
		}
	}
	sort.Slice(out, func(i, j int) bool { return out[i].ProductID < out[j].ProductID })
	return out, nil
}

// add puts quantity on productID's running total, refusing a total the stock
// columns cannot hold. Each addend is already within MaxQuantity, so the sum
// cannot overflow before it is checked.
func add(totals map[int64]Quantity, productID int64, quantity Quantity) error {
	total := totals[productID] + quantity
	if total > MaxQuantity || total < -MaxQuantity {
		return fmt.Errorf("product %d totals %s: %w", productID, total, ErrQuantityTooLarge)
	}
	totals[productID] = total
	return nil
}

// currentLines returns the ingredient lines of each product's highest recipe
// version. A product whose current version has no lines is absent; one whose
// ingredients were all deleted is present with no lines.
func currentLines(ctx context.Context, db Querier, businessID int64, productIDs []int64) (map[int64][]Item, error) {
	result := map[int64][]Item{}
	if len(productIDs) == 0 {
		return result, nil
	}
	placeholders := strings.TrimSuffix(strings.Repeat("?,", len(productIDs)), ",")
	args := make([]any, 0, len(productIDs)+1)
	args = append(args, businessID)
	for _, id := range productIDs {
		args = append(args, id)
	}
	rows, err := db.QueryContext(ctx, `
		SELECT r.product_id, ingredient.id, l.quantity
		FROM erp_recipes r
		JOIN erp_recipe_lines l ON l.business_id = r.business_id AND l.recipe_id = r.id
		LEFT JOIN erp_products ingredient
		  ON ingredient.business_id = l.business_id AND ingredient.id = l.ingredient_product_id
		WHERE r.business_id = ? AND r.product_id IN (`+placeholders+`)
		  AND r.version = (
		    SELECT MAX(latest.version) FROM erp_recipes latest
		    WHERE latest.business_id = r.business_id AND latest.product_id = r.product_id
		  )
		ORDER BY r.product_id, l.position`, args...)
	if err != nil {
		return nil, fmt.Errorf("read current recipes: %w", err)
	}
	defer rows.Close()
	for rows.Next() {
		var productID int64
		var ingredientID sql.NullInt64
		var quantityText string
		if err := rows.Scan(&productID, &ingredientID, &quantityText); err != nil {
			return nil, fmt.Errorf("scan recipe line: %w", err)
		}
		if !ingredientID.Valid {
			if _, ok := result[productID]; !ok {
				result[productID] = []Item{}
			}
			continue
		}
		quantity, err := ParseQuantity(quantityText)
		if err != nil {
			return nil, fmt.Errorf("parse recipe quantity %q: %w", quantityText, err)
		}
		result[productID] = append(result[productID], Item{ProductID: ingredientID.Int64, Quantity: quantity})
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("iterate recipe lines: %w", err)
	}
	return result, nil
}
