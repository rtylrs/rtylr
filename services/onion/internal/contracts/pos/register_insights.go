package pos

import "github.com/voxire/onion/internal/platform/currency"

// RegisterCashOutGroupBy selects how register cash out entries are grouped.
type RegisterCashOutGroupBy string

const (
	RegisterCashOutGroupByType     RegisterCashOutGroupBy = "type"
	RegisterCashOutGroupByCategory RegisterCashOutGroupBy = "category"
	RegisterCashOutGroupBySupplier RegisterCashOutGroupBy = "supplier"
	RegisterCashOutGroupByLocation RegisterCashOutGroupBy = "location"
)

// RegisterCashOutBucket is one SQL-aggregated slice of cash out movements for a
// single group, entry currency, and stored base currency.
type RegisterCashOutBucket struct {
	GroupKey               string
	GroupID                int64
	LocationName           string
	Currency               string
	BaseCurrency           string
	EntryCount             int64
	Amount                 currency.Amount
	BaseAmount             currency.Amount
	BaseAmountCount        int64
	MissingBaseAmountCount int64
}

// RegisterLocation is a POS location owned by a business for report filtering.
type RegisterLocation struct {
	ID       int64
	Name     string
	IsActive bool
	Currency string
}
