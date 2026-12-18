package domain

import (
	"sort"

	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/money"
)

// SessionCash is the cash one register session handled, in cents. Everything
// is counted for the session itself, never for the business day: two
// registers open at once each have their own drawer, and a session that
// started before midnight keeps counting after it.
//
// Every amount is in Currency, the session's own. Register entries in another
// currency never mix into it: they are kept apart in OtherCurrencies.
type SessionCash struct {
	Currency     string
	OpeningFloat money.Amount
	// CashSales is every cash order the session took payment for, including
	// orders later refunded in full: the cash came into the drawer, and the
	// refund that sent it back out is counted in CashRefunds.
	CashSales money.Amount
	// CashRefunds covers refunds on the session's cash orders only. A card
	// refund goes back to the card and never leaves the drawer.
	CashRefunds money.Amount
	// Drops, PaidIns and PaidOuts are Register entries by place: drops go from
	// this drawer to the safe, paid ins come into this drawer from the safe or
	// from outside, and paid outs go from this drawer to outside.
	Drops    money.Amount
	PaidIns  money.Amount
	PaidOuts money.Amount
	// SwapsIn and SwapsOut are currency swaps: this currency coming into the
	// drawer in exchange for another, and going out in exchange for another.
	SwapsIn  money.Amount
	SwapsOut money.Amount
	// OtherCurrencies is the drawer's cash in every other currency, sorted by
	// currency. Sales are always in Currency, so only entries count here.
	OtherCurrencies []CurrencyCash
}

// CurrencyCash is what one extra currency moved into and out of the drawer,
// exact to three decimals so a Kuwaiti dinar keeps its fils. In and Out
// include currency swaps.
type CurrencyCash struct {
	Currency string
	In       currency.Amount
	Out      currency.Amount
}

// Expected is the cash in this currency that should be in the drawer.
func (c CurrencyCash) Expected() currency.Amount {
	return c.In - c.Out
}

// AddOther adds cash that came in and went out in a currency other than the
// session's own: to that currency's figures when the drawer already holds
// some, otherwise as a new currency, keeping OtherCurrencies sorted.
func (c *SessionCash) AddOther(code string, in, out currency.Amount) {
	at := sort.Search(len(c.OtherCurrencies), func(i int) bool { return c.OtherCurrencies[i].Currency >= code })
	if at < len(c.OtherCurrencies) && c.OtherCurrencies[at].Currency == code {
		c.OtherCurrencies[at].In += in
		c.OtherCurrencies[at].Out += out
		return
	}
	c.OtherCurrencies = append(c.OtherCurrencies, CurrencyCash{})
	copy(c.OtherCurrencies[at+1:], c.OtherCurrencies[at:])
	c.OtherCurrencies[at] = CurrencyCash{Currency: code, In: in, Out: out}
}

// Expected is the cash that should be in the drawer. Close Session and Day
// Summary both read this one figure, so they cannot disagree.
func (c SessionCash) Expected() money.Amount {
	return c.OpeningFloat + c.CashSales + c.PaidIns + c.SwapsIn - c.CashRefunds - c.Drops - c.PaidOuts - c.SwapsOut
}
