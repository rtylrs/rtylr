// Package recipe holds what every ERP capability shares about recipes: the
// exact quantity type, and turning products into the ingredients they are
// made of. The recipes module owns editing.
package recipe

import (
	"errors"
	"fmt"
	"math"
	"math/big"

	"github.com/voxire/onion/internal/platform/currency"
)

// Quantity is an exact stock quantity in thousandths, the precision of the
// stock ledger's decimal(14,3) columns.
type Quantity int64

const scale = 1000

// QuantityFromFloat64 reads a quantity sent as a JSON number. More than three
// decimals is refused rather than rounded.
func QuantityFromFloat64(value float64) (Quantity, error) {
	amount, err := currency.AmountFromFloat64(value)
	if err != nil {
		return 0, err
	}
	return Quantity(amount), nil
}

// ParseQuantity reads a decimal column value such as "0.200".
func ParseQuantity(value string) (Quantity, error) {
	amount, err := currency.ParseAmount(value)
	if err != nil {
		return 0, err
	}
	return Quantity(amount), nil
}

// Float64 is the quantity in the stock package's unit. Three decimals survive
// the conversion because the stock writer formats with the same precision.
func (q Quantity) Float64() float64 { return float64(q) / scale }

// QuantityOfFloat64 rounds a stored float quantity, such as an order line's,
// to thousandths.
func QuantityOfFloat64(value float64) Quantity {
	return Quantity(math.Round(value * scale))
}

// MaxQuantity is the largest quantity a decimal(14,3) stock column holds.
const MaxQuantity Quantity = 99_999_999_999_999

// ErrQuantityTooLarge is returned when a product of quantities would not fit
// the stock ledger.
var ErrQuantityTooLarge = errors.New("quantity is too large for the stock ledger")

// Times returns q multiplied by n units, rounded half away from zero to
// thousandths: 0.5 of a latte with 0.015 kg of coffee is 0.008 kg.
func (q Quantity) Times(n Quantity) (Quantity, error) {
	product := new(big.Int).Mul(big.NewInt(int64(q)), big.NewInt(int64(n)))
	half := big.NewInt(scale / 2)
	if product.Sign() < 0 {
		product.Sub(product, half)
	} else {
		product.Add(product, half)
	}
	product.Quo(product, big.NewInt(scale))
	if product.CmpAbs(big.NewInt(int64(MaxQuantity))) > 0 {
		return 0, ErrQuantityTooLarge
	}
	return Quantity(product.Int64()), nil
}

// String formats the quantity for a decimal(14,3) column, such as "0.200".
func (q Quantity) String() string {
	sign := ""
	value := int64(q)
	if value < 0 {
		sign = "-"
		value = -value
	}
	return fmt.Sprintf("%s%d.%03d", sign, value/scale, value%scale)
}
