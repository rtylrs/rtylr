package infrastructure_test

import "context"

// usdBase stands in for Organization's read of the business base currency;
// the test businesses here have no location currency, so they count in USD.
func usdBase(context.Context, int64) (string, error) { return "USD", nil }
