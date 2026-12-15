package domain

import "github.com/voxire/onion/internal/platform/currency"

type DrawerCurrencyDifference struct {
	Currency    string
	MinorUnits  int
	OverAmount  currency.Amount
	ShortAmount currency.Amount
	NetAmount   currency.Amount
	OverCount   int64
	ShortCount  int64
	ExactCount  int64
}

type CashierDrawerDifference struct {
	CashierKey   string
	CashierName  string
	IsUnassigned bool
	SessionCount int64
	Currencies   []DrawerCurrencyDifference
}

type DrawerDifferencesQuery struct {
	From       string
	To         string
	LocationID *int64
	Page       int32
	Limit      int32
}

type DrawerDifferencesReport struct {
	From                           string
	To                             string
	Timezone                       string
	CountedSessionsCount           int64
	OpenSessionsExcluded           int64
	UncountedSessionsExcluded      int64
	UncountedCurrencyCountsSkipped int64
	Totals                         []DrawerCurrencyDifference
	Cashiers                       []CashierDrawerDifference
	TotalCashiers                  int64
	Page                           int32
	Limit                          int32
}
