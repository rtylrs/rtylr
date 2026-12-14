package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"strings"

	"github.com/voxire/onion/internal/modules/erp/internal/recipe"
	"github.com/voxire/onion/internal/modules/erp/recipes/internal/domain"
)

type Repository struct {
	db *sql.DB
}

func NewRepository(db *sql.DB) *Repository {
	return &Repository{db: db}
}

type querier interface {
	QueryContext(ctx context.Context, query string, args ...any) (*sql.Rows, error)
	QueryRowContext(ctx context.Context, query string, args ...any) *sql.Row
}

// latestVersionClause limits erp_recipes alias r to each product's current
// version.
const latestVersionClause = `r.version = (
	SELECT MAX(latest.version) FROM erp_recipes latest
	WHERE latest.business_id = r.business_id AND latest.product_id = r.product_id
)`

func (r *Repository) Get(ctx context.Context, businessID, productID int64) (domain.Recipe, error) {
	var exists int64
	err := r.db.QueryRowContext(ctx,
		"SELECT id FROM erp_products WHERE business_id = ? AND id = ?", businessID, productID,
	).Scan(&exists)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.Recipe{}, domain.ErrProductNotFound
	}
	if err != nil {
		return domain.Recipe{}, fmt.Errorf("read recipe product: %w", err)
	}
	return readCurrent(ctx, r.db, businessID, productID)
}

func readCurrent(ctx context.Context, db querier, businessID, productID int64) (domain.Recipe, error) {
	out := domain.Recipe{ProductID: productID, Lines: []domain.Line{}}
	var recipeID int64
	var createdAt sql.NullTime
	err := db.QueryRowContext(ctx, `
		SELECT id, version, created_at FROM erp_recipes
		WHERE business_id = ? AND product_id = ?
		ORDER BY version DESC LIMIT 1`, businessID, productID,
	).Scan(&recipeID, &out.Version, &createdAt)
	if errors.Is(err, sql.ErrNoRows) {
		return out, nil
	}
	if err != nil {
		return domain.Recipe{}, fmt.Errorf("read current recipe: %w", err)
	}
	if createdAt.Valid {
		at := createdAt.Time
		out.UpdatedAt = &at
	}

	// A LEFT JOIN keeps a line whose ingredient was since deleted, so the
	// editor shows it instead of dropping it silently on the next save.
	rows, err := db.QueryContext(ctx, `
		SELECT l.ingredient_product_id, COALESCE(p.name, ''), COALESCE(p.unit, ''),
		       COALESCE(p.track_inventory, FALSE), l.quantity
		FROM erp_recipe_lines l
		LEFT JOIN erp_products p ON p.business_id = l.business_id AND p.id = l.ingredient_product_id
		WHERE l.business_id = ? AND l.recipe_id = ?
		ORDER BY l.position`, businessID, recipeID)
	if err != nil {
		return domain.Recipe{}, fmt.Errorf("read recipe lines: %w", err)
	}
	defer rows.Close()
	for rows.Next() {
		var line domain.Line
		var quantityText string
		if err := rows.Scan(&line.IngredientProductID, &line.IngredientName, &line.IngredientUnit,
			&line.IngredientTracksInventory, &quantityText); err != nil {
			return domain.Recipe{}, fmt.Errorf("scan recipe line: %w", err)
		}
		if line.Quantity, err = recipe.ParseQuantity(quantityText); err != nil {
			return domain.Recipe{}, fmt.Errorf("parse recipe quantity %q: %w", quantityText, err)
		}
		out.Lines = append(out.Lines, line)
	}
	if err := rows.Err(); err != nil {
		return domain.Recipe{}, fmt.Errorf("iterate recipe lines: %w", err)
	}
	return out, nil
}

// Save adds a version to the product's recipe. The product and its
// ingredients are locked first, so two saves that could together nest one
// recipe inside another run one after the other.
func (r *Repository) Save(ctx context.Context, input domain.SaveInput) (out domain.Recipe, err error) {
	tx, err := r.db.BeginTx(ctx, nil)
	if err != nil {
		return domain.Recipe{}, err
	}
	defer func() {
		if err != nil {
			_ = tx.Rollback()
		}
	}()

	ingredientIDs := make([]int64, 0, len(input.Lines))
	for _, line := range input.Lines {
		ingredientIDs = append(ingredientIDs, line.IngredientProductID)
	}
	if err = lockProducts(ctx, tx, input.BusinessID, input.ProductID, ingredientIDs); err != nil {
		return domain.Recipe{}, err
	}

	var current int64
	if err = tx.QueryRowContext(ctx,
		"SELECT COALESCE(MAX(version), 0) FROM erp_recipes WHERE business_id = ? AND product_id = ?",
		input.BusinessID, input.ProductID,
	).Scan(&current); err != nil {
		return domain.Recipe{}, fmt.Errorf("read recipe version: %w", err)
	}
	if current != input.BaseVersion {
		return domain.Recipe{}, domain.ErrVersionConflict
	}
	if current == 0 && len(input.Lines) == 0 {
		err = tx.Commit()
		return domain.Recipe{ProductID: input.ProductID, Lines: []domain.Line{}}, err
	}

	if len(input.Lines) > 0 {
		if err = refuseNesting(ctx, tx, input.BusinessID, input.ProductID, ingredientIDs); err != nil {
			return domain.Recipe{}, err
		}
	}

	result, err := tx.ExecContext(ctx,
		"INSERT INTO erp_recipes (business_id, product_id, version, created_by) VALUES (?, ?, ?, ?)",
		input.BusinessID, input.ProductID, current+1, input.UserID)
	if err != nil {
		return domain.Recipe{}, fmt.Errorf("insert recipe version: %w", err)
	}
	recipeID, err := result.LastInsertId()
	if err != nil {
		return domain.Recipe{}, fmt.Errorf("read recipe id: %w", err)
	}
	for position, line := range input.Lines {
		if _, err = tx.ExecContext(ctx, `
			INSERT INTO erp_recipe_lines (business_id, recipe_id, ingredient_product_id, quantity, position)
			VALUES (?, ?, ?, ?, ?)`,
			input.BusinessID, recipeID, line.IngredientProductID, line.Quantity.String(), position,
		); err != nil {
			return domain.Recipe{}, fmt.Errorf("insert recipe line: %w", err)
		}
	}

	if out, err = readCurrent(ctx, tx, input.BusinessID, input.ProductID); err != nil {
		return domain.Recipe{}, err
	}
	if err = tx.Commit(); err != nil {
		return domain.Recipe{}, fmt.Errorf("commit recipe: %w", err)
	}
	return out, nil
}

// lockProducts locks the product and every ingredient in id order, the order
// stock writers lock products in, and reports which one is missing.
func lockProducts(ctx context.Context, tx *sql.Tx, businessID, productID int64, ingredientIDs []int64) error {
	ids := append([]int64{productID}, ingredientIDs...)
	args := make([]any, 0, len(ids)+1)
	args = append(args, businessID)
	for _, id := range ids {
		args = append(args, id)
	}
	rows, err := tx.QueryContext(ctx, `
		SELECT id FROM erp_products
		WHERE business_id = ? AND id IN (`+placeholders(len(ids))+`)
		ORDER BY id FOR UPDATE`, args...)
	if err != nil {
		return fmt.Errorf("lock recipe products: %w", err)
	}
	defer rows.Close()
	found := make(map[int64]bool, len(ids))
	for rows.Next() {
		var id int64
		if err := rows.Scan(&id); err != nil {
			return fmt.Errorf("scan recipe product: %w", err)
		}
		found[id] = true
	}
	if err := rows.Err(); err != nil {
		return fmt.Errorf("iterate recipe products: %w", err)
	}
	if !found[productID] {
		return domain.ErrProductNotFound
	}
	for _, id := range ingredientIDs {
		if !found[id] {
			return domain.ErrIngredientNotFound
		}
	}
	return nil
}

func refuseNesting(ctx context.Context, tx *sql.Tx, businessID, productID int64, ingredientIDs []int64) error {
	var one int
	err := tx.QueryRowContext(ctx, `
		SELECT 1 FROM erp_recipe_lines l
		JOIN erp_recipes r ON r.business_id = l.business_id AND r.id = l.recipe_id
		WHERE l.business_id = ? AND l.ingredient_product_id = ? AND `+latestVersionClause+`
		LIMIT 1`, businessID, productID,
	).Scan(&one)
	if err == nil {
		return domain.ErrUsedAsIngredient
	}
	if !errors.Is(err, sql.ErrNoRows) {
		return fmt.Errorf("check recipe use as ingredient: %w", err)
	}

	args := make([]any, 0, len(ingredientIDs)+1)
	args = append(args, businessID)
	for _, id := range ingredientIDs {
		args = append(args, id)
	}
	err = tx.QueryRowContext(ctx, `
		SELECT 1 FROM erp_recipes r
		WHERE r.business_id = ? AND r.product_id IN (`+placeholders(len(ingredientIDs))+`)
		  AND `+latestVersionClause+`
		  AND EXISTS (SELECT 1 FROM erp_recipe_lines l WHERE l.business_id = r.business_id AND l.recipe_id = r.id)
		LIMIT 1`, args...,
	).Scan(&one)
	if err == nil {
		return domain.ErrIngredientHasRecipe
	}
	if !errors.Is(err, sql.ErrNoRows) {
		return fmt.Errorf("check ingredient recipes: %w", err)
	}
	return nil
}

func placeholders(n int) string {
	return strings.TrimSuffix(strings.Repeat("?,", n), ",")
}
