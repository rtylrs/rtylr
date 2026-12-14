package domain

import (
	"errors"
	"fmt"
	"sort"
	"strings"

	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/money"
)

// ErrInvalidClose is a close whose counts cannot be recorded as sent.
var ErrInvalidClose = errors.New("invalid session close")

// CurrencyCount is the cash a cashier counted in one currency at close.
type CurrencyCount struct {
	Currency string
	Counted  currency.Amount
}

// CloseCount is one currency of a close as recorded: what the drawer should
// have held, what was counted and the difference. Counted and Difference
// are nil for a currency that was not counted.
type CloseCount struct {
	Currency   string
	MinorUnits int
	Expected   currency.Amount
	Counted    *currency.Amount
	Difference *currency.Amount
}

// BuildCloseCounts works out every currency of a close, the session's own
// first and then the others the drawer holds, in the order SessionCash lists
// them. The session's own count is closing, exact to its currency's
// decimals (three for KWD); counts covers the others. A count for a currency the drawer holds no other cash in (the
// session's own included), twice for one currency, or with more decimals than
// its currency takes is refused.
func BuildCloseCounts(cash SessionCash, closing currency.Amount, counts []CurrencyCount) ([]CloseCount, error) {
	if !closing.Fits(MinorUnits(cash.Currency)) {
		return nil, fmt.Errorf("%w: %s count has more decimals than it takes", ErrInvalidClose, cash.Currency)
	}
	byCurrency := make(map[string]currency.Amount, len(counts))
	for _, count := range counts {
		code := strings.ToUpper(strings.TrimSpace(count.Currency))
		if _, seen := byCurrency[code]; seen {
			return nil, fmt.Errorf("%w: %s is counted twice", ErrInvalidClose, code)
		}
		if count.Counted < 0 {
			return nil, fmt.Errorf("%w: %s count is negative", ErrInvalidClose, code)
		}
		if !count.Counted.Fits(MinorUnits(code)) {
			return nil, fmt.Errorf("%w: %s count has more decimals than it takes", ErrInvalidClose, code)
		}
		byCurrency[code] = count.Counted
	}

	own := fromCents(cash.Expected())
	result := []CloseCount{newCloseCount(cash.Currency, own, &closing)}
	for _, other := range cash.OtherCurrencies {
		var countedOther *currency.Amount
		if value, ok := byCurrency[other.Currency]; ok {
			countedOther = &value
			delete(byCurrency, other.Currency)
		}
		result = append(result, newCloseCount(other.Currency, other.Expected(), countedOther))
	}
	if len(byCurrency) > 0 {
		left := make([]string, 0, len(byCurrency))
		for code := range byCurrency {
			left = append(left, code)
		}
		sort.Strings(left)
		return nil, fmt.Errorf("%w: the drawer holds no %s", ErrInvalidClose, strings.Join(left, ", "))
	}
	return result, nil
}

func newCloseCount(code string, expected currency.Amount, counted *currency.Amount) CloseCount {
	count := CloseCount{Currency: code, MinorUnits: MinorUnits(code), Expected: expected, Counted: counted}
	if counted != nil {
		difference := *counted - expected
		count.Difference = &difference
	}
	return count
}

// fromCents turns a figure kept in cents into an exact amount.
func fromCents(cents money.Amount) currency.Amount {
	return currency.Amount(int64(cents) * 10)
}

// MinorUnits is the ISO 4217 decimals of a currency; 2 for one ISO does not
// know, as Register entries read them.
func MinorUnits(code string) int {
	if known, ok := currency.Lookup(code); ok {
		return known.MinorUnits
	}
	return 2
}
