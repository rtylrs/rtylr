package domain

import (
	"fmt"

	"github.com/voxire/onion/internal/platform/currency"
)

// Places hold cash. Every Register entry moves cash from one place to another,
// and a place's balance is everything moved into it less everything moved out.
const (
	// PlaceDrawer is the till of one session; its id is the session id.
	PlaceDrawer = "drawer"
	// PlaceSafe is the safe of one location; its id is the location id.
	PlaceSafe = "safe"
	// PlaceOutside is cash entering or leaving the business's places: a
	// supplier, an expense, the owner, a customer. It has no id.
	PlaceOutside = "outside"
	// PlaceExchange is where a currency swap sends the money it gives out
	// and takes the money it brings in. It has no id and holds no balance
	// anyone counts.
	PlaceExchange = "exchange"
)

// Place is where an entry's cash came from or went to. ID is nil for
// PlaceOutside.
type Place struct {
	Kind string
	ID   *int64
}

// ResolvePlaces works out where an entry's cash moves. The server decides the
// drawer and the safe from the session and its location, so a client cannot
// name another session's drawer or another location's safe. source picks
// where cash in comes from: empty or "outside", or "safe". method matters
// only for money from a customer: cash goes into the drawer, while card,
// Whish and OMT never touch it and go from outside to outside.
func ResolvePlaces(entryType, source, method string, sessionID, locationID int64) (from Place, to Place, err error) {
	drawer := Place{Kind: PlaceDrawer, ID: &sessionID}
	safe := Place{Kind: PlaceSafe, ID: &locationID}
	outside := Place{Kind: PlaceOutside}

	switch entryType {
	case TypeDrop:
		if source != "" {
			return Place{}, Place{}, fmt.Errorf("a drop always comes from the drawer")
		}
		return drawer, safe, nil
	case TypeCashOut, TypeExpense:
		if source != "" {
			return Place{}, Place{}, fmt.Errorf("cash out always comes from the drawer")
		}
		return drawer, outside, nil
	case TypeCashIn:
		switch source {
		case "", PlaceOutside:
			return outside, drawer, nil
		case PlaceSafe:
			return safe, drawer, nil
		default:
			return Place{}, Place{}, fmt.Errorf("invalid cash in source %q", source)
		}
	case TypeCustomerPayment, TypeCustomerDeposit:
		if source != "" {
			return Place{}, Place{}, fmt.Errorf("money from a customer always comes from outside")
		}
		if method == PaymentMethodCash {
			return outside, drawer, nil
		}
		return outside, outside, nil
	case TypeSwapOut, TypeSwapIn:
		if source != "" {
			return Place{}, Place{}, fmt.Errorf("a currency swap always stays in the drawer")
		}
		exchange := Place{Kind: PlaceExchange}
		if entryType == TypeSwapOut {
			return drawer, exchange, nil
		}
		return exchange, drawer, nil
	default:
		return Place{}, Place{}, fmt.Errorf("invalid cash movement type %q", entryType)
	}
}

// PlaceBalance is the cash held in one place in one currency.
type PlaceBalance struct {
	Currency string
	Amount   currency.Amount
}
