package domain

import (
	"errors"
	"fmt"
	"math/big"

	"github.com/voxire/onion/internal/platform/currency"
)

// Which way a sale's cash line went.
const (
	// SaleCashTendered is cash the customer handed over.
	SaleCashTendered = "tendered"
	// SaleCashChange is change handed back.
	SaleCashChange = "change"
)

var (
	// ErrSaleCashInvalid is a cash line the sale cannot record as sent.
	ErrSaleCashInvalid = errors.New("invalid sale cash")
	// ErrSaleCashNotAccepted is a cash line in a currency the business does
	// not take at the till.
	ErrSaleCashNotAccepted = errors.New("currency not accepted at the till")
	// ErrSaleCashShort is cash that, less the change, does not cover the
	// sale's cash part at the lines' rates.
	ErrSaleCashShort = errors.New("sale cash does not cover the cash part")
)

// SaleCashInput is one line of cash as the till sent it.
type SaleCashInput struct {
	Currency     string
	Amount       float64
	ExchangeRate string
}

// SaleCashLine is one currency of cash that went into or out of the drawer
// for a sale, with the rate it is recorded at.
type SaleCashLine struct {
	Direction          string
	Currency           string
	MinorUnits         int
	Amount             currency.Amount
	ExchangeRate       string
	ServerExchangeRate string
	RateFlag           string
	BaseAmount         *currency.Amount
}

// SaleCash is a sale's cash lines, decided before the order is read: the
// cash part is checked against them once it is known.
type SaleCash struct {
	Lines         []SaleCashLine
	OrderCurrency currency.Currency
	// OrderRate is the rate the order's own currency is valued at: the till's
	// order rate, otherwise the till's rate on a line in that currency,
	// otherwise the server's.
	OrderRate string
	// OrderServerRate and OrderRateFlag are kept and flagged as a line's are,
	// so a till rate that valued the sale is never trusted without a trace.
	OrderServerRate string
	OrderRateFlag   string
}

// OrderTill is where an order was taken: what a sale's cash lines need to
// know about it and what their History lines name.
type OrderTill struct {
	LocationID int64
	SessionID  *int64
	StaffID    *int64
	// LocationCurrency is the location's own currency, empty when it has
	// none and the order is in the business base.
	LocationCurrency string
}

// QuoteFunc answers a currency.Quote for the business paying.
type QuoteFunc func(code string) (currency.Quote, error)

// DecideSaleCash checks the cash lines of a sale and decides each one's rate
// as a Register entry's is decided: the till's rate is kept, and a gap from
// the server's marks the line for review without refusing it. orderCurrency
// is the location's currency; empty means the business base. orderTillRate
// is the till's rate for it, which values the cash part: without one, a
// line's rate in that currency does, otherwise the server's. No lines at all
// is a sale in the order's own currency, as before, and returns nil.
func DecideSaleCash(orderCurrency, orderTillRate string, tendered, change []SaleCashInput, quote QuoteFunc) (*SaleCash, error) {
	if len(tendered) == 0 {
		if len(change) > 0 {
			return nil, fmt.Errorf("%w: change was given with no cash tendered", ErrSaleCashInvalid)
		}
		return nil, nil
	}
	orderCode := currency.Normalize(orderCurrency)
	out := &SaleCash{}
	for _, side := range []struct {
		direction string
		lines     []SaleCashInput
	}{{SaleCashTendered, tendered}, {SaleCashChange, change}} {
		seen := map[string]bool{}
		for _, in := range side.lines {
			line, base, err := decideSaleCashLine(side.direction, in, orderCode, quote)
			if err != nil {
				return nil, err
			}
			if seen[line.Currency] {
				return nil, fmt.Errorf("%w: %s %s is sent twice", ErrSaleCashInvalid, line.Currency, side.direction)
			}
			seen[line.Currency] = true
			if orderCode == "" {
				orderCode = base.Code
			}
			out.Lines = append(out.Lines, line)
		}
	}

	tillRate, err := currency.ParseTillRate(orderTillRate)
	if err != nil {
		return nil, fmt.Errorf("%w: %s order exchange rate", ErrSaleCashInvalid, orderCode)
	}
	for _, line := range out.Lines {
		if line.Currency != orderCode {
			continue
		}
		// A till has one rate per currency: an order rate that disagrees with
		// a line in the order's own currency would value the same money twice.
		if tillRate != "" && !sameRate(tillRate, line.ExchangeRate) {
			return nil, fmt.Errorf("%w: the order exchange rate differs from the %s line's", ErrSaleCashInvalid, orderCode)
		}
		out.OrderCurrency = currency.Currency{Code: orderCode, MinorUnits: line.MinorUnits}
		out.OrderRate = line.ExchangeRate
		out.OrderServerRate = line.ServerExchangeRate
		out.OrderRateFlag = line.RateFlag
		return out, nil
	}
	q, err := quote(orderCode)
	if err != nil {
		return nil, err
	}
	decision, err := currency.DecideRate(0, q, tillRate)
	if err != nil {
		return nil, err
	}
	if decision.Rate == "" {
		return nil, fmt.Errorf("%w: no rate is known for %s", ErrSaleCashInvalid, orderCode)
	}
	out.OrderCurrency = q.Currency
	out.OrderRate = decision.Rate
	out.OrderServerRate = decision.ServerRate
	out.OrderRateFlag = decision.Flag
	return out, nil
}

// sameRate reports whether two decimal rates are equal in value.
func sameRate(a, b string) bool {
	x, okA := new(big.Rat).SetString(a)
	y, okB := new(big.Rat).SetString(b)
	return okA && okB && x.Cmp(y) == 0
}

func decideSaleCashLine(direction string, in SaleCashInput, orderCode string, quote QuoteFunc) (SaleCashLine, currency.Currency, error) {
	code := currency.Normalize(in.Currency)
	if code == "" {
		return SaleCashLine{}, currency.Currency{}, fmt.Errorf("%w: a cash line has no currency", ErrSaleCashInvalid)
	}
	amount, err := currency.AmountFromFloat64(in.Amount)
	if err != nil && in.Amount > 0 {
		// Finer than a thousandth: more decimals than any currency takes.
		return SaleCashLine{}, currency.Currency{}, fmt.Errorf("%w: %s amount has more decimals than it takes", ErrSaleCashInvalid, code)
	}
	if err != nil || amount <= 0 {
		return SaleCashLine{}, currency.Currency{}, fmt.Errorf("%w: %s amount must be more than zero", ErrSaleCashInvalid, code)
	}
	q, err := quote(code)
	if err != nil {
		return SaleCashLine{}, currency.Currency{}, err
	}
	// The location's own currency is always taken, as for Register entries.
	if !q.Accepted && code != orderCode {
		return SaleCashLine{}, currency.Currency{}, fmt.Errorf("%w: %s", ErrSaleCashNotAccepted, code)
	}
	if !amount.Fits(q.Currency.MinorUnits) {
		return SaleCashLine{}, currency.Currency{}, fmt.Errorf("%w: %s amount has more decimals than it takes", ErrSaleCashInvalid, code)
	}
	tillRate, err := currency.ParseTillRate(in.ExchangeRate)
	if err != nil {
		return SaleCashLine{}, currency.Currency{}, fmt.Errorf("%w: %s exchange rate", ErrSaleCashInvalid, code)
	}
	decision, err := currency.DecideRate(amount, q, tillRate)
	if err != nil {
		return SaleCashLine{}, currency.Currency{}, err
	}
	if decision.Rate == "" {
		// A sale must be valued to know the change is right, so a line no
		// rate is known for cannot be recorded.
		return SaleCashLine{}, currency.Currency{}, fmt.Errorf("%w: no rate is known for %s", ErrSaleCashInvalid, code)
	}
	return SaleCashLine{
		Direction:          direction,
		Currency:           code,
		MinorUnits:         q.Currency.MinorUnits,
		Amount:             amount,
		ExchangeRate:       decision.Rate,
		ServerExchangeRate: decision.ServerRate,
		RateFlag:           decision.Flag,
		BaseAmount:         decision.BaseAmount,
	}, q.Base, nil
}

// Covers checks that the cash tendered, less the change, is worth at least
// the sale's cash part, valued exactly at each line's rate. Half of the order
// currency's smallest unit is allowed short, for a total converted at a rate.
// More than the cash part is allowed: change rounded down leaves the rest in
// the drawer, and the lines record the cash that really moved.
func (c *SaleCash) Covers(cashPart currency.Amount) error {
	if cashPart <= 0 {
		return fmt.Errorf("%w: cash lines were sent for a sale with no cash part", ErrSaleCashInvalid)
	}
	net := new(big.Rat)
	for _, line := range c.Lines {
		value, err := currency.BaseValue(line.Amount, line.ExchangeRate)
		if err != nil {
			return err
		}
		if line.Direction == SaleCashChange {
			net.Sub(net, value)
		} else {
			net.Add(net, value)
		}
	}
	need, err := currency.BaseValue(cashPart, c.OrderRate)
	if err != nil {
		return err
	}
	unit, err := currency.BaseValue(currency.Amount(1), c.OrderRate)
	if err != nil {
		return err
	}
	// One unit of the order currency's last decimal is 10^(3 - minor units)
	// thousandths; half of it is the slack.
	minor := c.OrderCurrency.MinorUnits
	if minor < 0 || minor > currency.MaxMinorUnits {
		minor = 2
	}
	slack := unit.Mul(unit, new(big.Rat).SetFrac(new(big.Int).Exp(big.NewInt(10), big.NewInt(int64(currency.MaxMinorUnits-minor)), nil), big.NewInt(2)))
	if net.Cmp(need.Sub(need, slack)) < 0 {
		return fmt.Errorf("%w: the cash less change is short of the %s cash part", ErrSaleCashShort, c.OrderCurrency.Code)
	}
	return nil
}
