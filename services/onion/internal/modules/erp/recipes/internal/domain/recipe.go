package domain

import (
	"errors"
	"time"

	"github.com/voxire/onion/internal/modules/erp/internal/recipe"
)

// MaxLines bounds one recipe; no real menu item has more ingredients.
const MaxLines = 100

var (
	ErrProductNotFound     = errors.New("product not found")
	ErrIngredientNotFound  = errors.New("ingredient not found")
	ErrTooManyLines        = errors.New("recipe has too many lines")
	ErrInvalidQuantity     = errors.New("ingredient quantity must be above zero with at most three decimals")
	ErrSelfIngredient      = errors.New("a product cannot be an ingredient of itself")
	ErrDuplicateIngredient = errors.New("an ingredient is listed twice")
	// ErrIngredientHasRecipe keeps recipes one level deep: an ingredient is
	// always taken out of stock as itself.
	ErrIngredientHasRecipe = errors.New("an ingredient has its own recipe")
	// ErrUsedAsIngredient is the same rule seen from the other side.
	ErrUsedAsIngredient = errors.New("the product is an ingredient of another recipe")
	ErrVersionConflict  = errors.New("the recipe was changed since it was opened")
)

type Line struct {
	IngredientProductID       int64
	IngredientName            string
	IngredientUnit            string
	IngredientTracksInventory bool
	Quantity                  recipe.Quantity
}

// Recipe is a product's current recipe. Version 0 means none was ever saved.
type Recipe struct {
	ProductID int64
	Version   int64
	Lines     []Line
	UpdatedAt *time.Time
}

type SaveLine struct {
	IngredientProductID int64
	Quantity            recipe.Quantity
}

type SaveInput struct {
	BusinessID  int64
	ProductID   int64
	UserID      int64
	BaseVersion int64
	Lines       []SaveLine
}

// ValidateLines checks what can be checked without the database.
func ValidateLines(productID int64, lines []SaveLine) error {
	if len(lines) > MaxLines {
		return ErrTooManyLines
	}
	seen := make(map[int64]bool, len(lines))
	for _, line := range lines {
		if line.IngredientProductID <= 0 {
			return ErrIngredientNotFound
		}
		if line.Quantity <= 0 || line.Quantity > recipe.MaxQuantity {
			return ErrInvalidQuantity
		}
		if line.IngredientProductID == productID {
			return ErrSelfIngredient
		}
		if seen[line.IngredientProductID] {
			return ErrDuplicateIngredient
		}
		seen[line.IngredientProductID] = true
	}
	return nil
}
