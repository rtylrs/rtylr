package currency

import "context"

// DefaultRateGapReviewPercent is the rate gap, in percent of the server's
// rate, above which a Register entry made with the till's own rate is marked
// for a manager's review, for a business that has not set its own.
const DefaultRateGapReviewPercent = "5"

// Quote is what a module recording money in some currency needs to know
// about it for one business. Organization's currency module provides it.
type Quote struct {
	// Base is the business's base currency.
	Base Currency
	// Currency is the currency asked about, with its decimals: the stored
	// ones when the business accepts it, otherwise ISO 4217's (2 for a code
	// ISO does not know).
	Currency Currency
	// Accepted is true for the base and for every currency the business
	// accepts at the till.
	Accepted bool
	// Rate is how much of the currency one unit of the base buys, as a
	// canonical decimal string: "1" for the base, empty while no rate is
	// known.
	Rate string
	// RateGapReviewPercent is the business's threshold for marking an entry
	// whose rate differs from Rate, as a decimal string of percent.
	RateGapReviewPercent string
}

// QuoteReader answers Quote for one business. Every read is scoped to that
// business.
type QuoteReader interface {
	Quote(ctx context.Context, businessID int64, code string) (Quote, error)
}
