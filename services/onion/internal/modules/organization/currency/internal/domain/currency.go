// Package domain holds the accepted-currency rules: the base currency is
// always accepted and cannot be removed, and only real cash currencies can be
// added.
package domain

import "errors"

var (
	// ErrUnknownCurrency is returned for a code that is not an active ISO 4217
	// cash currency.
	ErrUnknownCurrency = errors.New("unknown currency")
	// ErrBaseCurrency is returned when removing the base currency.
	ErrBaseCurrency = errors.New("the base currency cannot be removed")
	// ErrNotAccepted is returned when removing a currency the business does not
	// accept.
	ErrNotAccepted = errors.New("currency not accepted")
)

// AcceptedCurrency is a currency the business takes at the till.
type AcceptedCurrency struct {
	Code       string
	MinorUnits int
	IsBase     bool
}
