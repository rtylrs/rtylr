package domain

import (
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/internal/recipe"
)

func TestValidateLines(t *testing.T) {
	const product int64 = 10
	tooMany := make([]SaveLine, MaxLines+1)
	for i := range tooMany {
		tooMany[i] = SaveLine{IngredientProductID: int64(100 + i), Quantity: 1}
	}
	cases := []struct {
		name  string
		lines []SaveLine
		want  error
	}{
		{name: "no lines removes the recipe", lines: nil},
		{name: "valid lines", lines: []SaveLine{{IngredientProductID: 11, Quantity: 200}, {IngredientProductID: 12, Quantity: 15}}},
		{name: "zero quantity", lines: []SaveLine{{IngredientProductID: 11, Quantity: 0}}, want: ErrInvalidQuantity},
		{name: "negative quantity", lines: []SaveLine{{IngredientProductID: 11, Quantity: -1}}, want: ErrInvalidQuantity},
		{name: "beyond the stock column", lines: []SaveLine{{IngredientProductID: 11, Quantity: recipe.MaxQuantity + 1}}, want: ErrInvalidQuantity},
		{name: "missing ingredient id", lines: []SaveLine{{IngredientProductID: 0, Quantity: 1}}, want: ErrIngredientNotFound},
		{name: "itself", lines: []SaveLine{{IngredientProductID: product, Quantity: 1}}, want: ErrSelfIngredient},
		{name: "twice", lines: []SaveLine{{IngredientProductID: 11, Quantity: 1}, {IngredientProductID: 11, Quantity: 2}}, want: ErrDuplicateIngredient},
		{name: "too many", lines: tooMany, want: ErrTooManyLines},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if err := ValidateLines(product, tc.lines); !errors.Is(err, tc.want) {
				t.Fatalf("ValidateLines = %v, want %v", err, tc.want)
			}
		})
	}
}
