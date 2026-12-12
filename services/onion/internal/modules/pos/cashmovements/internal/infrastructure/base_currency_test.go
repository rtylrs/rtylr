package infrastructure_test

import "context"

// usdBase stands in for Organization's read of the business base currency;
// every test business is created with USD.
func usdBase(context.Context, int64) (string, error) { return "USD", nil }
