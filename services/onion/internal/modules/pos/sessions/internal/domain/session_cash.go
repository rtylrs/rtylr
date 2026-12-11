package domain

import "github.com/voxire/onion/internal/platform/money"

// SessionCash is the cash one register session handled, in cents. Everything
// is counted for the session itself, never for the business day: two
// registers open at once each have their own drawer, and a session that
// started before midnight keeps counting after it.
type SessionCash struct {
	OpeningFloat money.Amount
	// CashSales is every cash order the session took payment for, including
	// orders later refunded in full: the cash came into the drawer, and the
	// refund that sent it back out is counted in CashRefunds.
	CashSales money.Amount
	// CashRefunds covers refunds on the session's cash orders only. A card
	// refund goes back to the card and never leaves the drawer.
	CashRefunds money.Amount
	Drops       money.Amount
	PaidIns     money.Amount
	PaidOuts    money.Amount
}

// Expected is the cash that should be in the drawer. Close Session and Day
// Summary both read this one figure, so they cannot disagree.
func (c SessionCash) Expected() money.Amount {
	return c.OpeningFloat + c.CashSales + c.PaidIns - c.CashRefunds - c.Drops - c.PaidOuts
}
