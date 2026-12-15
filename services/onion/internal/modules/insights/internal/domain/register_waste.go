package domain

import (
	"strconv"
	"strings"
)

type RegisterWasteGroupBy string

const (
	RegisterWasteGroupByProduct  RegisterWasteGroupBy = "product"
	RegisterWasteGroupByLocation RegisterWasteGroupBy = "location"
)

func ParseRegisterWasteGroupBy(raw string) (RegisterWasteGroupBy, error) {
	switch strings.ToLower(strings.TrimSpace(raw)) {
	case "", "product":
		return RegisterWasteGroupByProduct, nil
	case "location":
		return RegisterWasteGroupByLocation, nil
	default:
		return "", ErrRegisterInvalidGroupBy
	}
}

type WasteCostQuery struct {
	From       string
	To         string
	LocationID *int64
	GroupBy    RegisterWasteGroupBy
	Page       int32
	Limit      int32
}

type WasteCostGroup struct {
	Key                   string
	Label                 string
	IsUnassigned          bool
	Unit                  string
	EntryCount            int64
	QuantityThousandths   int64
	HasQuantity           bool
	Totals                []CurrencyTotal
	MissingCostEntryCount int64
	EstimatedEntryCount   int64
}

// FormattedQuantity formats a non-negative quantity in thousandths with
// trailing fractional zeros trimmed (for example 2500 -> "2.5", 3000 -> "3").
func (g WasteCostGroup) FormattedQuantity() string {
	if g.QuantityThousandths <= 0 {
		return "0"
	}
	whole := g.QuantityThousandths / 1000
	frac := g.QuantityThousandths % 1000
	if frac == 0 {
		return strconv.FormatInt(whole, 10)
	}
	fracStr := strconv.FormatInt(frac, 10)
	for len(fracStr) < 3 {
		fracStr = "0" + fracStr
	}
	fracStr = strings.TrimRight(fracStr, "0")
	return strconv.FormatInt(whole, 10) + "." + fracStr
}

type WasteCostReport struct {
	From                     string
	To                       string
	Timezone                 string
	GroupBy                  RegisterWasteGroupBy
	EntryCount               int64
	Totals                   []CurrencyTotal
	IsEstimated              bool
	CostLayerEntryCount      int64
	FallbackProductCostCount int64
	MissingCostEntryCount    int64
	Groups                   []WasteCostGroup
	TotalGroups              int64
	Page                     int32
	Limit                    int32
}
