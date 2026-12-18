package domain

import "github.com/voxire/onion/internal/platform/currency"

// A Register entry's rate is decided the same way as a sale's cash line, by
// the currency platform package. These names keep the Register's own code
// reading as before.
const (
	RateFlagGap          = currency.RateFlagGap
	RateFlagNoServerRate = currency.RateFlagNoServerRate
)

// ErrInvalidRate is a till rate that is not a positive decimal a rate column
// can keep (14 whole digits, 10 decimals).
var ErrInvalidRate = currency.ErrInvalidRate

// RateDecision is how an entry's rate and base amount are recorded.
type RateDecision = currency.RateDecision

// ParseTillRate checks a rate a till sent and returns it canonical.
func ParseTillRate(value string) (string, error) { return currency.ParseTillRate(value) }

// DecideRate picks the rate an entry is recorded at, and whether a manager
// should look at it.
func DecideRate(amount currency.Amount, quote currency.Quote, tillRate string) (RateDecision, error) {
	return currency.DecideRate(amount, quote, tillRate)
}
