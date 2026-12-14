package domain

import (
	"errors"
	"fmt"
)

// ErrSameCurrency refuses a swap whose two legs are in one currency.
var ErrSameCurrency = errors.New("a currency swap needs two different currencies")

// CreateSwapInput is one currency swap: Out leaves the drawer and In comes
// in. Each leg carries its own currency, amount and till rate; everything
// else (business, location, session, employee, swap key, time) is shared.
type CreateSwapInput struct {
	Out CreateCashMovementInput
	In  CreateCashMovementInput
}

// CurrencySwap is a recorded swap, read back as its two legs.
type CurrencySwap struct {
	Key string
	Out CashMovement
	In  CashMovement
}

// SwapFromLegs pairs the legs read back for one swap key. Anything other than
// exactly one leg of each type means the swap is not (fully) recorded.
func SwapFromLegs(key string, legs []CashMovement) (CurrencySwap, error) {
	swap := CurrencySwap{Key: key}
	var outs, ins int
	for _, leg := range legs {
		switch leg.Type {
		case TypeSwapOut:
			swap.Out = leg
			outs++
		case TypeSwapIn:
			swap.In = leg
			ins++
		default:
			return CurrencySwap{}, fmt.Errorf("swap %s has a %q leg", key, leg.Type)
		}
	}
	if outs != 1 || ins != 1 {
		return CurrencySwap{}, ErrEntryNotFound
	}
	return swap, nil
}
